import { canonicalState, mergeStates, sameState, MergeConflict } from "./schema.mjs";

export function validSnapshot(reply) {
    if (reply.setup_required) throw new Error(reply.message || "The shared Sheet needs setup. Ask its owner to finish setup or repair the Shopping List tab.");
    return { ...reply, state: canonicalState(reply.state) };
}

// The caller persists state + acknowledged base in one localStorage value.
// New local edits during a network request are merged back before applying it.
export class SyncSession {
    constructor({ transport, base, local, apply, report, reschedule, revision = null }) {
        this.transport = transport;
        this.base = canonicalState(base);
        this.revision = revision;
        this.local = canonicalState(local);
        this.apply = apply;
        this.report = report;
        this.reschedule = reschedule;
        this.running = false;
        this.closed = false;
        this.conflicted = false;
    }
    update(local) { this.local = canonicalState(local); }
    close() { this.closed = true; this.transport.close(); }

    commit(local, base) {
        if (this.closed) return;
        if (!sameState(this.base, base) || !sameState(this.local, local)) this.apply(local, base);
        this.base = base;
        this.local = local;
    }

    async sync() {
        if (this.closed || this.running || this.conflicted || this.suspended) return;
        this.running = true;
        let succeeded = false;
        this.report("syncing", "Syncing the shared list…");
        try {
            const reply = await this.transport.request("read", this.revision ? { known_revision: this.revision } : {});
            if (this.closed || this.suspended) return;
            let remote;
            if (reply.unchanged === true) {
                // Only reuse the acknowledged base when the server confirms
                // exactly the revision we cached. Local edits remain separate.
                if (!this.revision || reply.revision !== this.revision || reply.setup_required || reply.state != null) {
                    throw new Error("The sharing service returned an invalid unchanged response. Your local list has been kept.");
                }
                remote = { ...reply, state: this.base };
            } else {
                // Older deployments ignore known_revision and return a full snapshot.
                remote = validSnapshot(reply);
            }
            const before = this.local;
            const merged = mergeStates(this.base, before, remote.state);
            if (!sameState(merged, remote.state)) {
                remote = validSnapshot(await this.transport.request("write", { state: merged, expected_revision: remote.revision }));
            }
            if (this.closed || this.suspended) return;
            const local = mergeStates(before, this.local, remote.state);
            this.commit(local, remote.state);
            this.revision = remote.revision;
            succeeded = true;
            this.report("connected", sameState(local, remote.state) ? "Shared list is up to date." : "Your latest changes are waiting to sync.");
        } catch (error) {
            if (this.closed) return;
            this.conflicted = error instanceof MergeConflict;
            this.report(this.conflicted ? "conflict" : "error", error.message || "Sync failed. Your local changes have been kept.");
            if (error.code === "conflict") this.reschedule();
        } finally {
            this.running = false;
            if (succeeded && !this.closed && !this.conflicted && !sameState(this.local, this.base)) this.reschedule();
        }
    }

    async resolve(choice) {
        if (this.closed || this.running) throw new Error("Wait for the current sync to finish.");
        this.running = true;
        this.report("connecting", "Applying your chosen copy…");
        try {
            let remote = validSnapshot(await this.transport.request("read"));
            if (this.closed) return;
            if (choice === "app") remote = validSnapshot(await this.transport.request("write", {
                state: this.local, expected_revision: remote.revision, backup: true,
            }));
            else if (choice !== "sheet") throw new Error("Choose the app copy or Sheet copy.");
            if (this.closed) return;
            this.apply(remote.state, remote.state);
            this.base = remote.state;
            this.revision = remote.revision;
            this.local = remote.state;
            this.conflicted = false;
            this.report("connected", "The shared list is up to date.");
        } finally { this.running = false; }
    }
}
