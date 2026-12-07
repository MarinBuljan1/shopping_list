// Shared by the browser and the Apps Script service. No browser/Google APIs here.
const PROTOCOL = 1;
const MAX_ENTRY_ID = 4503599627370495;
const TABLE_MARKER = "Shopping List / shared v1";
const TABLE_HEADERS = ["Type", "ID", "Name", "Level", "Needed", "Default expiry days", "Note", "Picked up", "Expiry date", "Date mode"];

function fail(message) { throw new Error(message); }
class MergeConflict extends Error {}
function list(value, label) {
    if (!Array.isArray(value) || value.length > 10000) fail(`${label} must contain at most 10,000 rows.`);
    return value;
}
function text(value, label, maximum, allowEmpty = false) {
    if (typeof value !== "string" || value.length > maximum || (!allowEmpty && !value.trim())) fail(`${label} is missing or too long.`);
    return value;
}
function integer(value, label, minimum, maximum) {
    if (!Number.isSafeInteger(value) || value < minimum || value > maximum) fail(`${label} is outside its supported range.`);
    return value;
}
function boolean(value, label) {
    if (typeof value !== "boolean") fail(`${label} must be true or false.`);
    return value;
}
function date(value) {
    return value == null ? null : integer(value, "Expiry date", -25567, 2932896);
}
function duration(value) {
    return value == null ? null : integer(value, "Default expiry days", 1, 3650);
}
function emptyState() {
    return { schema_version: 2, next_id: 1, plan_entries: [], shop_items: [], expiry_items: [] };
}
function localToday(now = new Date()) {
    return Math.floor(Date.UTC(now.getFullYear(), now.getMonth(), now.getDate()) / 86400000);
}

// Strip device-only collapse/visibility preferences and rebuild derived shop rows.
// No unknown schema, malformed record, or duplicate ID is silently imported.
function canonicalState(input, today = localToday()) {
    if (!input || ![2, 3].includes(input.schema_version)) fail("This list uses an unsupported data format.");
    const ids = new Set();
    const acceptId = value => {
        integer(value, "Item ID", 1, MAX_ENTRY_ID);
        if (ids.has(value)) fail("The list contains duplicate IDs.");
        ids.add(value);
        return value;
    };
    let maximumLevel = 0;
    const plan_entries = list(input.plan_entries, "Plan").map(entry => {
        if (!entry || typeof entry !== "object" || Object.keys(entry).length !== 1) fail("A Plan row has an invalid type.");
        if (entry.Heading) {
            const row = entry.Heading;
            const level = Math.min(integer(row.level ?? 0, "Heading level", 0, 2), maximumLevel);
            maximumLevel = Math.min(level + 1, 2);
            return { Heading: { id: acceptId(row.id), name: text(row.name, "Heading name", 3000), level } };
        }
        if (!entry.Item) fail("A Plan row has an invalid type.");
        const row = entry.Item;
        return { Item: {
            id: acceptId(row.id), name: text(row.name, "Item name", 3000),
            needed: boolean(row.needed, "Needed"), default_expiry_days: duration(row.default_expiry_days),
            note: text(row.note, "Note", 10000, true),
        } };
    });
    const shopIds = new Set();
    const suppliedShop = new Map(list(input.shop_items, "Shop").map(row => {
        if (!row || shopIds.has(row.item_id)) fail("The list contains duplicate shopping records.");
        integer(row.item_id, "Shopping item ID", 1, MAX_ENTRY_ID);
        shopIds.add(row.item_id);
        if (!["Default", "Manual"].includes(row.date_mode)) fail("A shopping date mode is invalid.");
        return [row.item_id, {
            item_id: row.item_id, picked_up: boolean(row.picked_up, "Picked up"),
            expiry_date: date(row.expiry_date), date_mode: row.date_mode,
        }];
    }));
    const shop_items = plan_entries.filter(entry => entry.Item?.needed).map(({ Item: row }) =>
        suppliedShop.get(row.id) ?? {
            item_id: row.id, picked_up: false,
            expiry_date: row.default_expiry_days == null ? null : today + row.default_expiry_days,
            date_mode: "Default",
        });
    const expiry_items = list(input.expiry_items, "Expiry").map(row => {
        if (!row || row.expiry_date == null) fail("A tracked purchase needs an expiry date.");
        return { id: acceptId(row.id), name: text(row.name, "Purchase name", 3000), expiry_date: date(row.expiry_date) };
    });
    return { schema_version: 2, next_id: Math.max(0, ...ids) + 1, plan_entries, shop_items, expiry_items };
}

function parseState(serialized, today) {
    if (typeof serialized !== "string" || serialized.length > 2000000) fail("The shared list is too large.");
    return canonicalState(JSON.parse(serialized), today);
}
function sameState(left, right) { return JSON.stringify(left) === JSON.stringify(right); }
function isoDate(epoch) {
    return epoch == null ? "" : new Date(epoch * 86400000).toISOString().slice(0, 10);
}
function cellDate(value) {
    if (value === "" || value == null) return null;
    if (typeof value !== "string" || !/^\d{4}-\d{2}-\d{2}$/.test(value)) fail("Expiry dates must use YYYY-MM-DD.");
    const epoch = Date.parse(`${value}T00:00:00Z`) / 86400000;
    if (!Number.isInteger(epoch) || isoDate(epoch) !== value) fail("An expiry date is invalid.");
    return date(epoch);
}
function cellBoolean(value) {
    if (value === "" || value == null || value === false || value === "FALSE") return false;
    if (value === true || value === "TRUE") return true;
    fail("Needed and Picked up cells must be TRUE or FALSE.");
}
function cellId(value) {
    if (typeof value === "string" && /^[1-9]\d{0,15}$/.test(value)) value = Number(value);
    return integer(value, "Item ID", 1, MAX_ENTRY_ID);
}
function stateToTable(input, today) {
    const state = canonicalState(input, today);
    const shop = new Map(state.shop_items.map(row => [row.item_id, row]));
    const rows = [[TABLE_MARKER, PROTOCOL, "", "", "", "", "", "", "", ""], [...TABLE_HEADERS]];
    for (const entry of state.plan_entries) {
        if (entry.Heading) {
            const row = entry.Heading;
            rows.push(["Heading", String(row.id), row.name, row.level + 1, "", "", "", "", "", ""]);
        } else {
            const row = entry.Item;
            const purchase = shop.get(row.id);
            rows.push(["Item", String(row.id), row.name, "", row.needed, row.default_expiry_days ?? "", row.note,
                purchase?.picked_up ?? false, isoDate(purchase?.expiry_date), purchase?.date_mode ?? "Default"]);
        }
    }
    for (const row of state.expiry_items) rows.push(["Expiry", String(row.id), row.name, "", "", "", "", "", isoDate(row.expiry_date), ""]);
    return rows;
}
function tableToState(rows, today = localToday()) {
    if (!Array.isArray(rows) || rows[0]?.[0] !== TABLE_MARKER || rows[0]?.[1] !== PROTOCOL
        || !sameState(rows[1]?.slice(0, 10), TABLE_HEADERS)) fail("The Shopping List tab needs setup or its column headings have changed.");
    const state = emptyState();
    for (const cells of rows.slice(2)) {
        if (cells.every(value => value === "" || value == null)) continue;
        const [kind, storedId, name, level, needed, days, note, picked, expiry, mode] = cells;
        const id = cellId(storedId);
        if (kind === "Heading") {
            state.plan_entries.push({ Heading: { id, name, level: integer(level, "Heading level", 1, 3) - 1 } });
        } else if (kind === "Item") {
            const selected = cellBoolean(needed);
            const bought = cellBoolean(picked);
            if (bought && !selected) fail("An item marked Picked up must also be marked Needed.");
            const defaultDays = days === "" ? null : duration(days);
            state.plan_entries.push({ Item: { id, name, needed: selected, default_expiry_days: defaultDays, note: note ?? "" } });
            if (selected) {
                const dateMode = mode || "Default";
                const expiryDate = cellDate(expiry);
                state.shop_items.push({ item_id: id, picked_up: bought, date_mode: dateMode,
                    expiry_date: expiryDate == null && dateMode === "Default" && defaultDays != null ? today + defaultDays : expiryDate });
            }
        } else if (kind === "Expiry") {
            state.expiry_items.push({ id, name, expiry_date: cellDate(expiry) });
        } else fail("Each row Type must be Heading, Item, or Expiry.");
    }
    return canonicalState(state, today);
}

function mergeValue(base, local, remote, label) {
    if (sameState(local, remote) || sameState(remote, base)) return local;
    if (sameState(local, base)) return remote;
    throw new MergeConflict(`Both copies changed ${label}. Choose which copy to keep.`);
}
function rowId(row) { return row.Heading?.id ?? row.Item?.id ?? row.item_id ?? row.id; }
function mergeRow(base, local, remote, label) {
    if (sameState(local, remote) || sameState(remote, base)) return local;
    if (sameState(local, base)) return remote;
    if (!base || !local || !remote) throw new MergeConflict(`An edit and removal overlap for ${label}. Choose which copy to keep.`);
    if (local.Heading || remote.Heading || local.Item || remote.Item) {
        const kind = local.Heading ? "Heading" : "Item";
        if (!base[kind] || !remote[kind]) throw new MergeConflict(`Two entries have the same ID in ${label}.`);
        return { [kind]: mergeRow(base[kind], local[kind], remote[kind], label) };
    }
    const result = {};
    for (const key of Object.keys(local)) result[key] = mergeValue(base[key], local[key], remote[key], `${label} (${key})`);
    return result;
}
function mergeRows(base, local, remote, label) {
    const maps = [base, local, remote].map(rows => new Map(rows.map(row => [rowId(row), row])));
    const merged = new Map();
    for (const id of new Set([...maps[0].keys(), ...maps[1].keys(), ...maps[2].keys()])) {
        const row = mergeRow(maps[0].get(id), maps[1].get(id), maps[2].get(id), label);
        if (row) merged.set(id, row);
    }
    const existing = new Set(base.map(rowId).filter(id => merged.has(id)));
    const order = rows => rows.map(rowId).filter(id => existing.has(id));
    const chosen = mergeValue(order(base), order(local), order(remote), `${label} order`);
    const localMoved = !sameState(order(local), order(base));
    const primary = localMoved ? local : remote;
    const secondary = localMoved ? remote : local;
    const result = primary.map(rowId).filter(id => merged.has(id));
    // Incorporate independent additions in their surrounding order.
    for (const [index, row] of secondary.entries()) {
        const id = rowId(row);
        if (!merged.has(id) || result.includes(id)) continue;
        const previous = secondary.slice(0, index).map(rowId).reverse().find(candidate => result.includes(candidate));
        const next = secondary.slice(index + 1).map(rowId).find(candidate => result.includes(candidate));
        const position = previous != null ? result.indexOf(previous) + 1 : next != null ? result.indexOf(next) : result.length;
        result.splice(position, 0, id);
    }
    if (!sameState(result.filter(id => existing.has(id)), chosen)) throw new MergeConflict(`Changes to ${label} order overlap.`);
    return result.map(id => merged.get(id));
}
// Conflicts stop synchronization; they never silently pick a winning device.
function mergeStates(base, local, remote, today = localToday()) {
    const copies = [base, local, remote].map(state => canonicalState(state, today));
    const previousPurchases = new Set(copies[0].expiry_items.map(row => row.id));
    const addedPurchases = copies.slice(1).map(state => state.expiry_items.filter(row => !previousPurchases.has(row.id)));
    const exclusivePurchases = addedPurchases.map((rows, index) => rows.filter(row => !addedPurchases[1 - index].some(other => other.id === row.id)));
    for (const entry of copies[0].plan_entries) {
        if (!entry.Item?.needed) continue;
        const completed = copies.slice(1).map(state => state.plan_entries.find(row => row.Item?.id === entry.Item.id)?.Item);
        if (!completed.every(row => row && !row.needed)) continue;
        const purchases = exclusivePurchases.map((rows, index) => rows.filter(row => row.name === completed[index].name || row.name === entry.Item.name));
        if (purchases[0].some(left => purchases[1].some(right => left.id !== right.id))) {
            throw new MergeConflict("Both copies finished the same shopping item. Choose which copy to keep before syncing its purchase records.");
        }
    }
    const result = emptyState();
    for (const [key, label] of [["plan_entries", "Plan"], ["shop_items", "Shop"], ["expiry_items", "Expiry"]]) {
        result[key] = mergeRows(...copies.map(state => state[key]), label);
    }
    return canonicalState(result, today);
}

const BRIDGE_HTML = "<!doctype html>\n<html><head><meta charset=\"utf-8\"><title>Shopping list connection</title></head>\n<body><p>Shopping list sharing service. You can return to the app.</p>\n<script>\n(() => {\n    const settings = /*BRIDGE_SETTINGS*/null;\n    if (!settings) return;\n    const channel = \"shopping-list-sharing-v1\";\n    // HtmlService adds its own sandbox frame. Send readiness up the ancestor\n    // chain using the exact app origin, rather than assuming one iframe layer.\n    let ancestor = window.parent;\n    for (let depth = 0; depth < 8; depth++) {\n        ancestor.postMessage({ channel, nonce: settings.nonce, type: \"ready\" }, settings.origin);\n        if (ancestor === ancestor.parent) break;\n        ancestor = ancestor.parent;\n    }\n    window.addEventListener(\"message\", event => {\n        const message = event.data;\n        if (event.origin !== settings.origin || !message || message.channel !== channel\n            || message.nonce !== settings.nonce || message.type !== \"request\"\n            || !Number.isSafeInteger(message.id)) return;\n        const reply = result => event.source.postMessage({ channel, nonce: settings.nonce,\n            type: \"response\", id: message.id, result }, settings.origin);\n        google.script.run.withSuccessHandler(reply).withFailureHandler(() => reply({\n            ok: false, code: \"authorization\", message: \"The owner needs to approve the sharing script in Google before this list can sync.\"\n        })).handleSharedRequest(message.request);\n    });\n})();\n</script></body></html>\n";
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
