import test from "node:test";
import assert from "node:assert/strict";
import { sha256 } from "../src/sharing/invitations.mjs";
import { updateSharingService, savedOwnerProject, scriptProjectId } from "../src/sharing/updater.mjs";

const invitation = { v: 1, sheet_id: "owned_sheet_123456", endpoint: "https://script.google.com/macros/s/owned_deployment_123/exec", secret: "s".repeat(43) };
const project = "https://script.google.com/home/projects/owned_script_123456/edit";
const appUrl = "https://example.test/shopping_list/";
const clone = value => structuredClone(value);

async function boundary(context) {
    const previous = new Map(["fetch", "localStorage"].map(key => [key, Object.getOwnPropertyDescriptor(globalThis, key)]));
    const settings = { spreadsheet_id: invitation.sheet_id, secret_hash: await sha256(invitation.secret), allowed_origin: new URL(appUrl).origin, time_zone: "Australia/Sydney" };
    const files = [
        { name: "Code", type: "SERVER_JS", source: "const SHARED_LIST_CONFIG = " + JSON.stringify(settings) + ";\nfunction handleSharedRequest() {}" },
        { name: "appsscript", type: "JSON", source: JSON.stringify({ timeZone: "Australia/Sydney", webapp: { executeAs: "USER_DEPLOYING", access: "ANYONE_ANONYMOUS" } }) },
        { name: "Notes", type: "HTML", source: "<p>Keep this extra file</p>" },
    ];
    const deployment = { deploymentId: "owned_deployment_123", deploymentConfig: { scriptId: "owned_script_123456", versionNumber: 1, manifestFileName: "appsscript" }, entryPoints: [{ webApp: { url: invitation.endpoint } }] };
    const state = { files: clone(files), live: clone(files), deployment, version: 1, deny: false, failDeploy: false, concurrentHead: false, headReads: 0 };
    const values = new Map(), requests = [];
    Object.defineProperty(globalThis, "localStorage", { configurable: true, value: {
        getItem: key => values.get(key) ?? null, setItem: (key, value) => values.set(key, value),
    } });
    Object.defineProperty(globalThis, "fetch", { configurable: true, value: async (input, options = {}) => {
        const url = new URL(input);
        const body = options.body ? JSON.parse(options.body) : undefined;
        requests.push({ url: url.href, method: options.method || "GET", body });
        if (url.pathname.endsWith("sharing-service.gs")) return new Response("// latest build\nfunction handleSharedRequest(request) { return request; }");
        assert.equal(options.headers.Authorization, "Bearer test-token");
        if (state.deny) return Response.json({ error: { message: "The caller does not have permission" } }, { status: 403 });
        if (url.pathname.endsWith("/content")) {
            if (options.method === "PUT") { state.files = clone(body.files); return Response.json({}); }
            if (url.searchParams.has("versionNumber")) return Response.json({ files: state.live });
            state.headReads++;
            const head = clone(state.files);
            if (state.concurrentHead && state.headReads > 1) head[2].source += " changed elsewhere";
            return Response.json({ files: head });
        }
        if (url.pathname.endsWith("/versions") && options.method === "POST") return Response.json({ versionNumber: ++state.version });
        if (url.pathname.endsWith("/deployments/owned_deployment_123")) {
            if (options.method === "PUT") {
                if (state.failDeploy) return Response.json({ error: { message: "Temporarily unavailable" } }, { status: 503 });
                state.deployment.deploymentConfig = clone(body.deploymentConfig);
                state.live = clone(state.files);
            }
            return Response.json(state.deployment);
        }
        throw new Error("Unexpected API request " + url);
    } });
    context.after(() => { for (const [key, descriptor] of previous) { if (descriptor) Object.defineProperty(globalThis, key, descriptor); else delete globalThis[key]; } });
    return { state, requests, values, original: files,
        update: () => updateSharingService({ invitation, project, appUrl, tokenRequest: Promise.resolve("test-token") }, () => {}) };
}

test("updating preserves the existing URL, list settings, manifest and unrelated files", async context => {
    const h = await boundary(context);
    const result = await h.update();
    assert.equal(result.project_url, project);
    assert.equal(savedOwnerProject(invitation), project);
    assert.equal(result.previous_version, 2);
    assert.equal(h.state.deployment.entryPoints[0].webApp.url, invitation.endpoint);
    assert.equal(h.state.deployment.deploymentConfig.versionNumber, 3);
    assert.deepEqual(h.state.files.slice(1), h.original.slice(1));
    assert.ok(h.state.files[0].source.startsWith(h.original[0].source.split("\n")[0]));
    assert.ok(h.state.files[0].source.includes("latest build"));
    assert.ok(!h.state.files[0].source.includes(invitation.secret));
    assert.equal(h.requests.filter(request => request.method === "PUT" && request.url.includes("/deployments/")).length, 1);
    assert.equal(h.requests.some(request => request.url.includes("sheets.googleapis.com")), false);
    assert.equal(h.requests.some(request => request.method === "POST" && request.url.endsWith("/deployments")), false);
    assert.ok(!JSON.stringify([...h.values]).includes("test-token"));
});

test("a mismatched deployment is rejected before any mutation", async context => {
    const h = await boundary(context);
    h.state.deployment.entryPoints[0].webApp.url = "https://script.google.com/macros/s/different_deployment/exec";
    await assert.rejects(h.update(), /does not match/);
    assert.equal(h.requests.every(request => request.method === "GET"), true);
    assert.deepEqual(h.state.files, h.original);
});

test("a different list credential or Sheet is rejected before any mutation", async context => {
    const h = await boundary(context);
    h.state.live[0].source = h.state.live[0].source.replace(invitation.sheet_id, "another_sheet_12345");
    await assert.rejects(h.update(), /different list/);
    assert.equal(h.requests.every(request => request.method === "GET"), true);
    assert.deepEqual(h.state.files, h.original);
});

test("denied Google access leaves the current code and deployment intact", async context => {
    const h = await boundary(context);
    h.state.deny = true;
    await assert.rejects(h.update(), /caller does not have permission/);
    assert.deepEqual(h.state.files, h.original);
    assert.equal(h.state.deployment.deploymentConfig.versionNumber, 1);
});

test("a failed deployment can be retried without recreating the list or changing its invitation", async context => {
    const h = await boundary(context);
    h.state.failDeploy = true;
    await assert.rejects(h.update(), /Temporarily unavailable/);
    assert.equal(h.state.deployment.deploymentConfig.versionNumber, 1);
    assert.ok(h.state.files[0].source.includes("latest build"));
    h.state.failDeploy = false;
    await h.update();
    assert.ok(h.state.deployment.deploymentConfig.versionNumber > 1);
    assert.equal(h.state.deployment.entryPoints[0].webApp.url, invitation.endpoint);
    assert.equal(h.requests.some(request => request.method === "POST" && /\/(?:projects|spreadsheets|deployments)$/.test(request.url)), false);
});

test("concurrent draft edits are detected before overwriting code", async context => {
    const h = await boundary(context);
    h.state.concurrentHead = true;
    await assert.rejects(h.update(), /script was edited/);
    assert.equal(h.requests.some(request => request.method === "PUT"), false);
    assert.deepEqual(h.state.files, h.original);
});

test("project links accept account-prefixed editor URLs and reject unrelated URLs", () => {
    assert.equal(scriptProjectId("https://script.google.com/u/0/home/projects/owned_script_123456/edit"), "owned_script_123456");
    for (const value of ["https://evil.test/home/projects/owned_script_123456/edit", invitation.endpoint, "https://docs.google.com/spreadsheets/d/owned_sheet_123456/edit"]) {
        assert.throws(() => scriptProjectId(value));
    }
});
