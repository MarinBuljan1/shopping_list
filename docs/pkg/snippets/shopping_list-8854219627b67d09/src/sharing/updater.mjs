import { endpointUrl, sheetId, sha256, validateInvitation } from "./invitations.mjs";
import { googleRequest, setupFetch, SHARING_SERVICE_VERSION } from "./google.mjs";

export function scriptProjectId(input) {
    if (typeof input !== "string" || input.length > 1000) throw new Error("Paste the Google Apps Script project link.");
    let value = input.trim();
    if (value.startsWith("https://")) {
        const url = new URL(value);
        const match = /^(?:\/u\/\d+)?\/home\/projects\/([A-Za-z0-9_-]+)(?:\/edit)?\/?$/.exec(url.pathname);
        if (url.origin !== "https://script.google.com" || url.username || url.password || !match) throw new Error("Paste the script editor's project link, not its deployment or Sheet link.");
        value = match[1];
    }
    if (!/^[A-Za-z0-9_-]{10,200}$/.test(value)) throw new Error("The Apps Script project ID is invalid.");
    return value;
}
const ownerKey = invitation => "shopping-list-owner-project-v1:" + endpointUrl(invitation.endpoint);
export const projectLink = id => "https://script.google.com/home/projects/" + scriptProjectId(id) + "/edit";

export function savedOwnerProject(invitation) {
    const stored = localStorage.getItem(ownerKey(invitation));
    if (!stored) return "";
    try {
        const saved = JSON.parse(stored);
        if (saved.v !== 1 || saved.sheet_id !== invitation.sheet_id) throw new Error();
        return projectLink(saved.script_id);
    } catch { throw new Error("The remembered script project could not be read. Paste its project link again to replace it."); }
}
export function rememberOwnerProject(invitation, scriptId) {
    localStorage.setItem(ownerKey(invitation), JSON.stringify({ v: 1, sheet_id: sheetId(invitation.sheet_id), script_id: scriptProjectId(scriptId) }));
}

function projectFiles(content) {
    if (!Array.isArray(content.files) || !content.files.length) throw new Error("Google returned an empty script project.");
    return content.files.map(({ name, type, source }) => {
        if (typeof name !== "string" || typeof type !== "string" || typeof source !== "string") throw new Error("Google returned an unreadable script file.");
        return { name, type, source };
    });
}
function serviceSettings(files) {
    const code = files.find(file => file.name === "Code" && file.type === "SERVER_JS");
    const match = /^\s*const SHARED_LIST_CONFIG = (\{[^\r\n]*\});(?:\r?\n|$)/.exec(code?.source || "");
    if (!match) throw new Error("This project does not contain an app-created shopping-list service. No code was changed.");
    try { return JSON.parse(match[1]); }
    catch { throw new Error("The script's list settings could not be read. No code was changed."); }
}
function validateDeployment(deployment, target) {
    if (deployment.deploymentId !== target.deploymentId
        || !deployment.entryPoints?.some(entry => entry.webApp?.url === target.invitation.endpoint)
        || !Number.isInteger(deployment.deploymentConfig?.versionNumber)
        || deployment.deploymentConfig.scriptId !== target.scriptId) {
        throw new Error("This script project does not match the shared list's deployment. No other deployment will be updated.");
    }
}

// Only project code and its existing deployment are updated. The spreadsheet,
// invitation credential, manifest, and unrelated project files are preserved.
export async function updateSharingService({ invitation, project, appUrl, tokenRequest, signal }, progress) {
    invitation = validateInvitation(invitation);
    const scriptId = scriptProjectId(project);
    const deploymentId = new URL(invitation.endpoint).pathname.split("/")[3];
    const target = { invitation, scriptId, deploymentId };
    const token = await tokenRequest;
    if (typeof token !== "string" || !token) throw new Error("Sign in with the Google account that created this list.");
    const root = "https://script.googleapis.com/v1/projects/" + scriptId;
    const request = (suffix, method = "GET", body) => googleRequest(token, root + suffix, method, body, signal);
    progress("Checking the script project and existing deployment...");
    const deployment = await request("/deployments/" + deploymentId);
    validateDeployment(deployment, target);
    const live = projectFiles(await request("/content?versionNumber=" + deployment.deploymentConfig.versionNumber));
    const head = projectFiles(await request("/content"));
    const settings = serviceSettings(live);
    const draftSettings = serviceSettings(head);
    const expectedHash = await sha256(invitation.secret);
    for (const config of [settings, draftSettings]) {
        if (config.spreadsheet_id !== invitation.sheet_id || config.secret_hash !== expectedHash
            || config.allowed_origin !== new URL(appUrl).origin) {
            throw new Error("This project belongs to a different list or app address. No code was changed.");
        }
    }
    const sourceResponse = await setupFetch(new URL("assets/sharing-service.gs", appUrl), { credentials: "omit", cache: "no-store" }, signal);
    if (!sourceResponse.ok) throw new Error("The latest sharing service could not load. Try again after the app is published.");
    const source = await sourceResponse.text();
    if (!source.includes("function handleSharedRequest(")) throw new Error("The sharing service build is invalid. No code was changed.");
    rememberOwnerProject(invitation, scriptId);
    progress("Saving the previous script version...");
    const backup = await request("/versions", "POST", { description: "Before shopping list service update" });
    if (!Number.isInteger(backup.versionNumber)) throw new Error("Google did not confirm a backup version. No code was changed.");
    if (JSON.stringify(projectFiles(await request("/content"))) !== JSON.stringify(head)) {
        throw new Error("The script was edited during this update. Try again after those edits are finished.");
    }
    const files = head.map(file => file.name === "Code" && file.type === "SERVER_JS"
        ? { ...file, source: "const SHARED_LIST_CONFIG = " + JSON.stringify(settings) + ";\n" + source } : file);
    progress("Installing the latest sharing service...");
    await request("/content", "PUT", { files });
    const version = await request("/versions", "POST", { description: "Shopping list service v" + SHARING_SERVICE_VERSION });
    if (!Number.isInteger(version.versionNumber)) throw new Error("Google did not confirm the new version. The existing deployment is unchanged; try again.");
    const current = await request("/deployments/" + deploymentId);
    validateDeployment(current, target);
    if (current.deploymentConfig.versionNumber !== deployment.deploymentConfig.versionNumber) {
        throw new Error("The deployment was updated elsewhere. Its current version has been kept; try again.");
    }
    progress("Updating the existing deployment...");
    const updated = await request("/deployments/" + deploymentId, "PUT", { deploymentConfig: {
        scriptId, versionNumber: version.versionNumber,
        manifestFileName: deployment.deploymentConfig.manifestFileName || "appsscript",
        description: "Shopping list service v" + SHARING_SERVICE_VERSION,
    } });
    validateDeployment(updated, target);
    if (updated.deploymentConfig.versionNumber !== version.versionNumber) throw new Error("Google did not confirm the new deployment version. Try again to check and update it.");
    return { project_url: projectLink(scriptId), previous_version: backup.versionNumber };
}
