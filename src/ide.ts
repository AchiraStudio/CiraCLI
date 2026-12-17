/** What CiraCLI and CiraCode tell each other. */

export interface CiraCodeStatus {
  supported: boolean;
  installed: string | null;
  previous: string | null;
  staged: string | null;
  latest: string | null;
  latestUpstream: string | null;
  running: boolean;
  phase: "idle" | "checking" | "downloading" | "installing" | "starting";
  percent: number;
  error: string;
  /** The folder open in CiraCode, while it runs. */
  workspace: string | null;
  /** Where the running editor is, sign-in included. */
  url: string | null;
}

/** What the user is looking at in CiraCode. */
export interface EditorContext {
  folder: string;
  file?: string;
  selection?: { start: number; end: number; text: string };
  openFiles: string[];
  problems: { line: number; message: string }[];
}

export type ContextKey = "file" | "selection" | "problems" | "openFiles";

export function phaseText(status: CiraCodeStatus) {
  if (status.phase === "downloading") return `Downloading ${status.percent}%`;
  if (status.phase === "installing") return "Installing";
  if (status.phase === "checking") return "Checking";
  if (status.phase === "starting") return "Starting";
  return "";
}

/** The editor's address, opened on a folder. */
export function editorSrc(url: string, folder?: string) {
  // The sign-in cookie needs the editor on the same site as the window, which is
  // plain localhost while developing.
  const base = location.hostname === "localhost" ? url.replace("ciracode.tauri.localhost", "localhost") : url;
  if (!folder) return base;
  const path = folder.replace(/\\/g, "/");
  return `${base}&folder=${encodeURIComponent(path.startsWith("/") ? path : `/${path}`)}`;
}

export function samePath(a: string, b: string) {
  const clean = (p: string) => p.replace(/[\\/]+/g, "/").replace(/\/$/, "").toLowerCase();
  return clean(a) === clean(b);
}

/**
 * The editor context as it is added to a message. It is part of the message the
 * user sees, so nothing is sent behind their back.
 */
export function contextBlock(context: EditorContext | null, off: ContextKey[], chatFolder?: string) {
  if (!context) return "";
  const on = (key: ContextKey) => !off.includes(key);
  const lines: string[] = [];
  if (context.file && on("file")) lines.push(`Open file: ${context.file}`);
  if (context.selection && on("selection")) {
    const { start, end, text } = context.selection;
    // A fence longer than any run of backticks inside cannot be closed early.
    const longest = Math.max(2, ...[...text.matchAll(/`+/g)].map((m) => m[0].length));
    const fence = "`".repeat(longest + 1);
    const where = context.file ? ` of ${context.file}` : "";
    lines.push(`Selected lines ${start}-${end}${where}:\n${fence}\n${text}\n${fence}`);
  }
  if (context.problems.length > 0 && on("problems")) {
    lines.push(`Problems in this file:\n${context.problems.map((p) => `- line ${p.line}: ${p.message}`).join("\n")}`);
  }
  const others = context.openFiles.filter((f) => f !== context.file);
  if (others.length > 0 && on("openFiles")) lines.push(`Other open files: ${others.join(", ")}`);
  if (lines.length > 0 && context.folder && !(chatFolder && samePath(chatFolder, context.folder))) {
    lines.unshift(`Folder open in the editor: ${context.folder}`);
  }
  return lines.length > 0 ? `\n\n[From CiraCode]\n${lines.join("\n")}` : "";
}
