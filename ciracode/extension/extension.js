// CiraCLI's chat in CiraCode. The chat itself is CiraCLI's own interface, served
// by the running app on this computer, so providers, models, conversations and
// permissions are the same ones. This file only connects it to the editor.
const vscode = require("vscode");
const fs = require("fs");
const path = require("path");
const crypto = require("crypto");

const MAX_SELECTION = 20_000;
const MAX_PROBLEMS = 20;

const bridgeFile = () =>
  process.env.CIRACLI_BRIDGE || path.join(process.env.APPDATA || "", "com.ciracli.app", "ciracode", "bridge.json");

/** Where the running CiraCLI listens, or null when it is not running. */
function readBridge() {
  try {
    const { port, token } = JSON.parse(fs.readFileSync(bridgeFile(), "utf8"));
    return Number.isInteger(port) && typeof token === "string" ? { port, token } : null;
  } catch {
    return null;
  }
}

async function ask(bridge, route, body) {
  const response = await fetch(`http://127.0.0.1:${bridge.port}${route}`, {
    method: body ? "POST" : "GET",
    headers: { authorization: `Bearer ${bridge.token}`, "content-type": "application/json" },
    body: body && JSON.stringify(body),
    signal: AbortSignal.timeout(2000),
  });
  if (!response.ok) throw new Error(`CiraCLI answered ${response.status}`);
}

const folderPath = () => vscode.workspace.workspaceFolders?.find((f) => f.uri.scheme === "file")?.uri.fsPath ?? "";

const relative = (uri) => vscode.workspace.asRelativePath(uri, false);

/** What the user is looking at, as plain data for the chat. */
function editorContext(editor) {
  const context = { folder: folderPath(), openFiles: [], problems: [] };
  context.openFiles = vscode.window.tabGroups.all
    .flatMap((group) => group.tabs)
    .map((tab) => tab.input?.uri)
    .filter((uri) => uri?.scheme === "file")
    .map(relative)
    .slice(0, 30);
  if (!editor || editor.document.uri.scheme !== "file") return context;
  const { document, selection } = editor;
  context.file = relative(document.uri);
  if (!selection.isEmpty) {
    context.selection = {
      start: selection.start.line + 1,
      end: selection.end.line + 1,
      text: document.getText(selection).slice(0, MAX_SELECTION),
    };
  }
  context.problems = vscode.languages
    .getDiagnostics(document.uri)
    .filter((d) => d.severity <= vscode.DiagnosticSeverity.Warning)
    .slice(0, MAX_PROBLEMS)
    .map((d) => ({ line: d.range.start.line + 1, message: d.message }));
  return context;
}

function page(webview, bridge) {
  if (!bridge) {
    return `<!doctype html><meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'">
<body style="font-family: var(--vscode-font-family); color: var(--vscode-foreground); padding: 16px; line-height: 1.5">
<p><strong>CiraCLI is not running.</strong></p>
<p>Start CiraCLI and the assistant appears here by itself.</p>`;
  }
  const origin = `http://127.0.0.1:${bridge.port}`;
  const nonce = crypto.randomBytes(16).toString("hex");
  return `<!doctype html><meta http-equiv="Content-Security-Policy"
 content="default-src 'none'; frame-src ${origin}; style-src 'unsafe-inline'; script-src 'nonce-${nonce}'">
<style>html, body, iframe { margin: 0; padding: 0; border: 0; width: 100%; height: 100%; overflow: hidden }</style>
<iframe id="chat" title="CiraCLI assistant" allow="clipboard-read; clipboard-write"
 src="${origin}/?view=assistant#token=${encodeURIComponent(bridge.token)}"></iframe>
<script nonce="${nonce}">
  const vscode = acquireVsCodeApi();
  const chat = document.getElementById("chat");
  addEventListener("message", (event) => {
    // From the chat to the editor, or from the editor to the chat.
    if (event.source === chat.contentWindow) {
      if (event.origin === "${origin}") vscode.postMessage(event.data);
    } else if (event.origin === location.origin) {
      chat.contentWindow.postMessage(event.data, "${origin}");
    }
  });
</script>`;
}

function activate(context) {
  let view = null;
  let shown = "";
  let lastEditor = vscode.window.activeTextEditor;
  let timer = null;

  const send = (extra) => view?.webview.postMessage({ type: "ciracli:context", context: editorContext(lastEditor), ...extra });
  const sendSoon = () => {
    clearTimeout(timer);
    timer = setTimeout(send, 250);
  };

  /** Loads the chat again whenever CiraCLI has restarted. */
  const render = () => {
    if (!view) return;
    const bridge = readBridge();
    const key = bridge ? `${bridge.port}:${bridge.token}` : "";
    if (key === shown && view.webview.html) return;
    shown = key;
    view.webview.html = page(view.webview, bridge);
  };

  const shareWorkspace = () => {
    try {
      const file = path.join(path.dirname(bridgeFile()), "workspace.json");
      fs.mkdirSync(path.dirname(file), { recursive: true });
      fs.writeFileSync(file, JSON.stringify({ folder: folderPath() }));
    } catch {
      // Only costs CiraCLI knowing which folder is open.
    }
  };

  async function openFile(target) {
    const folder = folderPath();
    if (typeof target !== "string" || !target) return;
    const uri = vscode.Uri.file(path.resolve(folder || ".", target));
    await vscode.commands.executeCommand("vscode.open", uri);
  }

  async function openChanges(target) {
    if (!target) return vscode.commands.executeCommand("workbench.view.scm");
    const uri = vscode.Uri.file(path.resolve(folderPath() || ".", target));
    try {
      await vscode.commands.executeCommand("git.openChange", uri);
    } catch {
      await openFile(target);
    }
  }

  async function switchTo(target) {
    const bridge = readBridge();
    try {
      if (!bridge) throw new Error("not running");
      await ask(bridge, "/bridge/focus", { view: target, folder: folderPath() });
    } catch {
      vscode.window.showWarningMessage("CiraCLI is not running. Start it, then try again.");
    }
  }

  async function reveal() {
    await vscode.commands.executeCommand("ciracli.assistant.focus");
  }

  context.subscriptions.push(
    vscode.window.registerWebviewViewProvider(
      "ciracli.assistant",
      {
        resolveWebviewView(resolved) {
          view = resolved;
          shown = "";
          resolved.webview.options = { enableScripts: true };
          resolved.webview.onDidReceiveMessage((message) => {
            if (message?.type === "ciracli:ready") send();
            else if (message?.type === "ciracli:openFile") void openFile(message.path);
            else if (message?.type === "ciracli:openChanges") void openChanges(message.path);
          });
          resolved.onDidDispose(() => (view = null));
          render();
        },
      },
      { webviewOptions: { retainContextWhenHidden: true } },
    ),
    vscode.commands.registerCommand("ciracli.openChat", reveal),
    vscode.commands.registerCommand("ciracli.askAboutSelection", async () => {
      await reveal();
      send({ focus: true });
    }),
    vscode.commands.registerCommand("ciracli.openCiraCli", () => switchTo("chat")),
    vscode.commands.registerCommand("ciracli.openMcpHub", () => switchTo("mcp")),
    vscode.window.onDidChangeActiveTextEditor((editor) => {
      // Focusing the chat leaves no active editor; keep the one being discussed.
      if (editor) lastEditor = editor;
      else if (!vscode.window.visibleTextEditors.includes(lastEditor)) lastEditor = undefined;
      sendSoon();
    }),
    vscode.window.onDidChangeTextEditorSelection((event) => {
      lastEditor = event.textEditor;
      sendSoon();
    }),
    vscode.languages.onDidChangeDiagnostics(sendSoon),
    vscode.workspace.onDidChangeWorkspaceFolders(() => {
      shareWorkspace();
      sendSoon();
    }),
  );

  for (const [text, command, tooltip] of [
    ["$(comment-discussion) CiraCLI Chat", "ciracli.openCiraCli", "Switch to CiraCLI Chat"],
    ["$(plug) MCP Hub", "ciracli.openMcpHub", "Open the MCP Hub in CiraCLI"],
    ["$(sparkle) Assistant", "ciracli.openChat", "Show the assistant (Ctrl+Alt+I)"],
  ]) {
    const item = vscode.window.createStatusBarItem(vscode.StatusBarAlignment.Left, 1000);
    Object.assign(item, { text, command, tooltip });
    item.show();
    context.subscriptions.push(item);
  }

  shareWorkspace();
  const watch = setInterval(render, 3000);
  context.subscriptions.push({ dispose: () => clearInterval(watch) });
}

module.exports = { activate, deactivate() {} };
