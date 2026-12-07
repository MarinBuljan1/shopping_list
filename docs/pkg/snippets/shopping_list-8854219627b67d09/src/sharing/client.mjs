import { canonicalState, emptyState, sameState } from "./schema.mjs";
import { decodeInvitation, encodeInvitation, invitationLink } from "./invitations.mjs";
import { SheetTransport } from "./transport.mjs";
import { SHARING_SERVICE_VERSION, prepareGoogleSignIn, provisionSharing, setupCheckpoint, clearSetupCheckpoint } from "./google.mjs";
import { updateSharingService, savedOwnerProject, rememberOwnerProject, projectLink, scriptProjectId } from "./updater.mjs";
import { SyncSession, validSnapshot } from "./sync.mjs";

class SharingClient {
    constructor(onStatus, onApply) {
        this.onStatus = onStatus;
        this.onApply = onApply;
        this.appUrl = new URL("./", location.href).href;
        this.closed = false;
        this.initialized = false;
        this.busy = false;
        this.local = null;
        this.validLocal = false;
        this.invitation = null;
        this.session = null;
        this.pendingAck = null;
        this.pendingInvitation = "";
        this.setup = null;
        this.hasBackup = false;
        this.setupIssue = "";
        this.requestGoogleToken = null;
        this.serviceUpdate = { phase: "idle", message: "", project_url: "" };
        this.timer = null;
        try {
            const fragment = new URLSearchParams(location.hash.slice(1));
            if (fragment.has("share")) {
                this.pendingInvitation = encodeInvitation(decodeInvitation(fragment.get("share")));
                // Invitations are secrets: keep them out of subsequent history
                // entries, network URLs, and referrers after staging the join.
                history.replaceState(null, "", location.pathname + location.search);
            }
            this.setup = setupCheckpoint();
            this.hasBackup = localStorage.getItem("shopping-list-before-sharing") != null;
            this.report("local", this.pendingInvitation ? "Invitation received. Join to replace this device's list with the shared list." : "Your list is stored on this device.");
        } catch (error) { this.report("error", error.message); }
        this.wake = () => {
            if (!document.hidden) {
                this.report(this.phase, this.message);
                this.schedule(100);
            }
        };
        this.offline = () => {
            clearTimeout(this.timer);
            this.report(this.phase, this.message);
        };
        window.addEventListener("online", this.wake);
        window.addEventListener("offline", this.offline);
        window.addEventListener("focus", this.wake);
        document.addEventListener("visibilitychange", this.wake);
        this.poll = setInterval(() => { if (!document.hidden) this.schedule(0); }, 15000);
    }

    report(phase, message) {
        if (this.closed) return;
        this.phase = phase;
        this.message = message;
        const setup = this.setup;
        this.onStatus(JSON.stringify({ phase, message, is_connected: Boolean(this.session),
            is_online: globalThis.navigator?.onLine !== false,
            has_pending_changes: Boolean(this.session && !sameState(this.session.local, this.session.base)), can_resume: Boolean(setup),
            invitation: this.invitation ? invitationLink(this.invitation, this.appUrl) : "",
            sheet_url: this.invitation ? "https://docs.google.com/spreadsheets/d/" + this.invitation.sheet_id + "/edit" : setup?.sheet_id ? "https://docs.google.com/spreadsheets/d/" + setup.sheet_id + "/edit" : "",
            approval_url: setup?.endpoint || "",
            editor_url: setup?.script_id ? "https://script.google.com/home/projects/" + setup.script_id + "/edit" : "",
            service_update: this.serviceUpdate,
            setup_issue: this.setupIssue, pending_invitation: this.pendingInvitation, setup_mode: setup?.mode || "app", has_backup: this.hasBackup,
        }));
    }

    reportUpdate(phase, message) {
        this.serviceUpdate = { ...this.serviceUpdate, phase, message };
        this.report(this.phase, this.message);
    }

    updateLocal(serialized) {
        if (this.closed) return;
        try {
            const stored = JSON.parse(serialized);
            const local = canonicalState(stored);
            if (this.pendingAck) {
                if (!stored.shared_list || !sameState(canonicalState(stored.shared_list.base), this.pendingAck)) return;
                this.pendingAck = null;
            }
            this.local = local;
            this.validLocal = true;
            if (!this.initialized) {
                this.initialized = true;
                if (stored.shared_list) {
                    const invitation = decodeInvitation(stored.shared_list.invitation);
                    this.attach(invitation, canonicalState(stored.shared_list.base), local);
                }
            }
            if (this.session) {
                this.session.suspended = false;
                this.session.update(local);
                const pending = !sameState(local, this.session.base);
                this.report(this.phase, this.phase === "connected"
                    ? pending ? "Your latest changes are waiting to sync." : "Shared list is up to date."
                    : this.message);
                if (pending) this.schedule(700);
            }
        } catch (error) {
            this.validLocal = false;
            if (this.session) this.session.suspended = true;
            this.report("error", "Sync paused: " + error.message + " Your local list has been kept.");
        }
    }

    applySnapshot(local, base, invitation = this.invitation) {
        if (this.closed) throw new Error("The sharing panel was closed.");
        const connection = invitation ? { invitation: encodeInvitation(invitation), base } : null;
        // Rust validates and saves this whole envelope before changing the UI.
        if (!this.onApply(JSON.stringify({ state: local, connection }))) {
            throw new Error("The shared update could not be saved on this device. Your previous local list has been kept.");
        }
        this.local = local;
        this.pendingAck = invitation ? base : null;
    }

    attach(invitation, base, local, revision = null) {
        this.invitation = invitation;
        this.session = new SyncSession({ transport: new SheetTransport(invitation), base, local, revision,
            apply: (state, acknowledged) => this.applySnapshot(state, acknowledged),
            report: (phase, message) => this.report(phase, message), reschedule: () => this.schedule(1200),
        });
        this.report("connecting", "Connecting to your shared list…");
        this.schedule(0);
    }

    schedule(delay = 700) {
        if (this.closed || !this.session || this.busy) return;
        clearTimeout(this.timer);
        this.timer = setTimeout(() => this.syncNow(), delay);
    }

    async syncNow() {
        if (this.closed || !this.session || this.session.closed) return;
        if (globalThis.navigator?.onLine === false) {
            this.report(this.phase, this.message);
            return;
        }
        if (this.session.transport.closed) this.session.transport = new SheetTransport(this.invitation);
        await this.session.sync();
    }

    backupLocal() {
        const stored = localStorage.getItem("shopping-list-state");
        if (stored != null) {
            localStorage.setItem("shopping-list-before-sharing", stored);
            this.hasBackup = true;
        }
    }

    async connect(invitation, mode) {
        if (!this.local || !this.validLocal) throw new Error("Finish any incomplete item names before connecting a shared list.");
        if (this.session) throw new Error("Disconnect the current shared list before joining another.");
        if (!["app", "sheet", "empty"].includes(mode)) throw new Error("Choose which copy to use.");
        const source = this.local;
        this.backupLocal();
        this.report("connecting", "Checking the shared Sheet…");
        const transport = new SheetTransport(invitation);
        this.connectingTransport = transport;
        try {
            let snapshot = await transport.request("read");
            if (this.closed) return;
            if (!sameState(source, this.local)) throw new Error("Your local list changed while connecting. Try connecting again to use its latest contents.");
            if (mode === "app" || mode === "empty") {
                const state = mode === "empty" ? emptyState() : source;
                // Choosing app data is an explicit full replacement, so it can
                // also repair the owned tab after backing up its old contents.
                snapshot = await transport.request("initialize", {
                    state, expected_revision: snapshot.revision, backup: true,
                });
            }
            snapshot = validSnapshot(snapshot);
            if (this.closed) return;
            if (!sameState(source, this.local)) throw new Error("Your local list changed while connecting. It has been kept; reconnect to choose the latest copy.");
            this.applySnapshot(snapshot.state, snapshot.state, invitation);
            this.attach(invitation, snapshot.state, snapshot.state, snapshot.revision);
            this.pendingInvitation = "";
            this.report("connected", "Shared list connected. Your previous local list has been backed up on this device.");
        } finally {
            transport.close();
            this.connectingTransport = null;
        }
    }

    async prepareServiceUpdate() {
        if (!this.session) throw new Error("Connect to the shared list before updating its service.");
        this.setupIssue = "";
        this.serviceUpdate = { phase: "preparing", message: "Preparing Google sign-in...", project_url: "" };
        this.report(this.phase, this.message);
        this.setupAbort = new AbortController();
        this.requestGoogleToken = await prepareGoogleSignIn(this.appUrl, this.setupAbort.signal);
        if (this.closed) return;
        this.serviceUpdate.project_url = savedOwnerProject(this.invitation);
        this.reportUpdate("ready", "Sign in with the Google account that created this list.");
    }

    async updateService(projectInput) {
        if (!this.session) throw new Error("Connect to the shared list before updating its service.");
        const project = projectLink(scriptProjectId(projectInput));
        this.serviceUpdate.project_url = project;
        this.setupIssue = "";
        this.setupAbort = new AbortController();
        if (!this.requestGoogleToken) {
            this.reportUpdate("preparing", "Preparing Google sign-in...");
            this.requestGoogleToken = await prepareGoogleSignIn(this.appUrl, this.setupAbort.signal);
            if (!this.closed) this.reportUpdate("ready", "Tap Sign in with Google and update to continue.");
            return;
        }
        if (this.session.running) throw new Error("Wait for the current sync to finish, then try the update again.");
        // Open OAuth directly within the user's tap, before any await.
        const tokenRequest = this.requestGoogleToken();
        this.session.suspended = true;
        this.reportUpdate("updating", "Opening Google sign-in...");
        await updateSharingService({ invitation: this.invitation, project, appUrl: this.appUrl,
            tokenRequest, signal: this.setupAbort.signal }, message => this.reportUpdate("updating", message));
        if (this.closed) return;
        this.session.transport.close();
        this.reportUpdate("complete", "Shared list updated. Your Sheet and invitation links are unchanged.");
    }

    async command(name, serialized) {
        if (this.closed || this.busy) return;
        this.busy = true;
        try {
            const fields = serialized ? JSON.parse(serialized) : {};
            if (name === "create") {
                if (this.session) throw new Error("Disconnect the current shared list before creating another.");
                if (!this.validLocal) throw new Error("Finish any incomplete item names before creating a shared list.");
                this.setupIssue = "";
                this.report("setup", "Preparing Google setup…");
                this.setupAbort = new AbortController();
                this.setup = setupCheckpoint();
                const deployed = this.setup?.endpoint && !this.setup.existing && this.setup.mode === "app" && this.setup.service_version === SHARING_SERVICE_VERSION;
                if (!deployed && !this.requestGoogleToken) {
                    const requestToken = await prepareGoogleSignIn(this.appUrl, this.setupAbort.signal);
                    if (!this.closed) {
                        this.requestGoogleToken = requestToken;
                        this.report("sign_in", "Tap Sign in with Google to create your shared list.");
                    }
                    return;
                }
                // Keep this call before the first await: mobile browsers require
                // the popup to open directly within the user's button tap.
                const tokenRequest = deployed ? null : this.requestGoogleToken();
                this.setup = await provisionSharing({ appUrl: this.appUrl, signal: this.setupAbort.signal, tokenRequest },
                    message => this.report("setup", message), () => this.closed);
                const invitation = { v: 1, endpoint: this.setup.endpoint, secret: this.setup.secret, sheet_id: this.setup.sheet_id };
                rememberOwnerProject(invitation, this.setup.script_id);
                await this.connect(invitation, "app");
                if (!this.closed) {
                    clearSetupCheckpoint();
                    this.setup = null;
                    this.report("connected", "Sharing is ready. Send the invitation link below to the other person.");
                }
            } else if (name === "prepare_update") {
                await this.prepareServiceUpdate();
            } else if (name === "update_service") {
                await this.updateService(fields.project);
            } else if (name === "cancel_update") {
                this.serviceUpdate = { phase: "idle", message: "", project_url: "" };
                this.setupIssue = "";
                this.requestGoogleToken = null;
                this.report(this.phase, this.message);
            } else if (name === "join") {
                await this.connect(decodeInvitation(fields.invitation || this.pendingInvitation), "sheet");
            } else if (name === "sync") {
                if (!this.session) throw new Error("Connect to a shared list first.");
                await this.syncNow();
            } else if (name === "copy_invitation") {
                if (!this.invitation || !navigator.clipboard) throw new Error("Select and copy the invitation link from the text box.");
                await navigator.clipboard.writeText(invitationLink(this.invitation, this.appUrl));
                this.report("connected", "Invitation copied. Send it to the other person to let them join.");
            } else if (name === "resolve") {
                if (!this.session) throw new Error("Connect to a shared list first.");
                if (fields.mode === "app" && !this.validLocal) throw new Error("Finish any incomplete item names before replacing the Sheet copy.");
                this.backupLocal();
                await this.session.resolve(fields.mode);
            } else if (name === "disconnect") {
                if (!this.local || !this.validLocal) throw new Error("Finish any incomplete item names before disconnecting.");
                this.applySnapshot(this.local, null, null);
                this.session?.close();
                this.session = null;
                this.invitation = null;
                this.report("local", "Disconnected. The current list remains on this device; the shared Sheet and other people are unchanged.");
            } else if (name === "cancel_setup") {
                clearSetupCheckpoint();
                this.setup = null;
                this.setupIssue = "";
                this.requestGoogleToken = null;
                this.pendingInvitation = "";
                this.report("local", "Unfinished setup was cleared. Any Google files already created have been kept in your account.");
            } else if (name === "restore_backup") {
                if (this.session) throw new Error("Disconnect sharing before restoring the local backup.");
                const backup = localStorage.getItem("shopping-list-before-sharing");
                if (!backup) throw new Error("No pre-sharing backup is saved on this device.");
                const restored = canonicalState(JSON.parse(backup));
                const current = localStorage.getItem("shopping-list-state");
                if (current) localStorage.setItem("shopping-list-before-restore", current);
                this.applySnapshot(restored, null, null);
                this.report("local", "The local backup was restored. Sharing remains disconnected.");
            } else throw new Error("Unsupported sharing action.");
        } catch (error) {
            if (!this.closed) {
                if (["prepare_update", "update_service"].includes(name)) {
                    this.setupIssue = error.code || "";
                    this.reportUpdate("error", error.message || "The sharing service update failed. Try again.");
                    return;
                }
                try { this.setup = setupCheckpoint(); } catch { /* Preserve the original error and unreadable checkpoint. */ }
                this.setupIssue = name === "create" ? (error.code || "retry") : "";
                const needsApproval = name === "create" && this.setup?.endpoint && ["authorization", "service_unavailable"].includes(error.code);
                this.report(this.session?.conflicted ? "conflict" : needsApproval ? "approval" : "error", error.message || "Sharing could not complete. Your local list has been kept.");
            }
        } finally {
            this.busy = false;
            this.setupAbort = null;
            if (name === "update_service" && this.session) {
                this.session.suspended = !this.validLocal;
                if (this.serviceUpdate.phase === "complete") this.schedule(0);
            }
        }
    }

    dispose() {
        this.closed = true;
        clearTimeout(this.timer);
        clearInterval(this.poll);
        this.session?.close();
        this.connectingTransport?.close();
        this.setupAbort?.abort();
        window.removeEventListener("online", this.wake);
        window.removeEventListener("offline", this.offline);
        window.removeEventListener("focus", this.wake);
        document.removeEventListener("visibilitychange", this.wake);
    }
}

export function createSharingClient(onStatus, onApply) { return new SharingClient(onStatus, onApply); }
