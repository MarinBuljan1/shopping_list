import { randomCode, validateInvitation } from "./invitations.mjs";

const CHANNEL = "shopping-list-sharing-v1";
function googleFrameOrigin(origin) {
    return /^https:\/\/(?:[a-z0-9-]+-)?script\.googleusercontent\.com$/.test(origin);
}

// An HtmlService bridge avoids cross-origin POST/preflight and redirect issues.
// The invitation secret travels only in messages to the verified Google frame.
export class SheetTransport {
    constructor(invitation) {
        this.invitation = validateInvitation(invitation);
        this.nonce = randomCode();
        this.pending = new Map();
        this.sequence = 0;
        this.closed = false;
        this.frame = document.createElement("iframe");
        this.frame.hidden = true;
        this.frame.title = "Shared list connection";
        this.frame.referrerPolicy = "no-referrer";
        this.frame.src = this.invitation.endpoint + "?nonce=" + this.nonce;
        this.ready = new Promise((resolve, reject) => {
            this.rejectReady = reject;
            this.readyTimer = setTimeout(() => reject(Object.assign(new Error("The sharing service did not respond. Check your connection; the owner may need to approve the script or allow anonymous access."), { code: "service_unavailable" })), 20000);
            this.listener = event => {
                const message = event.data;
                if (!message || message.channel !== CHANNEL || message.nonce !== this.nonce || !googleFrameOrigin(event.origin)) return;
                if (message.type === "ready" && !this.peer) {
                    this.peer = event.source;
                    this.peerOrigin = event.origin;
                    clearTimeout(this.readyTimer);
                    resolve();
                } else if (message.type === "response" && event.source === this.peer && event.origin === this.peerOrigin) {
                    const pending = this.pending.get(message.id);
                    if (!pending) return;
                    clearTimeout(pending.timer);
                    this.pending.delete(message.id);
                    pending.resolve(message.result);
                }
            };
            window.addEventListener("message", this.listener);
            document.body.append(this.frame);
        });
        // Closing the component before the first request must not produce an
        // unhandled rejected readiness promise.
        this.ready.catch(() => {});
    }

    async request(method, fields = {}) {
        try { await this.ready; }
        catch (error) { this.close(); throw error; }
        if (this.closed) throw new Error("The sharing connection was closed.");
        const id = ++this.sequence;
        const result = await new Promise((resolve, reject) => {
            const timer = setTimeout(() => {
                this.pending.delete(id);
                reject(new Error("The shared-list request timed out. Your local changes are still on this device."));
            }, 30000);
            this.pending.set(id, { resolve, reject, timer });
            this.peer.postMessage({ channel: CHANNEL, nonce: this.nonce, type: "request", id,
                request: { ...fields, protocol: 1, method, secret: this.invitation.secret } }, this.peerOrigin);
        });
        if (!result || result.ok !== true) {
            const error = new Error(typeof result?.message === "string" ? result.message : "The sharing service returned an invalid response.");
            error.code = result?.code;
            throw error;
        }
        if (result.protocol !== 1 || typeof result.revision !== "string" || !/^[a-f0-9]{64}$/.test(result.revision)) {
            throw new Error("The sharing service returned an unsupported response.");
        }
        return result;
    }

    close() {
        if (this.closed) return;
        this.closed = true;
        clearTimeout(this.readyTimer);
        this.rejectReady(new Error("The sharing connection was closed."));
        window.removeEventListener("message", this.listener);
        this.frame.remove();
        for (const request of this.pending.values()) {
            clearTimeout(request.timer);
            request.reject(new Error("The sharing connection was closed."));
        }
        this.pending.clear();
    }
}
