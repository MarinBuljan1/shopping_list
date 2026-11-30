import test from "node:test";
import assert from "node:assert/strict";
import { canonicalState, emptyState, stateToTable, tableToState, mergeStates, MergeConflict } from "../src/sharing/schema.mjs";
import { decodeInvitation, encodeInvitation, invitationLink, parseSheetLink } from "../src/sharing/invitations.mjs";

const today = 20781;
const item = (id, name = "Milk") => ({ Item: { id, name, needed: false, default_expiry_days: null, note: "" } });
const state = (...entries) => canonicalState({ ...emptyState(), plan_entries: entries }, today);
const clone = value => JSON.parse(JSON.stringify(value));

test("Sheet table round-trips headings, notes, trip choices, and expiry records", () => {
    const original = state({ Heading: { id: 1, name: "Groceries", level: 0 } }, item(2), { Heading: { id: 3, name: "Dairy", level: 1 } }, item(4));
    original.plan_entries[1].Item.needed = true;
    original.plan_entries[1].Item.default_expiry_days = 4;
    original.plan_entries[1].Item.note = "Two bottles\n=not a formula";
    original.shop_items = [{ item_id: 2, picked_up: true, expiry_date: today + 2, date_mode: "Manual" }];
    original.expiry_items = [{ id: 5, name: "Bread", expiry_date: today - 1 }];
    assert.deepEqual(tableToState(stateToTable(original, today), today), canonicalState(original, today));
});

test("device preferences and sharing credentials never enter the shared snapshot", () => {
    const original = state({ Heading: { id: 1, name: "Shop", level: 0 } }, item(2));
    original.schema_version = 3;
    original.shared_list = { invitation: "device credential", base: {} };
    Object.assign(original.plan_entries[0].Heading, { collapsed_plan: true, collapsed_shop: true, revealed_in_plan: true });
    const serialized = JSON.stringify(canonicalState(original, today));
    assert.ok(!serialized.includes("credential"));
    assert.ok(!serialized.includes("collapsed"));
    assert.ok(!serialized.includes("revealed"));
});

test("large device IDs travel through the Sheet as exact decimal text", () => {
    const original = state(item(4503599627370495));
    const table = stateToTable(original, today);
    assert.equal(table[2][1], "4503599627370495");
    assert.deepEqual(tableToState(table, today), original);
});

test("invalid tables, duplicate IDs, invalid dates, and unknown schemas are rejected", () => {
    assert.throws(() => canonicalState({ ...emptyState(), schema_version: 9 }), /unsupported/);
    assert.throws(() => state(item(1), item(1)), /duplicate/);
    assert.throws(() => state(item(Number.MAX_SAFE_INTEGER)), /range/);
    const table = stateToTable(state(item(1)), today);
    table[1][0] = "Changed header";
    assert.throws(() => tableToState(table, today), /column headings/);
    const invalidDate = stateToTable(state(item(1)), today);
    invalidDate[2][4] = true;
    invalidDate[2][8] = "2026-02-30";
    assert.throws(() => tableToState(invalidDate, today), /invalid/);
});

test("manual Sheet selections receive a default expiry without changing manual dates", () => {
    const table = stateToTable(state(item(1)), today);
    table[2][4] = "TRUE";
    table[2][5] = 5;
    assert.equal(tableToState(table, today).shop_items[0].expiry_date, today + 5);
    table[2][9] = "Manual";
    assert.equal(tableToState(table, today).shop_items[0].expiry_date, null);
});

test("independent additions and independent fields on the same item merge", () => {
    const base = state(item(1));
    const local = clone(base);
    const remote = clone(base);
    local.plan_entries[0].Item.note = "Two bottles";
    remote.plan_entries[0].Item.name = "Whole milk";
    local.plan_entries.push(item(200, "Bread"));
    remote.plan_entries.push(item(300, "Eggs"));
    const merged = mergeStates(base, local, remote, today);
    assert.equal(merged.plan_entries[0].Item.name, "Whole milk");
    assert.equal(merged.plan_entries[0].Item.note, "Two bottles");
    assert.deepEqual(new Set(merged.plan_entries.map(row => row.Item.id)), new Set([1, 200, 300]));
});

test("same-field edits, delete/edit races, duplicate new IDs, and incompatible reorderings conflict", () => {
    const base = state(item(1), item(2), item(3));
    const local = clone(base);
    const remote = clone(base);
    local.plan_entries[0].Item.name = "Local";
    remote.plan_entries[0].Item.name = "Remote";
    assert.throws(() => mergeStates(base, local, remote, today), MergeConflict);
    remote.plan_entries.shift();
    assert.throws(() => mergeStates(base, local, remote, today), MergeConflict);
    assert.throws(() => mergeStates(emptyState(), state(item(1, "A")), state(item(1, "B")), today), MergeConflict);
    const firstOrder = { ...base, plan_entries: [base.plan_entries[1], base.plan_entries[0], base.plan_entries[2]] };
    const secondOrder = { ...base, plan_entries: [base.plan_entries[0], base.plan_entries[2], base.plan_entries[1]] };
    assert.throws(() => mergeStates(base, firstOrder, secondOrder, today), MergeConflict);
});

test("one device's reordering survives another device's content edit", () => {
    const base = state(item(1), item(2));
    const local = clone(base);
    local.plan_entries.reverse();
    const remote = clone(base);
    remote.plan_entries[0].Item.note = "Note";
    const merged = mergeStates(base, local, remote, today);
    assert.deepEqual(merged.plan_entries.map(row => row.Item.id), [2, 1]);
    assert.equal(merged.plan_entries[1].Item.note, "Note");
});

test("concurrent finishes of the same item pause instead of inventing duplicate purchases", () => {
    const base = state(item(1));
    base.plan_entries[0].Item.needed = true;
    const selected = canonicalState(base, today);
    const local = state(item(1));
    const remote = state(item(1));
    local.expiry_items.push({ id: 100, name: "Milk", expiry_date: today + 3 });
    remote.expiry_items.push({ id: 200, name: "Milk", expiry_date: today + 3 });
    assert.throws(() => mergeStates(selected, local, remote, today), /Both copies finished/);
    local.expiry_items.push(remote.expiry_items[0]);
    assert.deepEqual(mergeStates(selected, local, local, today), canonicalState(local, today));
    assert.deepEqual(mergeStates(selected, local, remote, today), canonicalState(local, today));
});

const invitation = { v: 1, endpoint: "https://script.google.com/macros/s/test_deployment/exec", secret: "s".repeat(43), sheet_id: "sheet_id_123456789" };
test("invitations round-trip as codes and fragment-only links", () => {
    const code = encodeInvitation(invitation);
    assert.deepEqual(decodeInvitation(code), invitation);
    const link = invitationLink(invitation, "https://example.test/shopping_list/?old=1");
    assert.equal(new URL(link).pathname, "/shopping_list/");
    assert.equal(new URL(link).search, "");
    assert.deepEqual(decodeInvitation(link), invitation);
});

test("invitations reject foreign endpoints, missing credentials, and oversized payloads", () => {
    assert.throws(() => encodeInvitation({ ...invitation, endpoint: "https://evil.test/exec" }), /Google Apps Script/);
    assert.throws(() => encodeInvitation({ ...invitation, secret: "" }), /invalid/);
    assert.throws(() => decodeInvitation("x".repeat(4097)), /too long/);
    assert.throws(() => decodeInvitation("https://docs.google.com/spreadsheets/d/sheet_id_123456789/edit"), /invitation/);
    assert.equal(parseSheetLink("https://docs.google.com/spreadsheets/d/sheet_id_123456789/edit#gid=0"), invitation.sheet_id);
    assert.throws(() => parseSheetLink("https://evil.test/spreadsheets/d/sheet_id_123456789"), /normal Google Sheet/);
});
