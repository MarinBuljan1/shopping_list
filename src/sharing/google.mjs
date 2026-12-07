import { randomCode, sha256, sheetId, endpointUrl } from "./invitations.mjs";

const SCOPES = ["https://www.googleapis.com/auth/spreadsheets", "https://www.googleapis.com/auth/script.projects", "https://www.googleapis.com/auth/script.deployments"];
const CHECKPOINT_KEY = "shopping-list-google-setup-v1";
let identityLoaded;

// Bump when unfinished setups must reinstall the generated service before use.
export const SHARING_SERVICE_VERSION = 3;

function browserTimeZone() {
    try {
        const zone = Intl.DateTimeFormat().resolvedOptions().timeZone;
        if (typeof zone === "string" && zone.trim()) return zone.trim();
    } catch { /* Older browsers may not expose an Intl time zone. */ }
    return "Etc/UTC";
}

function setupError(code, message) { return Object.assign(new Error(message), { code }); }

export async function setupFetch(url, options = {}, signal) {
    const controller = new AbortController();
    const abort = () => controller.abort();
    if (signal?.aborted) throw new Error("Google setup was closed. Its completed steps were saved.");
    signal?.addEventListener("abort", abort, { once: true });
    const timeout = setTimeout(abort, 40000);
    try { return await fetch(url, { ...options, signal: controller.signal }); }
    catch (error) {
        if (error.name === "AbortError") throw new Error("Google setup was interrupted or timed out. Continue setup to resume its completed steps.");
        throw error;
    } finally {
        clearTimeout(timeout);
        signal?.removeEventListener("abort", abort);
    }
}

function loadIdentity() {
    if (globalThis.google?.accounts?.oauth2) return Promise.resolve();
    if (!identityLoaded) identityLoaded = new Promise((resolve, reject) => {
        const script = document.createElement("script");
        script.src = "https://accounts.google.com/gsi/client";
        script.async = true;
        const timeout = setTimeout(() => { script.remove(); identityLoaded = null; reject(new Error("Google sign-in timed out. Check your connection and try again.")); }, 20000);
        script.onload = () => { clearTimeout(timeout); resolve(); };
        script.onerror = () => { clearTimeout(timeout); identityLoaded = null; reject(new Error("Google sign-in could not load. Check your connection and try again.")); };
        document.head.append(script);
    });
    return identityLoaded;
}
// Load configuration and GIS separately from the tap that opens the popup.
export async function prepareGoogleSignIn(appUrl, signal) {
    const configResponse = await setupFetch(new URL("assets/google-client.json", appUrl), { cache: "no-store", credentials: "omit" }, signal);
    if (!configResponse.ok) throw new Error("Google sharing configuration could not load.");
    const config = await configResponse.json();
    if (typeof config.client_id !== "string" || !/^[A-Za-z0-9_-]+\.apps\.googleusercontent\.com$/.test(config.client_id)) {
        throw setupError("configuration", "Google sign-in is not configured for this app yet. The app owner needs to add a public OAuth web client ID to assets/google-client.json; see the Google sharing setup instructions.");
    }
    await loadIdentity();
    return () => new Promise((resolve, reject) => {
        const client = google.accounts.oauth2.initTokenClient({ client_id: config.client_id, scope: SCOPES.join(" "),
            callback: response => {
                if (!response.access_token || response.error) return reject(setupError("sign_in", "Sign in with Google and approve access to create or update your shared list."));
                if (!google.accounts.oauth2.hasGrantedAllScopes(response, ...SCOPES)) return reject(setupError("sign_in", "Approve the requested Google permissions to create or update your shared list."));
                resolve(response.access_token);
            },
            error_callback: error => reject(setupError("sign_in", error?.type === "popup_failed_to_open"
                ? "Your browser blocked Google sign-in. Allow popups for this site, then tap Sign in with Google again."
                : "Continue with Google sign-in to create or update your shared list. If the sign-in window did not open, allow popups and try again.")),
        });
        client.requestAccessToken({ prompt: "select_account" });
    });
}
export async function googleRequest(token, url, method, body, signal) {
    const response = await setupFetch(url, { method, credentials: "omit", headers: {
        Authorization: "Bearer " + token, "Content-Type": "application/json",
    }, body: JSON.stringify(body) }, signal);
    if (!response.ok) {
        const error = await response.json().catch(() => ({}));
        const message = typeof error.error?.message === "string" ? error.error.message.slice(0, 2000) : "";
        if (response.status === 401) throw new Error("Google authorization expired. Continue setup and sign in again; completed steps are saved.");
        if (response.status === 403) {
            if (/script\.google\.com\/home\/usersettings|user has not enabled.*(?:apps )?script api|apps script api.*disabled.*user/i.test(message)) {
                throw setupError("api_access", "Google requires Apps Script API access for your account. Enable it in your Apps Script settings, then try again.");
            }
            const service = new URL(url).hostname === "sheets.googleapis.com" ? "Google Sheets" : "Apps Script";
            const reason = message ? " Google's reason: " + message : " Google did not provide a detailed reason.";
            throw setupError("permission", `Google denied ${service} setup access.${reason} Check that the app's Google Cloud project has this API enabled and the requested permissions approved. Work or school policies may restrict deployment.`);
        }
        const service = new URL(url).hostname === "sheets.googleapis.com" ? "Google Sheets" : "Apps Script";
        throw new Error(`${service} setup failed (${response.status}).${message ? " Google's reason: " + message : ""} Completed steps are saved; continue setup to retry.`);
    }
    return response.json();
}
export function setupCheckpoint() {
    const stored = localStorage.getItem(CHECKPOINT_KEY);
    if (!stored) return null;
    const checkpoint = JSON.parse(stored);
    if (checkpoint.v !== 1 || !["app", "sheet", "empty"].includes(checkpoint.mode)
        || !/^[A-Za-z0-9_-]{43}$/.test(checkpoint.secret)) throw new Error("Saved Google setup details cannot be read. Your list has not been changed.");
    if (checkpoint.sheet_id) sheetId(checkpoint.sheet_id);
    if (checkpoint.script_id && !/^[A-Za-z0-9_-]+$/.test(checkpoint.script_id)) throw new Error("Saved script details are invalid.");
    if (checkpoint.endpoint) endpointUrl(checkpoint.endpoint);
    return checkpoint;
}
function saveCheckpoint(checkpoint) { localStorage.setItem(CHECKPOINT_KEY, JSON.stringify(checkpoint)); }
export function clearSetupCheckpoint() { localStorage.removeItem(CHECKPOINT_KEY); }
// OAuth tokens stay in this function's memory and are never persisted or shared.
// Every completed creation step is checkpointed before the next Google request.
export async function provisionSharing({ appUrl, signal, tokenRequest }, progress, isCancelled) {
    let checkpoint = setupCheckpoint();
    // Older import/empty setups must never be reused for the new Create action.
    if (checkpoint && (checkpoint.existing || checkpoint.mode !== "app")) checkpoint = null;
    if (!checkpoint) {
        checkpoint = { v: 1, mode: "app", existing: false, secret: randomCode(), sheet_id: null, origin: new URL(appUrl).origin };
        saveCheckpoint(checkpoint);
    }
    if (checkpoint.origin !== new URL(appUrl).origin) throw new Error("Continue setup from the same app address where it began.");
    // A deployed version is immutable. Upgrade only unfinished setup, retaining
    // the Sheet, script project, and invitation credential already created.
    if (checkpoint.service_version !== SHARING_SERVICE_VERSION) {
        checkpoint.content_uploaded = false;
        delete checkpoint.version;
        delete checkpoint.endpoint;
        checkpoint.service_version = SHARING_SERVICE_VERSION;
        saveCheckpoint(checkpoint);
    }
    if (checkpoint.endpoint) return checkpoint;
    progress("Opening Google sign-in…");
    const token = await tokenRequest;
    if (typeof token !== "string" || !token) throw setupError("sign_in", "Tap Sign in with Google to create or update your shared list.");
    const request = async (url, method, body) => {
        if (isCancelled()) throw new Error("Setup was closed. Continue setup to resume its completed steps.");
        return googleRequest(token, url, method, body, signal);
    };
    if (!checkpoint.sheet_id) {
        progress("Creating your private Google Sheet…");
        const sheet = await request("https://sheets.googleapis.com/v4/spreadsheets", "POST", { properties: { title: "Shared shopping list" } });
        checkpoint.sheet_id = sheetId(sheet.spreadsheetId);
        saveCheckpoint(checkpoint);
    }
    if (!checkpoint.script_id) {
        progress("Creating the sharing service…");
        const script = await request("https://script.googleapis.com/v1/projects", "POST", { title: "Shopping list sharing" });
        if (typeof script.scriptId !== "string" || !/^[A-Za-z0-9_-]+$/.test(script.scriptId)) throw new Error("Google returned an invalid script ID.");
        checkpoint.script_id = script.scriptId;
        saveCheckpoint(checkpoint);
    }
    const projectUrl = "https://script.googleapis.com/v1/projects/" + checkpoint.script_id;
    if (!checkpoint.content_uploaded) {
        progress("Installing the shared-list service…");
        const sourceResponse = await setupFetch(new URL("assets/sharing-service.gs", appUrl), { credentials: "omit", cache: "no-store" }, signal);
        if (!sourceResponse.ok) throw new Error("The sharing service build is missing. Rebuild and deploy the app, then continue setup.");
        const source = await sourceResponse.text();
        const timeZone = browserTimeZone();
        const settings = { spreadsheet_id: checkpoint.sheet_id, secret_hash: await sha256(checkpoint.secret), allowed_origin: checkpoint.origin, time_zone: timeZone };
        const manifest = { timeZone, runtimeVersion: "V8",
            exceptionLogging: "NONE", oauthScopes: [SCOPES[0]],
            webapp: { access: "ANYONE_ANONYMOUS", executeAs: "USER_DEPLOYING" } };
        await request(projectUrl + "/content", "PUT", { files: [
            { name: "Code", type: "SERVER_JS", source: "const SHARED_LIST_CONFIG = " + JSON.stringify(settings) + ";\n" + source },
            { name: "appsscript", type: "JSON", source: JSON.stringify(manifest) },
        ] });
        checkpoint.content_uploaded = true;
        saveCheckpoint(checkpoint);
    }
    if (!checkpoint.version) {
        progress("Preparing the sharing deployment…");
        const version = await request(projectUrl + "/versions", "POST", { description: "Shopping list sharing v1" });
        if (!Number.isInteger(version.versionNumber)) throw new Error("Google returned an invalid script version.");
        checkpoint.version = version.versionNumber;
        saveCheckpoint(checkpoint);
    }
    progress("Deploying the sharing service…");
    const deployment = await request(projectUrl + "/deployments", "POST", {
        versionNumber: checkpoint.version, manifestFileName: "appsscript", description: "Shopping list sharing v1",
    });
    checkpoint.endpoint = endpointUrl(deployment.entryPoints?.find(entry => entry.webApp)?.webApp?.url);
    saveCheckpoint(checkpoint);
    return checkpoint;
}
