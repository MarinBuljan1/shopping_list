import test from "node:test";
import assert from "node:assert/strict";
import { SheetTransport } from "../src/sharing/transport.mjs";

function browserBoundary(context) {
    const previous = new Map(["window", "document"].map(key => [key, Object.getOwnPropertyDescriptor(globalThis, key)]));
    const listeners = new Set();
    const frames = [];
    Object.defineProperty(globalThis, "window", { configurable: true, value: {
        addEventListener: (_, handler) => listeners.add(handler), removeEventListener: (_, handler) => listeners.delete(handler),
    } });
    Object.defineProperty(globalThis, "document", { configurable: true, value: {
        createElement: () => ({ removed: false, remove() { this.removed = true; } }),
        body: { append: frame => frames.push(frame) },
    } });
    context.after(() => { for (const [key, descriptor] of previous) { if (descriptor) Object.defineProperty(globalThis, key, descriptor); else delete globalThis[key]; } });
    return { frames, emit: event => { for (const listener of listeners) listener(event); }, listeners };
}
const invite = { v: 1, endpoint: "https://script.google.com/macros/s/test_deployment/exec", sheet_id: "test_sheet_12345", secret: "s".repeat(43) };
const channel = "shopping-list-sharing-v1";
const origin = "https://abc-script.googleusercontent.com";
const settle = () => new Promise(resolve => setImmediate(resolve));

test("bridge handshakes reject foreign origins/nonces and send credentials only to the verified peer", async context => {
    let transport;
    context.after(() => transport?.close());
    const browser = browserBoundary(context);
    transport = new SheetTransport(invite);
    let sent;
    const peer = { postMessage(message, target) { sent = { message, target }; } };
    const ready = { channel, nonce: transport.nonce, type: "ready" };
    browser.emit({ origin: "https://evil.test", source: peer, data: ready });
    browser.emit({ origin, source: peer, data: { ...ready, nonce: "wrong" } });
    assert.equal(transport.peer, undefined);
    browser.emit({ origin, source: peer, data: ready });
    const reading = transport.request("read");
    await settle();
    assert.equal(sent.target, origin);
    assert.equal(sent.message.request.secret, invite.secret);
    assert.ok(!browser.frames[0].src.includes(invite.secret));
    const response = { channel, nonce: transport.nonce, type: "response", id: sent.message.id,
        result: { ok: true, protocol: 1, revision: "a".repeat(64) } };
    browser.emit({ origin, source: {}, data: response });
    assert.equal(transport.pending.size, 1);
    browser.emit({ origin, source: peer, data: response });
    assert.equal((await reading).ok, true);
    assert.equal(transport.pending.size, 0);
});

test("readiness failure removes the failed frame so a later sync can reconnect", async context => {
    const browser = browserBoundary(context);
    const transport = new SheetTransport(invite);
    const reading = transport.request("read");
    transport.rejectReady(new Error("Approval required"));
    await assert.rejects(reading, /Approval required/);
    assert.equal(transport.closed, true);
    assert.equal(browser.frames[0].removed, true);
    assert.equal(browser.listeners.size, 0);
});

test("closing the bridge rejects pending RPC and suppresses late messages", async context => {
    const browser = browserBoundary(context);
    const transport = new SheetTransport(invite);
    const peer = { postMessage() {} };
    browser.emit({ origin, source: peer, data: { channel, nonce: transport.nonce, type: "ready" } });
    const reading = transport.request("read");
    await settle();
    transport.close();
    await assert.rejects(reading, /closed/);
    assert.equal(browser.listeners.size, 0);
    assert.equal(transport.pending.size, 0);
});
