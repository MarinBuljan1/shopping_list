import { readFile, readdir, copyFile, mkdir } from "node:fs/promises";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const root = fileURLToPath(new URL("../", import.meta.url));
const packageRoot = path.join(root, "pkg");
const entry = path.join(packageRoot, "shopping_list.js");
const javascript = await readFile(entry, "utf8");
const moduleImport = /from ['"]([^'"]+\/src\/sharing\/client\.mjs)['"]/.exec(javascript);
if (!moduleImport) throw new Error("The generated Wasm entry point does not import the sharing client.");
const destination = path.dirname(path.resolve(packageRoot, moduleImport[1]));
const snippets = path.join(packageRoot, "snippets") + path.sep;
if (!destination.startsWith(snippets)) throw new Error("Sharing module output is outside the generated package snippets directory.");
await mkdir(destination, { recursive: true });
const source = path.join(root, "src", "sharing");
for (const file of await readdir(source, { withFileTypes: true })) {
    if (file.isFile() && file.name.endsWith(".mjs")) await copyFile(path.join(source, file.name), path.join(destination, file.name));
}
// Importing does not start the UI. It verifies every transitive module import
// without needing a browser, catching incomplete wasm-bindgen snippet output.
await import(pathToFileURL(entry).href);
process.stdout.write("Packaged sharing modules; all generated JavaScript imports resolve.\n");
