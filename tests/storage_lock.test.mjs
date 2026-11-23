import assert from "node:assert/strict";
import test from "node:test";
import { requestEditAccess } from "../src/storage_lock.mjs";

// Model the browser boundary: exclusive requests queue, pending requests can
// abort, and a granted lock is held until its callback's promise settles.
function exclusiveLocks() {
    const queues = new Map();
    const running = new Set();

    function grantNext(name) {
        const queue = queues.get(name);
        if (running.has(name) || !queue?.length) return;
        const request = queue.shift();
        running.add(name);
        request.signal.removeEventListener("abort", request.abort);
        Promise.resolve().then(() => request.callback({ name })).then(
            request.resolve,
            request.reject,
        ).finally(() => {
            running.delete(name);
            grantNext(name);
        });
    }

    return {
        request(name, { signal }, callback) {
            return new Promise((resolve, reject) => {
                signal.throwIfAborted();
                const queue = queues.get(name) ?? [];
                queues.set(name, queue);
                const request = { signal, callback, resolve, reject, abort: null };
                request.abort = () => {
                    queue.splice(queue.indexOf(request), 1);
                    reject(signal.reason);
                };
                signal.addEventListener("abort", request.abort, { once: true });
                queue.push(request);
                queueMicrotask(() => grantNext(name));
            });
        },
    };
}

function installLocks(context, locks) {
    const previous = Object.getOwnPropertyDescriptor(globalThis, "navigator");
    Object.defineProperty(globalThis, "navigator", {
        configurable: true,
        value: { locks },
    });
    context.after(() => {
        if (previous) Object.defineProperty(globalThis, "navigator", previous);
        else delete globalThis.navigator;
    });
}

const settle = () => new Promise(resolve => setImmediate(resolve));

test("a second tab loads the latest list only after the first editor releases it", async context => {
    installLocks(context, exclusiveLocks());
    let savedList = ["Milk"];
    const firstStatuses = [];
    const secondStatuses = [];
    let secondList;

    const closeFirst = requestEditAccess("shopping-list-state-editor", status => {
        firstStatuses.push(status);
    });
    context.after(closeFirst);
    await settle();
    assert.deepEqual(firstStatuses, ["granted"]);

    const closeSecond = requestEditAccess("shopping-list-state-editor", status => {
        secondStatuses.push(status);
        if (status === "granted") secondList = [...savedList];
    });
    context.after(closeSecond);
    await settle();
    assert.deepEqual(secondStatuses, []);
    assert.equal(secondList, undefined);

    savedList.push("Bread");
    closeFirst();
    await settle();
    assert.deepEqual(secondStatuses, ["granted"]);
    assert.deepEqual(secondList, ["Milk", "Bread"]);
});

test("closing a waiting tab cancels its request without calling a dropped callback", async context => {
    installLocks(context, exclusiveLocks());
    const closeFirst = requestEditAccess("list", () => {});
    context.after(closeFirst);
    await settle();

    const statuses = [];
    const closeWaiting = requestEditAccess("list", status => statuses.push(status));
    await settle();
    closeWaiting();
    closeFirst();
    await settle();
    assert.deepEqual(statuses, []);
});

test("missing Web Locks blocks editing instead of allowing uncoordinated writes", context => {
    installLocks(context, undefined);
    const statuses = [];
    const cleanup = requestEditAccess("list", status => statuses.push(status));
    assert.deepEqual(statuses, ["unavailable"]);
    cleanup();
});

test("a rejected lock request reports a failure", async context => {
    installLocks(context, { request: () => Promise.reject(new Error("Denied")) });
    const statuses = [];
    const cleanup = requestEditAccess("list", status => statuses.push(status));
    context.after(cleanup);
    await settle();
    assert.deepEqual(statuses, ["failed"]);
});

test("a synchronous lock failure reports a failure", context => {
    installLocks(context, { request() { throw new Error("Denied"); } });
    const statuses = [];
    const cleanup = requestEditAccess("list", status => statuses.push(status));
    assert.deepEqual(statuses, ["failed"]);
    cleanup();
});

test("cleanup suppresses a late rejection after the Rust callback is dropped", async context => {
    let rejectRequest;
    installLocks(context, {
        request: () => new Promise((_, reject) => { rejectRequest = reject; }),
    });
    const statuses = [];
    const cleanup = requestEditAccess("list", status => statuses.push(status));
    cleanup();
    rejectRequest(new Error("Cancelled"));
    await settle();
    assert.deepEqual(statuses, []);
});
