// Smoke test for a packaged CiraCode folder.
//   node ciracode/smoke.mjs <VSCode-win32-x64> [report.json]
// Fails when the app itself is broken. A third party extension that does not work is
// recorded in the report instead, because that is information, not a build error.
import { execFileSync, spawnSync } from "node:child_process";
import { cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { findResources, version } from "./apply.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const root = resolve(process.argv[2] ?? "VSCode-win32-x64");
const reportPath = resolve(process.argv[3] ?? "ciracode-smoke.json");
const fail = (message) => {
  console.error(`Smoke test failed: ${message}`);
  process.exit(1);
};

const app = findResources(root);
const product = JSON.parse(readFileSync(join(app, "product.json"), "utf8"));
if (product.nameShort !== "CiraCode") fail(`product name is ${product.nameShort}`);
if (!product.extensionsGallery?.serviceUrl?.includes("open-vsx.org")) fail("the Open VSX gallery is missing");
if (product.ciraCodeVersion !== version) fail(`version is ${product.ciraCodeVersion}, expected ${version}`);

const exe = join(root, "CiraCode.exe");
const cli = join(root, "bin", "ciracode.cmd");
if (!existsSync(exe) || !existsSync(cli)) fail(`missing ${exe} or ${cli}; found ${readdirSync(root).join(", ")}`);

// The assistant ships with CiraCLI; test it here the way CiraCLI installs it.
const assistant = join(here, "extension");
if (existsSync(assistant)) cpSync(assistant, join(app, "extensions", "ciracli-assistant"), { recursive: true });

const work = mkdtempSync(join(tmpdir(), "ciracode-smoke-"));
const dirs = ["--user-data-dir", join(work, "data"), "--extensions-dir", join(work, "extensions")];
const run = (args) => execFileSync("cmd", ["/c", cli, ...dirs, ...args], { encoding: "utf8", timeout: 600_000 });

const printed = execFileSync("cmd", ["/c", cli, "--version"], { encoding: "utf8", timeout: 120_000 }).trim();
console.log(`--version:\n${printed}`);

const wanted = JSON.parse(readFileSync(join(here, "smoke", "extensions.json"), "utf8"));
const installFailures = {};
for (const { id } of wanted) {
  try {
    run(["--install-extension", id]);
    console.log(`installed ${id}`);
  } catch (error) {
    installFailures[id] = String(error.stderr || error.stdout || error.message).trim().slice(-300);
    console.log(`could not install ${id}`);
  }
}
if (Object.keys(installFailures).length === wanted.length) fail("no extension could be installed from Open VSX");

const workspace = join(work, "workspace");
mkdirSync(join(work, "data", "User"), { recursive: true });
mkdirSync(workspace, { recursive: true });
writeFileSync(join(work, "data", "User", "settings.json"), JSON.stringify({ "security.workspace.trust.enabled": false, "telemetry.telemetryLevel": "off" }));
writeFileSync(join(workspace, "index.ts"), "export const answer = 42;\n");

const report = join(work, "report.json");
const result = spawnSync(exe, [
  workspace,
  ...dirs,
  `--extensionDevelopmentPath=${join(here, "smoke", "harness")}`,
  `--extensionTestsPath=${join(here, "smoke", "harness", "test.js")}`,
  "--disable-workspace-trust",
  "--skip-welcome",
  "--skip-release-notes",
], {
  stdio: "inherit",
  timeout: 900_000,
  env: { ...process.env, SMOKE_EXTENSIONS: join(here, "smoke", "extensions.json"), SMOKE_REPORT: report },
});
if (result.status !== 0 || !existsSync(report)) fail(`the editor run ended with status ${result.status} (${result.error?.message ?? "no report"})`);

const output = JSON.parse(readFileSync(report, "utf8"));
output.ciraCodeVersion = version;
output.tested = new Date().toISOString().slice(0, 10);
for (const entry of output.extensions) {
  if (installFailures[entry.id]) Object.assign(entry, { status: "not available", error: installFailures[entry.id] });
}
writeFileSync(reportPath, `${JSON.stringify(output, null, 2)}\n`);
console.log(JSON.stringify(output, null, 2));

if (!output.checks.workspace || !output.checks.format) fail("the editor could not open and format a file");
if (output.checks.assistant === false) fail("the CiraCLI assistant extension did not activate");
// The editor's helper processes can hold files briefly after it exits. A leftover
// temp folder says nothing about the build.
try {
  rmSync(work, { recursive: true, force: true, maxRetries: 5, retryDelay: 500 });
} catch (error) {
  console.warn(`Could not remove ${work}: ${error.message}`);
}
console.log("Smoke test passed.");
