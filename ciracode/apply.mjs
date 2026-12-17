// Turns a Code - OSS checkout into CiraCode. Two passes, because the Open VSX gallery
// must not be set while the build downloads its built-in extensions.
//   node ciracode/apply.mjs source <vscode checkout>     before the build
//   node ciracode/apply.mjs package <VSCode-win32-x64>   after the build
// Upstream's license files and notices are never touched.
import { copyFileSync, existsSync, readFileSync, readdirSync, statSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const json = (path) => JSON.parse(readFileSync(path, "utf8"));
const upstream = json(join(here, "upstream.json"));
export const version = `${upstream.tag}-cira.${upstream.revision}`;

/** Fails loudly when upstream moved or removed a file, rather than shipping unbranded. */
function replace(root, target, source) {
  const path = join(root, target);
  if (!existsSync(path)) throw new Error(`Upstream no longer has ${target}; update apply.mjs.`);
  copyFileSync(source, path);
}

// CiraCode ships its own assistant, so the built-in GitHub Copilot extension is left
// out of the build. Upstream's packaging already skips it everywhere else.
function dropCopilot(root) {
  const path = join(root, "build", "gulpfile.vscode.ts");
  const source = readFileSync(path, "utf8");
  const without = source.replace(/^[ \t]*compileCopilotExtensionBuildTask,\r?\n/m, "");
  if (without === source) throw new Error("Upstream changed how it builds the Copilot extension; update apply.mjs.");
  writeFileSync(path, without);
}

function patch(root, target, find, to) {
  const path = join(root, target);
  const source = readFileSync(path, "utf8");
  const patched = source.replace(find, to);
  if (patched === source) throw new Error(`Upstream changed ${target}; update apply.mjs.`);
  writeFileSync(path, patched);
}

// Upstream refuses any extension it cannot check with Microsoft's verifier, which is not
// open source and does not accept Open VSX signatures. So the check is off unless the
// user turns extensions.verifySignature on. VSCodium does the same.
export function allowOpenVsxExtensions(root) {
  patch(
    root,
    "src/vs/platform/extensionManagement/node/extensionManagementService.ts",
    "verifySignature = isBoolean(value) ? value : true;",
    "verifySignature = value === true;",
  );
  patch(
    root,
    "src/vs/workbench/contrib/extensions/browser/extensions.contribution.ts",
    /(\[VerifyExtensionSignatureConfigKey\]: \{[^}]*?default: )true/,
    "$1false",
  );
}

function brandSource(root) {
  const product = join(root, "product.json");
  const merged = { ...json(product), ...json(join(here, "product.json")) };
  merged.ciraCodeVersion = version;
  writeFileSync(product, `${JSON.stringify(merged, null, "\t")}\n`);

  const icons = join(here, "icons");
  replace(root, "resources/win32/code.ico", join(icons, "code.ico"));
  replace(root, "resources/win32/code_70x70.png", join(icons, "code_70x70.png"));
  replace(root, "resources/win32/code_150x150.png", join(icons, "code_150x150.png"));
  replace(root, "src/vs/workbench/browser/media/code-icon.svg", join(icons, "ciracode.svg"));
  for (const theme of ["light", "dark", "hcLight", "hcDark"]) {
    replace(root, `src/vs/workbench/browser/parts/editor/media/letterpress-${theme}.svg`, join(icons, `letterpress-${theme}.svg`));
  }
  dropCopilot(root);
  allowOpenVsxExtensions(root);
  console.log(`Branded the source as CiraCode ${version}.`);
}

/** The packaged app keeps its resources in a folder that may be named after the commit. */
export function findResources(root) {
  const candidates = [root, ...readdirSync(root).map((name) => join(root, name)).filter((path) => statSync(path).isDirectory())];
  const found = candidates.map((path) => join(path, "resources", "app")).find((path) => existsSync(join(path, "product.json")));
  if (!found) throw new Error(`No resources/app/product.json under ${root}.`);
  return found;
}

function brandPackage(root) {
  const app = findResources(root);
  const product = join(app, "product.json");
  const merged = { ...json(product), ...json(join(here, "gallery.json")) };
  writeFileSync(product, `${JSON.stringify(merged, null, "\t")}\n`);
  copyFileSync(join(here, "NOTICE.md"), join(root, "CIRACODE-NOTICE.md"));
  if (!existsSync(join(app, "LICENSE.txt"))) throw new Error("The packaged app lost upstream's LICENSE.txt.");
  console.log(`Added the Open VSX gallery and notices to ${app}.`);
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const [pass, root] = process.argv.slice(2);
  if (pass === "source" && root) brandSource(root);
  else if (pass === "package" && root) brandPackage(root);
  else {
    console.error("Usage: node apply.mjs <source|package> <path>");
    process.exit(1);
  }
}
