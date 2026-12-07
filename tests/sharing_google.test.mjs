import test from "node:test";
import assert from "node:assert/strict";
import { provisionSharing as provisionGoogleSharing, prepareGoogleSignIn, setupCheckpoint, SHARING_SERVICE_VERSION } from "../src/sharing/google.mjs";

// API-boundary tests explicitly prepare sign-in before starting provisioning.
async function provisionSharing(choices, progress, isCancelled) {
    const saved = setupCheckpoint();
    const tokenRequest = saved?.endpoint && saved.service_version === SHARING_SERVICE_VERSION ? null : (await prepareGoogleSignIn(choices.appUrl))();
    return provisionGoogleSharing({ ...choices, tokenRequest }, progress, isCancelled);
}

async function createList(browser) {
    await browser.client.command("create", "{}");
    if (browser.statuses.at(-1).phase === "sign_in") await browser.client.command("create", "{}");
}

function googleBoundary(context, overrides = {}) {
    const previous = new Map(["localStorage", "google", "fetch", "Intl"].map(key => [key, Object.getOwnPropertyDescriptor(globalThis, key)]));
    const values = new Map();
    const requests = [];
    const install = (key, value) => Object.defineProperty(globalThis, key, { configurable: true, writable: true, value });
    if (Object.hasOwn(overrides, "timeZone")) install("Intl", {
        DateTimeFormat: () => ({ resolvedOptions: () => ({ timeZone: overrides.timeZone }) }),
    });
    install("localStorage", { getItem: key => values.get(key) ?? null, setItem: (key, value) => values.set(key, value), removeItem: key => values.delete(key) });
    install("google", { accounts: { oauth2: { hasGrantedAllScopes: () => true,
        initTokenClient: options => ({ requestAccessToken: () => {
            overrides.onSignIn?.();
            if (overrides.popupBlocked) options.error_callback({ type: "popup_failed_to_open" });
            else if (overrides.signInClosed) options.error_callback({ type: "popup_closed" });
            else options.callback({ access_token: "test-token" });
        } }),
    } } });
    install("fetch", async (url, options = {}) => {
        url = String(url);
        requests.push({ url, ...options });
        if (overrides.fetch) { const response = overrides.fetch(url, options); if (response) return response; }
        if (url.endsWith("google-client.json")) return Response.json({ client_id: "123-test.apps.googleusercontent.com" });
        if (url.endsWith("sharing-service.gs")) return new Response("function authorizeSharing() {}\nfunction handleSharedRequest() {}");
        assert.equal(options.headers.Authorization, "Bearer test-token");
        if (url.endsWith("/spreadsheets")) return Response.json({ spreadsheetId: "created_sheet_123456" });
        if (url.endsWith("/projects")) return Response.json({ scriptId: "created_script_123456" });
        if (url.endsWith("/content")) return Response.json({});
        if (url.endsWith("/versions")) return Response.json({ versionNumber: 1 });
        if (url.endsWith("/deployments")) return Response.json({ entryPoints: [{ webApp: { url: "https://script.google.com/macros/s/created_deployment/exec" } }] });
        throw new Error("Unexpected request " + url);
    });
    context.after(() => { for (const [key, descriptor] of previous) { if (descriptor) Object.defineProperty(globalThis, key, descriptor); else delete globalThis[key]; } });
    return { values, requests };
}
const choices = { mode: "app", existingSheet: "", appUrl: "https://example.test/shopping_list/" };

test("setup creates a private Sheet, installs a hashed credential, and deploys owner-run anonymous access", async context => {
    const boundary = googleBoundary(context);
    const checkpoint = await provisionSharing(choices, () => {}, () => false);
    assert.equal(checkpoint.sheet_id, "created_sheet_123456");
    assert.equal(checkpoint.endpoint, "https://script.google.com/macros/s/created_deployment/exec");
    const upload = JSON.parse(boundary.requests.find(request => request.url.endsWith("/content")).body);
    const code = upload.files.find(file => file.name === "Code").source;
    const manifest = JSON.parse(upload.files.find(file => file.name === "appsscript").source);
    assert.ok(!code.includes(checkpoint.secret));
    assert.ok(code.includes("secret_hash"));
    assert.equal(manifest.webapp.access, "ANYONE_ANONYMOUS");
    assert.equal(manifest.webapp.executeAs, "USER_DEPLOYING");
    assert.ok(!JSON.stringify([...boundary.values]).includes("test-token"));
    const count = boundary.requests.length;
    await provisionSharing(choices, () => {}, () => false);
    assert.equal(boundary.requests.length, count);
});

test("a failed later step resumes without recreating the Sheet or script", async context => {
    let failDeployment = true;
    const boundary = googleBoundary(context, { fetch: url => {
        if (url.endsWith("/deployments") && failDeployment) return Response.json({ error: { status: "TEMPORARY" } }, { status: 503 });
    } });
    await assert.rejects(provisionSharing(choices, () => {}, () => false), /Completed steps are saved/);
    assert.equal(setupCheckpoint().version, 1);
    failDeployment = false;
    await provisionSharing(choices, () => {}, () => false);
    assert.equal(boundary.requests.filter(request => request.url.endsWith("/spreadsheets")).length, 1);
    assert.equal(boundary.requests.filter(request => request.url.endsWith("/projects")).length, 1);
    assert.equal(boundary.requests.filter(request => request.url.endsWith("/content")).length, 1);
});

test("creation always makes a new Sheet even if legacy import fields are supplied", async context => {
    const boundary = googleBoundary(context);
    const checkpoint = await provisionSharing({ ...choices, existingSheet: "https://docs.google.com/spreadsheets/d/existing_sheet_12345/edit" }, () => {}, () => false);
    assert.equal(checkpoint.sheet_id, "created_sheet_123456");
    assert.equal(boundary.requests.some(request => request.url.endsWith("/spreadsheets")), true);
    assert.equal(boundary.requests.some(request => request.url.includes("permissions")), false);
});

test("missing public configuration explains setup without creating Google resources", async context => {
    const boundary = googleBoundary(context, { fetch: url => url.endsWith("google-client.json") ? Response.json({ client_id: "" }) : null });
    await assert.rejects(provisionSharing(choices, () => {}, () => false), /not configured/);
    assert.equal(boundary.requests.some(request => request.url.includes("googleapis.com")), false);
});


test("restricted account access gives targeted settings guidance and resumes the created Sheet", async context => {
    let restricted = true;
    const boundary = googleBoundary(context, { fetch: url => {
        if (url.endsWith("/projects") && restricted) return Response.json({ error: { message: "User has not enabled the Apps Script API. Enable it at https://script.google.com/home/usersettings" } }, { status: 403 });
    } });
    await assert.rejects(provisionSharing(choices, () => {}, () => false), error => error.code === "api_access");
    restricted = false;
    await provisionSharing(choices, () => {}, () => false);
    assert.equal(boundary.requests.filter(request => request.url.endsWith("/spreadsheets")).length, 1);
});

test("project API restrictions are distinguished from the user's Apps Script setting", async context => {
    googleBoundary(context, { fetch: url => {
        if (url.endsWith("/projects")) return Response.json({ error: { message: "Apps Script API has not been used in project 123 before or it is disabled." } }, { status: 403 });
    } });
    await assert.rejects(provisionSharing(choices, () => {}, () => false), error => {
        assert.equal(error.code, "permission");
        assert.match(error.message, /Google denied Apps Script setup access/);
        assert.match(error.message, /Google's reason: Apps Script API has not been used in project 123/);
        assert.ok(!error.message.includes("test-token"));
        return true;
    });
});

test("a denied Sheet creation identifies Sheets and preserves Google's reason", async context => {
    const boundary = googleBoundary(context, { fetch: url => {
        if (url.endsWith("/spreadsheets")) return Response.json({ error: { message: "Google Sheets API is disabled." } }, { status: 403 });
    } });
    await assert.rejects(provisionSharing(choices, () => {}, () => false), error => {
        assert.equal(error.code, "permission");
        assert.match(error.message, /Google denied Google Sheets setup access/);
        assert.match(error.message, /Google's reason: Google Sheets API is disabled/);
        return true;
    });
    assert.equal(boundary.requests.some(request => request.url.endsWith("/projects")), false);
});


// Exercise the actual client orchestration and message transport at browser/API boundaries.
async function sharedClient(context, overrides = {}) {
    const { createSharingClient } = await import("../src/sharing/client.mjs");
    const { emptyState, canonicalState } = await import("../src/sharing/schema.mjs");
    const previous = new Map(["window", "document", "location", "history", "navigator"].map(key => [key, Object.getOwnPropertyDescriptor(globalThis, key)]));
    let client;
    context.after(() => client?.dispose());
    const boundary = googleBoundary(context, overrides);
    const listeners = new Set();
    const windowEvents = new Map();
    const network = { onLine: true };
    const statuses = [], applied = [], calls = [];
    const sheet = { state: overrides.remote || null, blocked: false };
    const channel = "shopping-list-sharing-v1";
    const origin = "https://abc-script.googleusercontent.com";
    const emit = event => { for (const listener of listeners) listener(event); };
    const install = (key, value) => Object.defineProperty(globalThis, key, { configurable: true, writable: true, value });
    install("window", {
        addEventListener: (type, listener) => {
            if (type === "message") listeners.add(listener);
            else {
                if (!windowEvents.has(type)) windowEvents.set(type, new Set());
                windowEvents.get(type).add(listener);
            }
        },
        removeEventListener: (type, listener) => {
            if (type === "message") listeners.delete(listener);
            else windowEvents.get(type)?.delete(listener);
        },
    });
    install("navigator", network);
    install("location", new URL(choices.appUrl));
    install("history", { replaceState() {} });
    install("document", {
        hidden: false, addEventListener() {}, removeEventListener() {},
        createElement: () => ({ remove() {} }),
        body: { append(frame) {
            const nonce = new URL(frame.src).searchParams.get("nonce");
            const peer = { postMessage(message) {
                calls.push(message.request);
                let result;
                if (sheet.blocked) result = { ok: false, code: "authorization", message: "Owner approval required." };
                else {
                    if (["initialize", "write"].includes(message.request.method)) sheet.state = canonicalState(message.request.state);
                    result = { ok: true, protocol: 1, revision: "a".repeat(64), state: sheet.state, setup_required: !sheet.state };
                }
                queueMicrotask(() => emit({ source: peer, origin, data: { channel, nonce, type: "response", id: message.id, result } }));
            } };
            queueMicrotask(() => emit({ source: peer, origin, data: { channel, nonce, type: "ready" } }));
        } },
    });
    context.after(() => { for (const [key, descriptor] of previous) { if (descriptor) Object.defineProperty(globalThis, key, descriptor); else delete globalThis[key]; } });
    client = createSharingClient(status => statuses.push(JSON.parse(status)), serialized => { applied.push(JSON.parse(serialized)); return true; });
    const local = canonicalState({ ...emptyState(), plan_entries: [{ Heading: { id: 1, name: "My local list", level: 0 } }] });
    boundary.values.set("shopping-list-state", JSON.stringify(local));
    client.updateLocal(JSON.stringify(local));
    return { client, statuses, applied, calls, local, sheet, network,
        emitWindow: type => { for (const listener of windowEvents.get(type) || []) listener(); }, ...boundary };
}

test("Create prepares sign-in, then initializes a new Sheet and returns an invitation after sign-in", async context => {
    const browser = await sharedClient(context);
    await createList(browser);
    assert.equal(browser.statuses.at(-1).phase, "connected");
    assert.match(browser.statuses.at(-1).invitation, /#share=/);
    assert.deepEqual(browser.sheet.state, browser.local);
    assert.equal(browser.calls.filter(call => call.method === "initialize").length, 1);
    assert.equal(setupCheckpoint(), null);
});

test("Join always imports the remote list, keeps a local backup, and never initializes the Sheet", async context => {
    const { emptyState } = await import("../src/sharing/schema.mjs");
    const { encodeInvitation } = await import("../src/sharing/invitations.mjs");
    const browser = await sharedClient(context, { remote: emptyState() });
    const invitation = encodeInvitation({ v: 1, endpoint: "https://script.google.com/macros/s/test_deployment/exec", sheet_id: "test_sheet_12345", secret: "s".repeat(43) });
    await browser.client.command("join", JSON.stringify({ invitation, mode: "app" }));
    assert.equal(browser.statuses.at(-1).phase, "connected");
    assert.deepEqual(browser.applied.at(-1).state, emptyState());
    assert.equal(browser.calls.every(call => call.method === "read"), true);
    assert.deepEqual(JSON.parse(browser.values.get("shopping-list-before-sharing")), browser.local);
    assert.equal(browser.requests.length, 0);
});

test("owner approval is requested only after a failed connection and retry reuses the deployed service", async context => {
    const browser = await sharedClient(context);
    browser.sheet.blocked = true;
    await createList(browser);
    assert.equal(browser.statuses.at(-1).phase, "approval");
    assert.equal(browser.statuses.at(-1).setup_issue, "authorization");
    assert.equal(browser.applied.length, 0);
    const count = browser.requests.length;
    browser.sheet.blocked = false;
    await createList(browser);
    assert.equal(browser.statuses.at(-1).phase, "connected");
    assert.equal(browser.statuses.at(-1).setup_issue, "");
    assert.equal(browser.requests.length, count);
    assert.deepEqual(browser.sheet.state, browser.local);
});

test("account API restriction exposes settings guidance and Try again completes sharing without a duplicate Sheet", async context => {
    let restricted = true;
    const browser = await sharedClient(context, { fetch: url => {
        if (restricted && url.endsWith("/projects")) return Response.json({ error: { message: "User has not enabled the Apps Script API" } }, { status: 403 });
    } });
    await createList(browser);
    assert.equal(browser.statuses.at(-1).setup_issue, "api_access");
    assert.equal(browser.applied.length, 0);
    restricted = false;
    await createList(browser);
    assert.equal(browser.statuses.at(-1).phase, "connected");
    assert.equal(browser.requests.filter(request => request.url.endsWith("/spreadsheets")).length, 1);
});


test("Back clears unfinished setup and its status so a fresh creation can start", async context => {
    const browser = await sharedClient(context, { fetch: url => {
        if (url.endsWith("/deployments")) return Response.json({ error: { status: "TEMPORARY" } }, { status: 503 });
    } });
    await createList(browser);
    const firstSecret = setupCheckpoint().secret;
    assert.equal(browser.statuses.at(-1).phase, "error");
    await browser.client.command("cancel_setup", "{}");
    assert.equal(setupCheckpoint(), null);
    assert.equal(browser.statuses.at(-1).phase, "local");
    assert.equal(browser.statuses.at(-1).setup_issue, "");
    assert.equal(browser.statuses.at(-1).pending_invitation, "");
    assert.equal(browser.statuses.at(-1).can_resume, false);
    assert.deepEqual(browser.client.local, browser.local);
    await createList(browser);
    assert.notEqual(setupCheckpoint().secret, firstSecret);
    assert.equal(browser.requests.filter(request => request.url.endsWith("/spreadsheets")).length, 2);
});

test("closing sign-in returns neutral sign-in guidance and leaves the list untouched", async context => {
    const browser = await sharedClient(context, { signInClosed: true });
    await createList(browser);
    assert.equal(browser.statuses.at(-1).setup_issue, "sign_in");
    assert.match(browser.statuses.at(-1).message, /Continue with Google sign-in/);
    assert.deepEqual(browser.client.local, browser.local);
    assert.equal(browser.applied.length, 0);
    assert.equal(browser.requests.some(request => request.url.includes("googleapis.com")), false);
});


test("the sign-in tap opens Google synchronously without another configuration fetch", async context => {
    let inTap = false;
    let popupCalls = 0;
    const browser = await sharedClient(context, { onSignIn: () => {
        assert.equal(inTap, true, "The popup must be requested before the tap handler returns");
        popupCalls++;
    } });
    await browser.client.command("create", "{}");
    assert.equal(browser.statuses.at(-1).phase, "sign_in");
    assert.equal(popupCalls, 0);
    assert.equal(browser.requests.some(request => request.url.includes("googleapis.com")), false);
    const configFetches = browser.requests.filter(request => request.url.endsWith("google-client.json")).length;
    inTap = true;
    const signingIn = browser.client.command("create", "{}");
    inTap = false;
    assert.equal(popupCalls, 1);
    await signingIn;
    assert.equal(browser.statuses.at(-1).phase, "connected");
    assert.equal(browser.requests.filter(request => request.url.endsWith("google-client.json")).length, configFetches);
});

test("blocked mobile popups return actionable sign-in guidance without creating Google files", async context => {
    const browser = await sharedClient(context, { popupBlocked: true });
    await createList(browser);
    assert.equal(browser.statuses.at(-1).setup_issue, "sign_in");
    assert.match(browser.statuses.at(-1).message, /browser blocked Google sign-in/);
    assert.equal(browser.applied.length, 0);
    assert.equal(browser.requests.some(request => request.url.includes("googleapis.com")), false);
});


test("non-string browser time zones never enter the Google manifest or service configuration", async context => {
    const boundary = googleBoundary(context, { timeZone: { invalid: true } });
    await provisionSharing(choices, () => {}, () => false);
    const upload = JSON.parse(boundary.requests.find(request => request.url.endsWith("/content")).body);
    const manifest = JSON.parse(upload.files.find(file => file.name === "appsscript").source);
    assert.equal(manifest.timeZone, "Etc/UTC");
    assert.match(upload.files.find(file => file.name === "Code").source, /"time_zone":"Etc\/UTC"/);
});

test("retry upgrades an older unfinished service without duplicating the Sheet or script", async context => {
    const boundary = googleBoundary(context);
    const first = await provisionSharing(choices, () => {}, () => false);
    const old = { ...first };
    delete old.service_version;
    boundary.values.set("shopping-list-google-setup-v1", JSON.stringify(old));
    const updated = await provisionSharing(choices, () => {}, () => false);
    assert.equal(updated.service_version, SHARING_SERVICE_VERSION);
    assert.equal(updated.sheet_id, first.sheet_id);
    assert.equal(updated.script_id, first.script_id);
    assert.equal(updated.secret, first.secret);
    assert.equal(boundary.requests.filter(request => request.url.endsWith("/spreadsheets")).length, 1);
    assert.equal(boundary.requests.filter(request => request.url.endsWith("/projects")).length, 1);
    assert.equal(boundary.requests.filter(request => request.url.endsWith("/content")).length, 2);
    assert.equal(boundary.requests.filter(request => request.url.endsWith("/deployments")).length, 2);
});


function editConnectedList(browser) {
    const applied = browser.applied.at(-1);
    const stored = { ...structuredClone(applied.state), shared_list: applied.connection };
    browser.client.updateLocal(JSON.stringify(stored));
    stored.plan_entries[0].Heading.name = "Changed on this device";
    browser.client.updateLocal(JSON.stringify(stored));
}

test("visible sync status tracks pending edits, syncing, and a successful upload", async context => {
    const browser = await sharedClient(context);
    await createList(browser);
    assert.equal(browser.statuses.at(-1).has_pending_changes, false);
    editConnectedList(browser);
    assert.equal(browser.statuses.at(-1).has_pending_changes, true);
    assert.match(browser.statuses.at(-1).message, /waiting to sync/);
    const syncing = browser.client.command("sync", "{}");
    assert.equal(browser.statuses.at(-1).phase, "syncing");
    await syncing;
    assert.equal(browser.statuses.at(-1).phase, "connected");
    assert.equal(browser.statuses.at(-1).has_pending_changes, false);
    assert.equal(browser.sheet.state.plan_entries[0].Heading.name, "Changed on this device");
});

test("offline status retains pending changes without requests and reconnecting resumes sync", async context => {
    const browser = await sharedClient(context);
    await createList(browser);
    editConnectedList(browser);
    browser.network.onLine = false;
    browser.emitWindow("offline");
    assert.equal(browser.statuses.at(-1).is_online, false);
    assert.equal(browser.statuses.at(-1).has_pending_changes, true);
    const count = browser.calls.length;
    await browser.client.command("sync", "{}");
    assert.equal(browser.calls.length, count);
    assert.equal(browser.statuses.at(-1).has_pending_changes, true);
    browser.network.onLine = true;
    browser.emitWindow("online");
    assert.equal(browser.statuses.at(-1).is_online, true);
    await new Promise(resolve => setTimeout(resolve, 150));
    assert.ok(browser.calls.length > count);
    assert.equal(browser.statuses.at(-1).phase, "connected");
    assert.equal(browser.statuses.at(-1).has_pending_changes, false);
});


test("an older connected list updates in place after an owner tap and remembers its project", async context => {
    const { sha256 } = await import("../src/sharing/invitations.mjs");
    let browser, version = 0, deployedVersion = 1, checkingTap = false, inTap = false, updateUploads = 0;
    browser = await sharedClient(context, {
        onSignIn: () => { if (checkingTap) assert.equal(inTap, true); },
        fetch: (url, options) => {
            if (url.endsWith("/versions")) return Response.json({ versionNumber: ++version });
            if (url.includes("/deployments/created_deployment")) {
                if (options.method === "PUT") deployedVersion = JSON.parse(options.body).deploymentConfig.versionNumber;
                return Response.json({ deploymentId: "created_deployment", deploymentConfig: {
                    scriptId: "created_script_123456", versionNumber: deployedVersion, manifestFileName: "appsscript",
                }, entryPoints: [{ webApp: { url: "https://script.google.com/macros/s/created_deployment/exec" } }] });
            }
            if (url.includes("/content") && options.method === "GET") {
                return sha256(browser.client.invitation.secret).then(hash => Response.json({ files: [
                    { name: "Code", type: "SERVER_JS", source: "const SHARED_LIST_CONFIG = " + JSON.stringify({
                        spreadsheet_id: browser.client.invitation.sheet_id, secret_hash: hash, allowed_origin: new URL(choices.appUrl).origin,
                    }) + ";\nfunction handleSharedRequest() {}" },
                    { name: "appsscript", type: "JSON", source: "{}" },
                ] }));
            }
            if (url.endsWith("/content") && options.method === "PUT" && checkingTap) {
                updateUploads++;
                return Response.json({});
            }
        },
    });
    await createList(browser);
    for (const key of browser.values.keys()) if (key.startsWith("shopping-list-owner-project-v1:")) browser.values.delete(key);
    const originalInvitation = structuredClone(browser.client.invitation);
    const originalList = structuredClone(browser.sheet.state);
    const appliedCount = browser.applied.length;
    const createdSheets = browser.requests.filter(request => request.url.endsWith("/spreadsheets")).length;
    await browser.client.command("prepare_update", "{}");
    assert.equal(browser.statuses.at(-1).service_update.phase, "ready");
    assert.equal(browser.statuses.at(-1).service_update.project_url, "");
    checkingTap = true;
    inTap = true;
    const updating = browser.client.command("update_service", JSON.stringify({ project: "https://script.google.com/home/projects/created_script_123456/edit" }));
    inTap = false;
    await updating;
    assert.equal(browser.statuses.at(-1).service_update.phase, "complete");
    assert.equal(updateUploads, 1);
    assert.equal(deployedVersion, 3);
    assert.equal(browser.client.session.suspended, false);
    assert.deepEqual(browser.client.invitation, originalInvitation);
    assert.deepEqual(browser.sheet.state, originalList);
    assert.equal(browser.applied.length, appliedCount);
    assert.equal(browser.requests.filter(request => request.url.endsWith("/spreadsheets")).length, createdSheets);
    await browser.client.command("cancel_update", "{}");
    await browser.client.command("prepare_update", "{}");
    assert.equal(browser.statuses.at(-1).service_update.project_url, "https://script.google.com/home/projects/created_script_123456/edit");
});
