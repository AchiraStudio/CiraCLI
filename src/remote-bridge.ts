/**
 * Lets the app's own UI run in a browser for Remote Control. Without Tauri
 * underneath, this stands in for its internals: commands and events travel
 * over a WebSocket to the desktop app. Import it before anything from Tauri.
 */

type Callback = (payload: unknown) => void;
type Args = Record<string, any>;
interface Pending {
  resolve: (value: unknown) => void;
  reject: (error: unknown) => void;
}

// A frame is never the app's own window, even though Windows gives it Tauri's bridge.
export const isRemote = window !== window.top || !("__TAURI_INTERNALS__" in window);
/** The chat shown in CiraCode's sidebar. */
export const isAssistant = isRemote && new URLSearchParams(location.search).get("view") === "assistant";

const TOKEN_KEY = "ciracli.remoteToken";
const callbacks = new Map<number, Callback>();
const listeners = new Map<string, Set<number>>();
const pending = new Map<number, Pending>();
/** Picked in the browser, waiting for the app to "add" them by path. */
const uploads = new Map<string, File>();
/** Requests made while the socket is down, sent once it is back. */
let queue: string[] = [];
let socket: WebSocket | null = null;
let ready = false;
let connectedBefore = false;
let nextId = 1;
let token = "";

/** The token arrives in the link's fragment, which never reaches any server. */
function readToken() {
  const given = new URLSearchParams(location.hash.slice(1)).get("token");
  try {
    if (given) sessionStorage.setItem(TOKEN_KEY, given);
    if (given) history.replaceState(null, "", location.pathname + location.search);
    return given ?? sessionStorage.getItem(TOKEN_KEY) ?? "";
  } catch {
    return given ?? "";
  }
}

function banner(text: string | null) {
  let el = document.getElementById("remote-banner");
  if (!text) return el?.remove();
  if (!el) {
    el = document.createElement("div");
    el.id = "remote-banner";
    el.setAttribute("role", "status");
    document.body.appendChild(el);
  }
  el.textContent = text;
}

function emit(event: string, payload: unknown) {
  for (const id of listeners.get(event) ?? []) callbacks.get(id)?.({ event, id, payload });
}

function connect() {
  const ws = new WebSocket(`${location.protocol === "https:" ? "wss" : "ws"}://${location.host}/ws`);
  socket = ws;
  ws.onopen = () => ws.send(JSON.stringify({ token }));
  ws.onmessage = ({ data }) => {
    const message = JSON.parse(data);
    if (message.type === "ready") {
      ready = true;
      banner(null);
      queue.forEach((request) => ws.send(request));
      queue = [];
      if (connectedBefore) emit("remote:resync", null);
      connectedBefore = true;
    } else if (message.type === "event") {
      emit(message.event, message.payload);
    } else {
      const request = pending.get(message.id);
      pending.delete(message.id);
      if (message.ok) request?.resolve(message.value);
      else request?.reject(message.value);
    }
  };
  ws.onclose = (e) => {
    if (socket !== ws) return;
    socket = null;
    ready = false;
    // What was already sent will never be answered on a new connection.
    const unsent = new Set(queue.map((request) => JSON.parse(request).id));
    for (const [id, request] of pending) {
      if (unsent.has(id)) continue;
      pending.delete(id);
      request.reject("The connection to CiraCLI dropped. Anything already running carries on.");
    }
    if (e.code === 4001) {
      banner("This link has expired. Open the current Remote Control link from CiraCLI on your computer.");
      return;
    }
    banner("Reconnecting to CiraCLI…");
    setTimeout(() => !socket && connect(), 1500);
  };
}

function call(cmd: string, args: Args): Promise<unknown> {
  const id = nextId++;
  const request = JSON.stringify({ type: "invoke", id, cmd, args });
  return new Promise((resolve, reject) => {
    pending.set(id, { resolve, reject });
    if (ready) socket!.send(request);
    else queue.push(request);
  });
}

function pickFiles(multiple: boolean): Promise<string[] | string | null> {
  return new Promise((resolve) => {
    const input = document.createElement("input");
    input.type = "file";
    input.multiple = multiple;
    input.onchange = () => {
      const paths = [...(input.files ?? [])].map((file) => {
        const path = `upload:${nextId++}/${file.name}`;
        uploads.set(path, file);
        return path;
      });
      resolve(multiple ? paths : (paths[0] ?? null));
    };
    input.oncancel = () => resolve(null);
    input.click();
  });
}

const base64 = (file: File) =>
  new Promise<string>((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result).split(",")[1] ?? "");
    reader.onerror = () => reject("Could not read the file.");
    reader.readAsDataURL(file);
  });

async function invoke(cmd: string, args: Args = {}): Promise<unknown> {
  switch (cmd) {
    case "plugin:event|listen": {
      const ids = listeners.get(args.event) ?? new Set();
      listeners.set(args.event, ids.add(args.handler));
      return args.handler;
    }
    case "plugin:event|unlisten":
      listeners.get(args.event)?.delete(args.eventId);
      return null;
    case "plugin:dialog|open":
      if (args.options?.directory) throw "Choose folders on the computer running CiraCLI.";
      return pickFiles(Boolean(args.options?.multiple));
    case "plugin:opener|open_url":
      window.open(args.url, "_blank", "noopener");
      return null;
    case "attachment_add_path": {
      const file = uploads.get(args.path);
      if (!file) break;
      uploads.delete(args.path);
      return call("attachment_add_data", { name: file.name, data: await base64(file) });
    }
    case "remote_status":
      return null;
  }
  // There is no window to control and no app to update from a browser.
  if (cmd.startsWith("plugin:window|") || cmd === "plugin:updater|check") return null;
  if (cmd.startsWith("plugin:")) throw "This is only available in the desktop app.";
  return call(cmd, args);
}

/** Browsers hide these on plain `http`, which a LAN link is. */
function patchInsecureContext() {
  if (window.isSecureContext) return;
  crypto.randomUUID ??= () =>
    "10000000-1000-4000-8000-100000000000".replace(/[018]/g, (c) =>
      (Number(c) ^ (crypto.getRandomValues(new Uint8Array(1))[0] & (15 >> (Number(c) / 4)))).toString(16),
    ) as ReturnType<typeof crypto.randomUUID>;
  Object.defineProperty(navigator, "clipboard", {
    value: {
      writeText: async (text: string) => {
        const area = document.body.appendChild(document.createElement("textarea"));
        area.value = text;
        area.select();
        document.execCommand("copy");
        area.remove();
      },
      readText: async () => "",
    },
  });
}

if (isRemote) {
  token = readToken();
  patchInsecureContext();
  document.documentElement.dataset.remote = "";
  if (isAssistant) document.documentElement.dataset.assistant = "";
  Object.assign(window, {
    __CIRACLI_IPC__: {
      metadata: { currentWindow: { label: "main" }, currentWebview: { label: "main", windowLabel: "main" } },
      transformCallback: (callback: Callback) => {
        const id = nextId++;
        callbacks.set(id, callback);
        return id;
      },
      unregisterCallback: (id: number) => callbacks.delete(id),
      convertFileSrc: (path: string) => path,
      invoke,
    },
    __CIRACLI_IPC_EVENTS__: {
      unregisterListener: (event: string, id: number) => listeners.get(event)?.delete(id),
    },
  });
  connect();
  // Phones suspend the socket in the background; do not wait out the timer.
  document.addEventListener("visibilitychange", () => {
    if (document.visibilityState === "visible" && !socket) connect();
  });
} else {
  Object.assign(window, {
    __CIRACLI_IPC__: Reflect.get(window, "__TAURI_INTERNALS__"),
    __CIRACLI_IPC_EVENTS__: Reflect.get(window, "__TAURI_EVENT_PLUGIN_INTERNALS__"),
  });
}
