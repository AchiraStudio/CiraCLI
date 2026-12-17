// Smoke test for a built CiraCode server.
//   node ciracode/smoke.mjs <vscode-reh-web-win32-x64> [report.json]
// Opens the editor in Edge, framed the way CiraCLI frames it, and lets the harness
// extension report from inside. Fails when the app itself is broken. A third party
// extension that does not work is recorded in the report instead, because that is
// information, not a build error. It adds files to the folder, so package first.
import { execFileSync, spawn, spawnSync } from "node:child_process";
import { cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { randomBytes } from "node:crypto";
import { version } from "./apply.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const root = resolve(process.argv[2] ?? "vscode-reh-web-win32-x64");
const reportPath = resolve(process.argv[3] ?? "ciracode-smoke.json");
const running = [];
const stop = () => {
  for (const child of running.splice(0)) spawnSync("taskkill", ["/T", "/F", "/PID", String(child.pid)]);
};
const fail = (message) => {
  stop();
  console.error(`Smoke test failed: ${message}`);
  process.exit(1);
};

const product = JSON.parse(readFileSync(join(root, "product.json"), "utf8"));
if (product.nameShort !== "CiraCode") fail(`product name is ${product.nameShort}`);
if (!product.extensionsGallery?.serviceUrl?.includes("open-vsx.org")) fail("the Open VSX gallery is missing");
if (product.ciraCodeVersion !== version) fail(`version is ${product.ciraCodeVersion}, expected ${version}`);

const node = join(root, "node.exe");
const main = join(root, "out", "server-main.js");
if (!existsSync(node) || !existsSync(main)) fail(`missing ${node} or ${main}`);
if (!existsSync(join(root, "LICENSE.txt"))) fail("upstream's LICENSE.txt is missing");

// The assistant ships with CiraCLI; test it here the way CiraCLI installs it.
cpSync(join(here, "extension"), join(root, "extensions", "ciracli-assistant"), { recursive: true });
cpSync(join(here, "smoke", "harness"), join(root, "extensions", "ciracode-smoke"), { recursive: true });

const work = mkdtempSync(join(tmpdir(), "ciracode-smoke-"));
const dirs = ["--server-data-dir", join(work, "data"), "--extensions-dir", join(work, "extensions"), "--accept-server-license-terms"];
const cli = (args) => execFileSync(node, [main, ...dirs, ...args], { encoding: "utf8", timeout: 600_000 });

console.log(`--version:\n${cli(["--version"]).trim()}`);

const wanted = JSON.parse(readFileSync(join(here, "smoke", "extensions.json"), "utf8"));
const installFailures = {};
for (const { id } of wanted) {
  try {
    cli(["--install-extension", id]);
    console.log(`installed ${id}`);
  } catch (error) {
    installFailures[id] = String(error.stderr || error.stdout || error.message).trim().slice(-300);
    console.log(`could not install ${id}`);
  }
}
if (Object.keys(installFailures).length === wanted.length) fail("no extension could be installed from Open VSX");

const workspace = join(work, "workspace");
mkdirSync(workspace, { recursive: true });
writeFileSync(join(workspace, "index.ts"), "export const answer = 42;\n");
mkdirSync(join(work, "data", "data", "Machine"), { recursive: true });
writeFileSync(join(work, "data", "data", "Machine", "settings.json"), JSON.stringify({ "telemetry.telemetryLevel": "off" }));

const listen = (handler) =>
  new Promise((done) => {
    const server = createServer(handler);
    server.listen(0, "127.0.0.1", () => done(server));
  });
const freePort = async () => {
  const server = await listen(() => {});
  const { port } = server.address();
  server.close();
  return port;
};
const until = async (seconds, ready) => {
  for (let i = 0; i < seconds * 2; i++) {
    if (await ready()) return true;
    await new Promise((done) => setTimeout(done, 500));
  }
  return false;
};

const port = await freePort();
const token = randomBytes(24).toString("hex");
writeFileSync(join(work, "token"), token);
const report = join(work, "report.json");
const server = spawn(
  node,
  [main, ...dirs, "--host", "127.0.0.1", "--port", String(port), "--connection-token-file", join(work, "token"), "--disable-workspace-trust"],
  { stdio: "inherit", env: { ...process.env, SMOKE_EXTENSIONS: join(here, "smoke", "extensions.json"), SMOKE_REPORT: report } },
);
running.push(server);
const up = await until(120, () => fetch(`http://127.0.0.1:${port}/version`).then((r) => r.ok, () => false));
if (!up) fail("the server did not start");

const folder = `/${workspace.replaceAll("\\", "/")}`;
const editor = `http://ciracode.tauri.localhost:${port}/?tkn=${token}&folder=${encodeURIComponent(folder)}`;
const page = await listen((req, res) => {
  res.writeHead(200, { "content-type": "text/html" });
  res.end(`<!doctype html><iframe src="${editor}" style="width:1280px;height:800px"></iframe>`);
});
const edge = [
  "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe",
  "C:/Program Files/Microsoft/Edge/Application/msedge.exe",
].find(existsSync);
if (!edge) fail("Microsoft Edge is needed for this test");
running.push(
  spawn(edge, [
    "--headless=new",
    "--no-first-run",
    "--window-size=1280,800",
    "--remote-debugging-port=0",
    `--user-data-dir=${join(work, "edge")}`,
    `http://tauri.localhost:${page.address().port}/`,
  ]),
);
const reported = await until(900, () => existsSync(report));
stop();
page.close();
if (!reported) fail("the editor never reported back, so it did not load inside the frame");

const output = JSON.parse(readFileSync(report, "utf8"));
output.ciraCodeVersion = version;
output.tested = new Date().toISOString().slice(0, 10);
for (const entry of output.extensions) {
  if (installFailures[entry.id]) Object.assign(entry, { status: "not available", error: installFailures[entry.id] });
}
writeFileSync(reportPath, `${JSON.stringify(output, null, 2)}\n`);
console.log(JSON.stringify(output, null, 2));

if (output.error) fail(`the harness stopped: ${output.error}`);
if (!output.checks.workspace || !output.checks.format) fail("the editor could not open and format a file");
if (!output.checks.panel) fail("an extension panel did not run");
if (!output.checks.assistant) fail("the CiraCLI assistant extension did not activate");
// The editor's helper processes can hold files briefly after it exits. A leftover
// temp folder says nothing about the build.
try {
  rmSync(work, { recursive: true, force: true, maxRetries: 5, retryDelay: 500 });
} catch (error) {
  console.warn(`Could not remove ${work}: ${error.message}`);
}
console.log("Smoke test passed.");
process.exit(0);
