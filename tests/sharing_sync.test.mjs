import test from "node:test";
import assert from "node:assert/strict";
import { canonicalState, emptyState } from "../src/sharing/schema.mjs";
import { SyncSession } from "../src/sharing/sync.mjs";

const clone = value => JSON.parse(JSON.stringify(value));
const item = (id, name) => ({ Item: { id, name, needed: false, default_expiry_days: null, note: "" } });
const initial = () => canonicalState({ ...emptyState(), plan_entries: [item(1, "Milk")] });
class MemorySheet {
    constructor() { this.state = initial(); this.revision = 1; this.writes = 0; this.backups = 0; this.reads = []; this.conditional = true; }
    async request(method, fields = {}) {
        if (method === "read") {
            this.reads.push(fields);
            if (this.conditional && fields.known_revision === String(this.revision)) {
                return { unchanged: true, revision: String(this.revision) };
            }
        }
        if (method === "write") {
            if (fields.expected_revision !== String(this.revision)) throw Object.assign(new Error("Changed"), { code: "conflict" });
            this.state = canonicalState(fields.state);
            this.revision++;
            this.writes++;
            if (fields.backup) this.backups++;
        }
        return { state: clone(this.state), revision: String(this.revision) };
    }
    close() {}
}
function device(sheet, local = initial()) {
    const results = { applied: [], statuses: [], scheduled: 0 };
    const session = new SyncSession({ transport: sheet, base: initial(), local,
        apply: (state, base) => results.applied.push({ state: clone(state), base: clone(base) }),
        report: (phase, message) => results.statuses.push({ phase, message }),
        reschedule: () => results.scheduled++,
    });
    return { session, results };
}

test("two devices combine independent additions without losing either list", async () => {
    const sheet = new MemorySheet();
    const a = device(sheet);
    const b = device(sheet);
    a.session.local.plan_entries.push(item(100, "Bread"));
    b.session.local.plan_entries.push(item(200, "Eggs"));
    await a.session.sync();
    await b.session.sync();
    await a.session.sync();
    assert.deepEqual(new Set(sheet.state.plan_entries.map(row => row.Item.id)), new Set([1,100,200]));
    assert.deepEqual(a.session.local, b.session.local);
});

test("overlapping edits pause, and explicit app selection backs up before replacement", async () => {
    const sheet = new MemorySheet();
    sheet.state.plan_entries[0].Item.note = "Remote note";
    const { session, results } = device(sheet);
    session.local.plan_entries[0].Item.note = "Local note";
    await session.sync();
    assert.equal(results.statuses.at(-1).phase, "conflict");
    assert.equal(sheet.writes, 0);
    assert.equal(results.applied.length, 0);
    await session.resolve("app");
    assert.equal(sheet.state.plan_entries[0].Item.note, "Local note");
    assert.equal(sheet.backups, 1);
    assert.equal(session.conflicted, false);
});

test("an edit made during a write remains pending after the acknowledgement", async () => {
    const sheet = new MemorySheet();
    let release;
    const original = sheet.request.bind(sheet);
    sheet.request = async (method, fields) => {
        const reply = await original(method, fields);
        if (method === "write") await new Promise(resolve => { release = resolve; });
        return reply;
    };
    const { session, results } = device(sheet);
    await session.sync();
    session.local.plan_entries[0].Item.note = "First edit";
    const syncing = session.sync();
    while (!release) await new Promise(resolve => setImmediate(resolve));
    const latest = clone(session.local);
    latest.plan_entries[0].Item.note = "Second edit";
    session.update(latest);
    release();
    await syncing;
    assert.equal(session.local.plan_entries[0].Item.note, "Second edit");
    assert.equal(session.base.plan_entries[0].Item.note, "First edit");
    assert.equal(results.applied.at(-1).state.plan_entries[0].Item.note, "Second edit");
});

test("a lost write response is reconciled without submitting the same write again", async () => {
    const sheet = new MemorySheet();
    const original = sheet.request.bind(sheet);
    let loseResponse = true;
    sheet.request = async (method, fields) => {
        const reply = await original(method, fields);
        if (method === "write" && loseResponse) { loseResponse = false; throw new Error("Network lost"); }
        return reply;
    };
    const { session, results } = device(sheet);
    await session.sync();
    session.local.plan_entries.push(item(2, "Bread"));
    await session.sync();
    assert.equal(session.revision, "1");
    assert.equal(results.applied.length, 0);
    assert.deepEqual(session.base, initial());
    await session.sync();
    assert.equal(sheet.writes, 1);
    assert.deepEqual(session.base, sheet.state);
});

test("network and local-persistence failures retain the last acknowledged baseline", async () => {
    const sheet = new MemorySheet();
    const { session, results } = device(sheet);
    session.transport = { request: async () => { throw new Error("Offline"); } };
    session.local.plan_entries.push(item(2, "Bread"));
    await session.sync();
    assert.deepEqual(session.base, initial());
    assert.equal(results.applied.length, 0);
    assert.equal(results.scheduled, 0);
    session.transport = sheet;
    session.apply = () => { throw new Error("Storage full"); };
    await session.sync();
    assert.deepEqual(session.base, initial());
    assert.equal(session.local.plan_entries.length, 2);
});

test("closing a session suppresses a delayed remote replacement", async () => {
    const sheet = new MemorySheet();
    let release;
    sheet.request = () => new Promise(resolve => { release = resolve; });
    const { session, results } = device(sheet);
    const syncing = session.sync();
    session.close();
    release({ state: initial(), revision: "1" });
    await syncing;
    assert.equal(results.applied.length, 0);
});


test("unchanged polls send the acknowledged revision and do not apply or upload a list", async () => {
    const sheet = new MemorySheet();
    const { session, results } = device(sheet);
    await session.sync();
    await session.sync();
    assert.deepEqual(sheet.reads, [{}, { known_revision: "1" }]);
    assert.equal(sheet.writes, 0);
    assert.equal(results.applied.length, 0);
    assert.equal(results.statuses.at(-1).phase, "connected");
});

test("local edits upload after an unchanged response and advance the cached revision", async () => {
    const sheet = new MemorySheet();
    const { session } = device(sheet);
    await session.sync();
    const updated = clone(session.local);
    updated.plan_entries[0].Item.note = "Added here";
    session.update(updated);
    await session.sync();
    assert.equal(sheet.writes, 1);
    assert.equal(sheet.state.plan_entries[0].Item.note, "Added here");
    await session.sync();
    assert.equal(sheet.reads.at(-1).known_revision, "2");
    assert.equal(sheet.writes, 1);
});

test("changed remote revisions still download and merge with pending local edits", async () => {
    const sheet = new MemorySheet();
    const { session } = device(sheet);
    await session.sync();
    sheet.state.plan_entries.push(item(20, "Remote addition"));
    sheet.revision++;
    const updated = clone(session.local);
    updated.plan_entries.push(item(30, "Local addition"));
    session.update(updated);
    await session.sync();
    assert.deepEqual(new Set(session.base.plan_entries.map(row => row.Item.id)), new Set([1, 20, 30]));
    assert.deepEqual(session.local, sheet.state);
});

test("older services returning full snapshots remain compatible with revision checks", async () => {
    const sheet = new MemorySheet();
    sheet.conditional = false;
    const { session } = device(sheet);
    await session.sync();
    await session.sync();
    assert.equal(sheet.reads.at(-1).known_revision, "1");
    assert.deepEqual(session.local, sheet.state);
});

test("an unrecognised unchanged response cannot replace data or advance the cache", async () => {
    const sheet = new MemorySheet();
    const { session, results } = device(sheet);
    await session.sync();
    session.transport = { request: async () => ({ unchanged: true, revision: "unrecognised" }) };
    await session.sync();
    assert.equal(session.revision, "1");
    assert.deepEqual(session.local, initial());
    assert.equal(results.applied.length, 0);
    assert.equal(results.statuses.at(-1).phase, "error");
});
