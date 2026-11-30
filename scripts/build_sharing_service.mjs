import { readFile, mkdir, writeFile } from "node:fs/promises";
import { fileURLToPath } from "node:url";

const root = new URL("../", import.meta.url);
const schema = await readFile(new URL("src/sharing/schema.mjs", root), "utf8");
const service = await readFile(new URL("apps_script/Code.gs", root), "utf8");
const bridge = await readFile(new URL("apps_script/Bridge.html", root), "utf8");
// The same codec runs in Node tests, browsers, and Apps Script's V8 runtime.
const source = schema.replace(/^export /gm, "") + "\nconst BRIDGE_HTML = " + JSON.stringify(bridge) + ";\n" + service;
await mkdir(new URL("assets/", root), { recursive: true });
await writeFile(new URL("assets/sharing-service.gs", root), source, "utf8");
process.stdout.write(`Built ${fileURLToPath(new URL("assets/sharing-service.gs", root))}\n`);
