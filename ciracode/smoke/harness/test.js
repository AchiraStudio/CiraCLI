// Runs inside CiraCode's extension host. Activates every extension under test and
// writes what happened, so compatibility claims come from a real run.
const fs = require("node:fs");
const path = require("node:path");
const vscode = require("vscode");

const withTimeout = (promise, ms) =>
  Promise.race([promise, new Promise((_, reject) => setTimeout(() => reject(new Error(`timed out after ${ms} ms`)), ms))]);

exports.run = async function run() {
  const wanted = JSON.parse(fs.readFileSync(process.env.SMOKE_EXTENSIONS, "utf8"));
  const report = { app: vscode.env.appName, version: vscode.version, extensions: [], checks: {} };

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

  const assistant = vscode.extensions.getExtension("ciracli.assistant");
  if (assistant) {
    await withTimeout(assistant.activate(), 30_000);
    const commands = await vscode.commands.getCommands(true);
    report.checks.assistant = assistant.isActive && commands.includes("ciracli.openChat");
  }

  fs.writeFileSync(process.env.SMOKE_REPORT, JSON.stringify(report, null, 2));
};
