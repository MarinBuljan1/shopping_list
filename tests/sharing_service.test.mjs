import test from "node:test";
import assert from "node:assert/strict";
import vm from "node:vm";
import { readFile } from "node:fs/promises";
import { createHash } from "node:crypto";
import { canonicalState, emptyState } from "../src/sharing/schema.mjs";

const schema = (await readFile(new URL("../src/sharing/schema.mjs", import.meta.url), "utf8")).replace(/^export /gm, "");
const service = await readFile(new URL("../apps_script/Code.gs", import.meta.url), "utf8");
const bridge = await readFile(new URL("../apps_script/Bridge.html", import.meta.url), "utf8");
const clone = value => JSON.parse(JSON.stringify(value));
const secret = "s".repeat(43);
const digest = value => createHash("sha256").update(value).digest("hex");
const config = { spreadsheet_id: "owned_sheet_123456", secret_hash: digest(secret), allowed_origin: "https://app.test" };
const sample = () => canonicalState({ ...emptyState(), plan_entries: [{ Item: {
    id: 1, name: "=literal item", needed: false, default_expiry_days: null, note: "+literal note",
} }] });

// Small in-memory boundary for the actual Apps Script source, rather than a
// second service implementation. Range reads/writes and backups are observable.
class Sheet {
    constructor(book, name, rows = []) { this.book = book; this.name = name; this.rows = clone(rows); this.formula = false; this.failWrite = false; }
    getLastRow() { let size = this.rows.length; while (size && this.rows[size - 1].every(cell => cell === "")) size--; return size; }
    getLastColumn() { return this.rows.length ? Math.max(...this.rows.map(row => row.length)) : 0; }
    getMaxRows() { return 1000; }
    getMaxColumns() { return 26; }
    insertRowsAfter() {}
    insertColumnsAfter() {}
    setFrozenRows() { if (this.book.failFormatting) throw new Error("Formatting denied"); }
    setName(name) { this.name = name; return this; }
    copyTo(book) { const copy = new Sheet(book, "Copy", this.rows); book.sheets.push(copy); return copy; }
    getRange(row, column, height, width) {
        return {
            getValues: () => Array.from({ length: height }, (_, y) => Array.from({ length: width }, (_, x) => this.rows[row - 1 + y]?.[column - 1 + x] ?? "")),
            getFormulas: () => Array.from({ length: height }, () => Array.from({ length: width }, () => this.formula ? "=formula" : "")),
            setValues: values => {
                if (this.failWrite) throw new Error("Write denied");
                this.rows = clone(values).map(cells => cells.map(cell => typeof cell === "string" && cell.startsWith("'") ? cell.slice(1) : cell));
            },
            setFontWeight() {}, setNumberFormat() {},
        };
    }
}
function harness(options = {}) {
    const book = {
        sheets: [], opens: 0, failFormatting: false,
        getUrl: () => "https://docs.google.com/spreadsheets/d/owned_sheet_123456/edit",
        getSpreadsheetTimeZone: () => Object.hasOwn(options, "sheetZone") ? options.sheetZone : "Etc/UTC",
        getSheetByName(name) { return this.sheets.find(sheet => sheet.name === name) || null; },
        insertSheet(name) { const sheet = new Sheet(this, name); this.sheets.push(sheet); return sheet; },
    };
    const lock = { held: false, available: true, tryLock() { if (!this.available || this.held) return false; this.held = true; return true; }, releaseLock() { this.held = false; } };
    const context = vm.createContext({
        SHARED_LIST_CONFIG: { ...config, time_zone: options.configuredZone }, BRIDGE_HTML: bridge,
        SpreadsheetApp: { openById(id) { assert.equal(id, config.spreadsheet_id); book.opens++; return book; }, flush() {} },
        Session: { getScriptTimeZone: () => Object.hasOwn(options, "scriptZone") ? options.scriptZone : "Etc/UTC" },
        LockService: { getScriptLock: () => lock },
        Utilities: { DigestAlgorithm: { SHA_256: "sha256" }, Charset: { UTF_8: "utf8" },
            computeDigest: (_, value) => Array.from(createHash("sha256").update(value).digest()),
            formatDate: (date, zone) => {
                assert.equal(typeof zone, "string", "Google requires a string timeZone");
                assert.ok(zone.trim());
                return date.toISOString().slice(0, 10);
            }, getUuid: () => "unique-backup-id",
        },
        HtmlService: { XFrameOptionsMode: { ALLOWALL: "all" }, createHtmlOutput: html => ({ html, setXFrameOptionsMode() { return this; } }) },
    });
    vm.runInContext(schema + "\n" + service, context);
    const request = (method, fields = {}) => clone(context.handleSharedRequest({ protocol: 1, secret, method, ...fields }));
    const initialize = state => { const current = request("read"); return request("initialize", { state, expected_revision: current.revision }); };
    return { book, lock, request, initialize, context };
}

test("authentication is checked before opening any spreadsheet", () => {
    const h = harness();
    const reply = h.request("read", { secret: "wrong" });
    assert.equal(reply.code, "access");
    assert.equal(h.book.opens, 0);
    assert.equal(h.lock.held, false);
});

test("blank Sheets initialize and literal text survives without becoming formulas", () => {
    const h = harness();
    assert.equal(h.request("read").setup_required, true);
    const reply = h.initialize(sample());
    assert.equal(reply.ok, true);
    assert.deepEqual(reply.state, sample());
    assert.equal(h.lock.held, false);
    assert.equal(h.book.getSheetByName("Shopping List").rows[2][2], "=literal item");
});

test("stale revisions cannot overwrite either app or manual Sheet changes", () => {
    const h = harness();
    const initial = h.initialize(sample());
    const updated = sample();
    updated.plan_entries[0].Item.note = "First writer";
    assert.equal(h.request("write", { state: updated, expected_revision: initial.revision }).ok, true);
    assert.equal(h.request("write", { state: sample(), expected_revision: initial.revision }).code, "conflict");
    const current = h.request("read");
    h.book.getSheetByName("Shopping List").rows[2][2] = "Manually renamed";
    assert.equal(h.request("write", { state: sample(), expected_revision: current.revision }).code, "conflict");
    assert.equal(h.request("read").state.plan_entries[0].Item.name, "Manually renamed");
});

test("initial replacement backs up the owned table and preserves unrelated tabs", () => {
    const h = harness();
    h.book.sheets.push(new Sheet(h.book, "Personal notes", [["Keep this"]]));
    h.book.sheets.push(new Sheet(h.book, "Shopping List", [["Old content"]]));
    assert.equal(h.initialize(sample()).ok, true);
    const backup = h.book.sheets.find(sheet => sheet.name.startsWith("Shopping backup"));
    assert.deepEqual(backup.rows, [["Old content"]]);
    assert.deepEqual(h.book.getSheetByName("Personal notes").rows, [["Keep this"]]);
});

test("malformed or formula-containing tables stop ordinary writes", () => {
    const h = harness();
    h.initialize(sample());
    const sheet = h.book.getSheetByName("Shopping List");
    sheet.rows[1][0] = "Broken header";
    const broken = h.request("read");
    assert.equal(broken.setup_required, true);
    assert.equal(h.request("write", { state: sample(), expected_revision: broken.revision }).code, "invalid_sheet");
    assert.equal(sheet.rows[1][0], "Broken header");
    h.initialize(sample());
    sheet.formula = true;
    assert.match(h.request("read").message, /Formulas/);
});

test("busy and failed writes preserve data; cosmetic formatting failure does not fail a save", () => {
    const h = harness();
    const initial = h.initialize(sample());
    h.lock.available = false;
    assert.equal(h.request("write", { state: sample(), expected_revision: initial.revision }).code, "busy");
    h.lock.available = true;
    const sheet = h.book.getSheetByName("Shopping List");
    const before = clone(sheet.rows);
    sheet.failWrite = true;
    assert.equal(h.request("write", { state: emptyState(), expected_revision: initial.revision }).ok, false);
    assert.deepEqual(sheet.rows, before);
    assert.equal(h.lock.held, false);
    sheet.failWrite = false;
    h.book.failFormatting = true;
    assert.equal(h.request("write", { state: emptyState(), expected_revision: initial.revision }).ok, true);
    assert.deepEqual(h.request("read").state, emptyState());
});

test("bridge setup validates the nonce and pins messages to the configured app origin", () => {
    const h = harness();
    assert.ok(!h.context.doGet({ parameter: { nonce: "bad" } }).html.includes("google.script.run"));
    const page = h.context.doGet({ parameter: { nonce: "n".repeat(43) } }).html;
    assert.ok(page.includes(config.allowed_origin));
    assert.ok(!page.includes(secret));
    assert.ok(page.includes("event.origin !== settings.origin"));
});


test("missing or non-string script time zones can still initialize and sync the Sheet", () => {
    for (const scriptZone of [null, undefined, {}, 10, ""]) {
        const h = harness({ scriptZone, configuredZone: "Australia/Sydney" });
        assert.equal(h.initialize(sample()).ok, true);
        assert.deepEqual(h.request("read").state, sample());
        assert.equal(h.context.timeZone_(scriptZone), "Australia/Sydney");
    }
    const h = harness({ scriptZone: null });
    assert.equal(h.initialize(sample()).ok, true);
    assert.equal(h.context.timeZone_(null), "Etc/UTC");
});

test("date-valued Sheet cells use a string fallback when the Sheet time zone is unset", () => {
    const h = harness({ sheetZone: null, configuredZone: "Australia/Sydney" });
    const sheet = h.book.insertSheet("Shopping List");
    sheet.rows = [[vm.runInContext('new Date("2026-12-02T00:00:00Z")', h.context)]];
    assert.equal(h.context.cells_(sheet, null).rows[0][0], "2026-12-02");
});


test("matching revisions return a compact response and manual Sheet edits return the list", () => {
    const h = harness();
    const saved = h.initialize(sample());
    const unchanged = h.request("read", { known_revision: saved.revision });
    assert.deepEqual(unchanged, { ok: true, protocol: 1, revision: saved.revision, unchanged: true });
    assert.ok(JSON.stringify(unchanged).length < JSON.stringify(saved).length);
    h.book.getSheetByName("Shopping List").rows[2][2] = "Manually changed";
    const changed = h.request("read", { known_revision: saved.revision });
    assert.notEqual(changed.revision, saved.revision);
    assert.equal(changed.state.plan_entries[0].Item.name, "Manually changed");
    assert.equal(changed.unchanged, undefined);
});

test("matching cell values cannot hide formulas or an invalid shopping table", () => {
    const h = harness();
    const saved = h.initialize(sample());
    h.book.getSheetByName("Shopping List").formula = true;
    const reply = h.request("read", { known_revision: saved.revision });
    assert.equal(reply.setup_required, true);
    assert.equal(reply.unchanged, undefined);
});

test("a new day refreshes derived dates even when the Sheet cells are unchanged", () => {
    const h = harness();
    let day = 20000;
    h.context.today_ = () => day;
    const state = sample();
    state.plan_entries[0].Item.needed = true;
    state.plan_entries[0].Item.default_expiry_days = 3;
    h.initialize(state);
    const sheet = h.book.getSheetByName("Shopping List");
    sheet.rows[2][8] = "";
    const before = h.request("read");
    day++;
    const after = h.request("read", { known_revision: before.revision });
    assert.notEqual(after.revision, before.revision);
    assert.equal(after.state.shop_items[0].expiry_date, day + 3);
    assert.equal(after.unchanged, undefined);
});
