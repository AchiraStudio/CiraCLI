// Turns a Code - OSS checkout into CiraCode. Two passes, because the Open VSX gallery
// must not be set while the build downloads its built-in extensions.
//   node ciracode/apply.mjs source <vscode checkout>               before the build
//   node ciracode/apply.mjs package <server folder> <checkout>     after the build
// CiraCode is the web server build of Code - OSS: CiraCLI runs it and shows it in its
// own window. Upstream's license files and notices are never changed.
import { copyFileSync, existsSync, readFileSync, writeFileSync } from "node:fs";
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
  const path = join(root, "build", "gulpfile.reh.ts");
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

// CiraCode's assistant replaces the built-in AI features, so they start switched off.
// Doing it here also stops the first-launch screen that asks for a Copilot sign-in.
export function disableBuiltInAi(root) {
  patch(
    root,
    "src/vs/workbench/contrib/chat/browser/chat.shared.contribution.ts",
    /(\[ChatAIDisabledSettingId\]: \{[^}]*?default: )false/,
    "$1true",
  );
}

// Changes that let the editor work framed inside CiraCLI's window.
export function serveInsideCiraCli(root) {
  // As tall as CiraCLI's own title bar, which shares that row with the editor's.
  patch(root, "src/vs/platform/window/common/window.ts", "DEFAULT_CUSTOM_TITLEBAR_HEIGHT = 35;", "DEFAULT_CUSTOM_TITLEBAR_HEIGHT = 46;");
  // The welcome page names Microsoft's product in a title product.json does not reach.
  const welcome = "src/vs/workbench/contrib/welcomeGettingStarted/common/gettingStartedContent.ts";
  patch(root, welcome, "Get Started with VS Code for the Web", "Get Started with CiraCode");
  patch(root, welcome, "'Setup VS Code Web'", "'Setup CiraCode'");
  // The "remote" computer is this one, so the Extensions list should not name the server.
  patch(
    root,
    "src/vs/workbench/services/extensionManagement/common/extensionManagementServerService.ts",
    "get label() { return labelService.getHostLabel(Schemas.vscodeRemote, remoteAgentConnection.remoteAuthority) || localize('remote', \"Remote\"); },",
    "label: localize('remote', \"This PC\"),",
  );
  const client = "src/vs/server/node/webClientServer.ts";
  // Extension panels load from a Microsoft host by default. Serve them from this
  // server instead, each on its own *.localhost name so panels stay isolated.
  patch(
    root,
    client,
    "embedderIdentifier: 'server-distro',",
    "embedderIdentifier: 'server-distro',\n\t\t\twebviewContentExternalBaseUrlTemplate: `http://{{uuid}}.localhost:${new URL(`http://${remoteAuthority}`).port}${staticRoute}/out/vs/workbench/contrib/webview/browser/pre/`,",
  );
  patch(root, client, "frame-src 'self' https://*.vscode-cdn.net data:;", "frame-src 'self' http://*.localhost:* data:;");
  // Those names do not have the sign-in cookie. The panel shell is public code from
  // this build, so it alone is served without one.
  patch(
    root,
    "src/vs/server/node/remoteExtensionHostAgentServer.ts",
    "if (!httpRequestHasValidConnectionToken(this._connectionToken, req, parsedUrl.searchParams)) {",
    "const isWebviewShell = /^\\/static\\/out\\/vs\\/workbench\\/contrib\\/webview\\/browser\\/pre\\/[\\w.-]+$/.test(pathname);\n\t\tif (!isWebviewShell && !httpRequestHasValidConnectionToken(this._connectionToken, req, parsedUrl.searchParams)) {",
  );
}

function brandSource(root) {
  const product = join(root, "product.json");
  const merged = { ...json(product), ...json(join(here, "product.json")) };
  merged.ciraCodeVersion = version;
  writeFileSync(product, `${JSON.stringify(merged, null, "\t")}\n`);

  const icons = join(here, "icons");
  replace(root, "resources/server/favicon.ico", join(icons, "code.ico"));
  replace(root, "src/vs/workbench/browser/media/code-icon.svg", join(icons, "ciracode.svg"));
  for (const theme of ["light", "dark", "hcLight", "hcDark"]) {
    replace(root, `src/vs/workbench/browser/parts/editor/media/letterpress-${theme}.svg`, join(icons, `letterpress-${theme}.svg`));
  }
  dropCopilot(root);
  allowOpenVsxExtensions(root);
  disableBuiltInAi(root);
  serveInsideCiraCli(root);
  console.log(`Branded the source as CiraCode ${version}.`);
}

function brandPackage(root, source) {
  const product = join(root, "product.json");
  const merged = { ...json(product), ...json(join(here, "gallery.json")) };
  writeFileSync(product, `${JSON.stringify(merged, null, "\t")}\n`);
  copyFileSync(join(here, "NOTICE.md"), join(root, "CIRACODE-NOTICE.md"));
  // The server build does not copy upstream's license files by itself.
  for (const file of ["LICENSE.txt", "ThirdPartyNotices.txt"]) copyFileSync(join(source, file), join(root, file));
  console.log(`Added the Open VSX gallery and notices to ${root}.`);
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const [pass, root, source] = process.argv.slice(2);
  if (pass === "source" && root) brandSource(root);
  else if (pass === "package" && root && source) brandPackage(root, source);
  else {
    console.error("Usage: node apply.mjs source <checkout> | package <server folder> <checkout>");
    process.exit(1);
  }
}
