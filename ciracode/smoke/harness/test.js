// Runs inside CiraCode's extension host. Activates every extension under test and
// writes what happened, so compatibility claims come from a real run.
const fs = require("node:fs");
const path = require("node:path");
const vscode = require("vscode");

const withTimeout = (promise, ms) =>
  Promise.race([promise, new Promise((_, reject) => setTimeout(() => reject(new Error(`timed out after ${ms} ms`)), ms))]);

async function check(report) {
  const wanted = JSON.parse(fs.readFileSync(process.env.SMOKE_EXTENSIONS, "utf8"));
  for (const { id, kind } of wanted) {
    const extension = vscode.extensions.getExtension(id);
    if (!extension) {
      report.extensions.push({ id, kind, status: "not installed" });
      continue;
    }
    try {
      await withTimeout(extension.activate(), 60_000);
      report.extensions.push({ id, kind, status: "activated", version: extension.packageJSON.version });
    } catch (error) {
      report.extensions.push({ id, kind, status: "failed", version: extension.packageJSON.version, error: String(error).slice(0, 300) });
    }
  }

  // The editor itself: open, edit, save and format a file, and read the workspace.
  const folder = vscode.workspace.workspaceFolders?.[0]?.uri.fsPath;
  report.checks.workspace = Boolean(folder);
  const file = path.join(folder, "smoke.json");
  fs.writeFileSync(file, '{"a":1,  "b":[1,2]}');
  const document = await vscode.workspace.openTextDocument(file);
  await vscode.window.showTextDocument(document);
  const edits = await vscode.commands.executeCommand("vscode.executeFormatDocumentProvider", document.uri, { tabSize: 2, insertSpaces: true });
  report.checks.format = Array.isArray(edits) && edits.length > 0;

  // Many extensions are mostly a panel, so a panel's script has to run and answer.
  const panel = vscode.window.createWebviewPanel("ciracodeSmoke", "Smoke", vscode.ViewColumn.Beside, { enableScripts: true });
  const answered = new Promise((resolve) => panel.webview.onDidReceiveMessage(resolve));
  panel.webview.html = '<!doctype html><script>acquireVsCodeApi().postMessage("ok")</script>';
  report.checks.panel = await withTimeout(answered, 60_000).then((message) => message === "ok", () => false);
  panel.dispose();

  const assistant = vscode.extensions.getExtension("ciracli.ciracli-assistant");
  if (assistant) {
    await withTimeout(assistant.activate(), 30_000);
    const commands = await vscode.commands.getCommands(true);
    report.checks.assistant = assistant.isActive && commands.includes("ciracli.openChat");
  }
}

exports.activate = async function activate() {
  const target = process.env.SMOKE_REPORT;
  if (!target || fs.existsSync(target)) return;
  const report = { app: vscode.env.appName, version: vscode.version, extensions: [], checks: {} };
  try {
    await check(report);
  } catch (error) {
    report.error = String(error.stack || error).slice(0, 600);
  }
  // Renamed into place, so the test never reads half a report.
  fs.writeFileSync(`${target}.part`, JSON.stringify(report, null, 2));
  fs.renameSync(`${target}.part`, target);
};
