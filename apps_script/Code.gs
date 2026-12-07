// SHARED_LIST_CONFIG and the pure schema functions are prepended by the app.
// Only this one spreadsheet is reachable; callers cannot supply another ID.
function authorizeSharing() {
    SpreadsheetApp.openById(SHARED_LIST_CONFIG.spreadsheet_id).getId();
    return "Google approval is complete. Return to the shopping app and check the connection.";
}

function doGet(event) {
    const nonce = String((event && event.parameter && event.parameter.nonce) || "");
    if (!/^[A-Za-z0-9_-]{20,100}$/.test(nonce)) {
        return HtmlService.createHtmlOutput("Sharing service installed. Return to the shopping app. If Google approval is needed, open the script editor and run authorizeSharing once.");
    }
    const settings = JSON.stringify({ nonce: nonce, origin: SHARED_LIST_CONFIG.allowed_origin }).replace(/</g, "\\u003c");
    return HtmlService.createHtmlOutput(BRIDGE_HTML.replace("/*BRIDGE_SETTINGS*/null", settings))
        .setXFrameOptionsMode(HtmlService.XFrameOptionsMode.ALLOWALL);
}

function digest_(value) {
    return Utilities.computeDigest(Utilities.DigestAlgorithm.SHA_256, value, Utilities.Charset.UTF_8)
        .map(function(byte) { return ((byte + 256) % 256).toString(16).padStart(2, "0"); }).join("");
}
function allowed_(secret) {
    if (typeof secret !== "string" || !/^[A-Za-z0-9_-]{43}$/.test(secret)) return false;
    const actual = digest_(secret);
    const expected = SHARED_LIST_CONFIG.secret_hash;
    let difference = actual.length ^ expected.length;
    for (let index = 0; index < actual.length; index++) difference |= actual.charCodeAt(index) ^ expected.charCodeAt(index);
    return difference === 0;
}
// Google date formatting requires a primitive string. Retain the creator's
// configured zone when a script/Sheet setting is unavailable, with UTC as a
// final fallback.
function timeZone_(value) {
    if (typeof value === "string" && value.trim()) return value.trim();
    const configured = SHARED_LIST_CONFIG.time_zone;
    return typeof configured === "string" && configured.trim() ? configured.trim() : "Etc/UTC";
}
function today_() {
    const day = Utilities.formatDate(new Date(), timeZone_(Session.getScriptTimeZone()), "yyyy-MM-dd");
    return Math.floor(Date.parse(day + "T00:00:00Z") / 86400000);
}
function cells_(sheet, zone) {
    if (!sheet || sheet.getLastRow() === 0) return [];
    if (sheet.getLastRow() > 20002 || sheet.getLastColumn() > 10) throw new Error("The Shopping List tab exceeds its supported dimensions.");
    const range = sheet.getRange(1, 1, sheet.getLastRow(), 10);
    const rows = range.getValues().map(function(row) {
        return row.map(function(cell) {
            return cell instanceof Date ? Utilities.formatDate(cell, timeZone_(zone), "yyyy-MM-dd") : cell;
        });
    });
    return { rows: rows, formulas: range.getFormulas().some(function(row) { return row.some(Boolean); }) };
}
function snapshot_(book) {
    const sheet = book.getSheetByName("Shopping List");
    const table = cells_(sheet, book.getSpreadsheetTimeZone());
    const rows = table.rows || [];
    // Default expiry dates can change at midnight even when the cells do not.
    const today = today_();
    const result = { ok: true, protocol: PROTOCOL, revision: digest_(JSON.stringify({ rows: rows, today: today })), sheet_url: book.getUrl() };
    try {
        if (table.formulas) throw new Error("Formulas are not supported in the Shopping List tab. Enter literal text and dates instead.");
        result.state = tableToState(rows, today);
    } catch (error) {
        result.setup_required = true;
        result.message = String(error.message || "The Shopping List tab needs setup.");
    }
    return result;
}
function backup_(sheet, book) {
    if (!sheet || sheet.getLastRow() === 0) return;
    const name = "Shopping backup " + Utilities.formatDate(new Date(), "Etc/UTC", "yyyyMMdd HHmmss") + " " + Utilities.getUuid().slice(0, 6);
    sheet.copyTo(book).setName(name);
}
function writeTable_(book, state) {
    const rows = stateToTable(state, today_());
    let sheet = book.getSheetByName("Shopping List");
    if (!sheet) sheet = book.insertSheet("Shopping List");
    const height = Math.max(rows.length, sheet.getLastRow());
    if (height > sheet.getMaxRows()) sheet.insertRowsAfter(sheet.getMaxRows(), height - sheet.getMaxRows());
    if (sheet.getMaxColumns() < 10) sheet.insertColumnsAfter(sheet.getMaxColumns(), 10 - sheet.getMaxColumns());
    while (rows.length < height) rows.push(Array(10).fill(""));
    // Sheets treats '=' as a formula even when supplied by setValues. Escape
    // text literals; getValues returns their original text on subsequent reads.
    const safeRows = rows.map(function(row, index) {
        return row.map(function(cell, column) {
            // IDs are decimal text, avoiding spreadsheet numeric rounding.
            if (index >= 2 && column === 1 && cell !== "") return "'" + String(cell);
            if (index >= 2 && (column === 2 || column === 6) && typeof cell === "string" && /^[=+'\-@]/.test(cell)) return "'" + cell;
            return cell;
        });
    });
    sheet.getRange(1, 1, height, 10).setValues(safeRows);
    SpreadsheetApp.flush();
    // Formatting is cosmetic: failure must not turn a successful data write
    // into an apparent failed save that clients might retry unnecessarily.
    try {
        sheet.setFrozenRows(2);
        sheet.getRange(1, 1, 2, 10).setFontWeight("bold");
        sheet.getRange(3, 2, Math.max(1, height - 2), 1).setNumberFormat("@");
    } catch (_) { /* Data is already saved; leave the existing formatting. */ }
}

function handleSharedRequest(request) {
    if (!request || request.protocol !== PROTOCOL || !allowed_(request.secret)) {
        return { ok: false, code: "access", message: "This invitation is not valid for this list." };
    }
    if (!["read", "write", "initialize"].includes(request.method)) {
        return { ok: false, code: "request", message: "Unsupported sharing request." };
    }
    if (JSON.stringify(request).length > 2000000) return { ok: false, code: "size", message: "The list is too large to sync." };
    const lock = LockService.getScriptLock();
    if (!lock.tryLock(10000)) return { ok: false, code: "busy", message: "Another device is saving. Try syncing again shortly." };
    try {
        const book = SpreadsheetApp.openById(SHARED_LIST_CONFIG.spreadsheet_id);
        const current = snapshot_(book);
        if (request.method === "read") {
            // Validate the current table first so invalid/formula-containing rows
            // can never be hidden by a matching revision.
            if (!current.setup_required && request.known_revision === current.revision) {
                return { ok: true, protocol: PROTOCOL, revision: current.revision, unchanged: true };
            }
            return current;
        }
        if (request.expected_revision !== current.revision) {
            return { ok: false, code: "conflict", message: "The Sheet changed before this save. Sync again to combine the changes." };
        }
        if (request.method === "write" && current.setup_required) {
            return { ok: false, code: "invalid_sheet", message: current.message };
        }
        const state = canonicalState(request.state, today_());
        if (request.method === "initialize" || request.backup === true) backup_(book.getSheetByName("Shopping List"), book);
        writeTable_(book, state);
        return snapshot_(book);
    } catch (error) {
        return { ok: false, code: "sheet", message: String(error.message || "Google could not read or save the shared list.") };
    } finally {
        lock.releaseLock();
    }
}
