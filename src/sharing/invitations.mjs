export function randomCode() {
    const bytes = crypto.getRandomValues(new Uint8Array(32));
    return btoa(String.fromCharCode(...bytes)).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
}
export async function sha256(value) {
    const bytes = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(value));
    return Array.from(new Uint8Array(bytes), byte => byte.toString(16).padStart(2, "0")).join("");
}
export function endpointUrl(value) {
    if (typeof value !== "string" || !/^https:\/\/script\.google\.com\/macros\/s\/[A-Za-z0-9_-]+\/exec$/.test(value)) {
        throw new Error("The invitation must point to a deployed Google Apps Script service.");
    }
    return value;
}
export function sheetId(value) {
    if (typeof value !== "string" || !/^[A-Za-z0-9_-]{10,150}$/.test(value)) throw new Error("The Google Sheet ID is invalid.");
    return value;
}
export function parseSheetLink(value) {
    const match = /^https:\/\/docs\.google\.com\/spreadsheets\/d\/([A-Za-z0-9_-]{10,150})(?:[/?#]|$)/.exec(value.trim());
    if (!match) throw new Error("Paste a normal Google Sheet link, or leave it empty to create a new Sheet.");
    return sheetId(match[1]);
}
export function validateInvitation(value) {
    if (!value || value.v !== 1 || typeof value.secret !== "string" || !/^[A-Za-z0-9_-]{43}$/.test(value.secret)) {
        throw new Error("This invitation code is invalid or uses an unsupported version.");
    }
    return { v: 1, endpoint: endpointUrl(value.endpoint), secret: value.secret, sheet_id: sheetId(value.sheet_id) };
}
export function encodeInvitation(value) {
    const json = JSON.stringify(validateInvitation(value));
    return "SL1." + btoa(json).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
}
export function decodeInvitation(input) {
    if (typeof input !== "string" || input.length > 4096) throw new Error("The invitation is missing or too long.");
    let code = input.trim();
    if (code.startsWith("https://") || code.startsWith("http://localhost")) {
        code = new URLSearchParams(new URL(code).hash.slice(1)).get("share") || "";
    }
    if (!/^SL1\.[A-Za-z0-9_-]+$/.test(code)) throw new Error("Paste a shared-list invitation, rather than a Google Sheet link.");
    try {
        const encoded = code.slice(4).replace(/-/g, "+").replace(/_/g, "/");
        return validateInvitation(JSON.parse(atob(encoded.padEnd(Math.ceil(encoded.length / 4) * 4, "="))));
    } catch { throw new Error("This invitation code is invalid or uses an unsupported version."); }
}
export function invitationLink(value, appUrl) {
    const url = new URL(appUrl);
    url.search = "";
    url.hash = "share=" + encodeInvitation(value);
    return url.href;
}
