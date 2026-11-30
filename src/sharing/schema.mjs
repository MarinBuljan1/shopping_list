// Shared by the browser and the Apps Script service. No browser/Google APIs here.
export const PROTOCOL = 1;
export const MAX_ENTRY_ID = 4503599627370495;
export const TABLE_MARKER = "Shopping List / shared v1";
export const TABLE_HEADERS = ["Type", "ID", "Name", "Level", "Needed", "Default expiry days", "Note", "Picked up", "Expiry date", "Date mode"];

function fail(message) { throw new Error(message); }
export class MergeConflict extends Error {}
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
export function emptyState() {
    return { schema_version: 2, next_id: 1, plan_entries: [], shop_items: [], expiry_items: [] };
}
export function localToday(now = new Date()) {
    return Math.floor(Date.UTC(now.getFullYear(), now.getMonth(), now.getDate()) / 86400000);
}

// Strip device-only collapse/visibility preferences and rebuild derived shop rows.
// No unknown schema, malformed record, or duplicate ID is silently imported.
export function canonicalState(input, today = localToday()) {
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

export function parseState(serialized, today) {
    if (typeof serialized !== "string" || serialized.length > 2000000) fail("The shared list is too large.");
    return canonicalState(JSON.parse(serialized), today);
}
export function sameState(left, right) { return JSON.stringify(left) === JSON.stringify(right); }
export function isoDate(epoch) {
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
export function stateToTable(input, today) {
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
export function tableToState(rows, today = localToday()) {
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
export function mergeStates(base, local, remote, today = localToday()) {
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
