import { invoke } from "@tauri-apps/api/core";

export interface Project {
  id: string;
  name: string;
  root: string;
  pinned: boolean;
  isGit: boolean;
  instructions: string;
  createdAt: string;
  lastOpenedAt: string | null;
}
export interface ProjectPatch {
  name?: string;
  pinned?: boolean;
  instructions?: string;
}
export interface FileEntry {
  name: string;
  relPath: string;
  isDir: boolean;
}
export interface TerminalInfo {
  id: string;
  projectId: string | null;
  cwd: string;
  shell: string;
  running: boolean;
  exitCode: number | null;
}
export interface Attached {
  data: string;
  lastSeq: number;
  info: TerminalInfo;
}
export interface OutputEvent {
  id: string;
  seq: number;
  data: string;
}
export interface ExitEvent {
  id: string;
  exitCode: number | null;
}

export const api = {
  projectList: () => invoke<Project[]>("project_list"),
  projectRegister: (path: string) => invoke<Project>("project_register", { path }),
  projectOpen: (id: string) => invoke<Project>("project_open", { id }),
  projectUpdate: (id: string, patch: ProjectPatch) =>
    invoke<Project>("project_update", { id, patch }),
  projectRemove: (id: string) => invoke<void>("project_remove", { id }),
  projectListDir: (id: string, rel: string) =>
    invoke<FileEntry[]>("project_list_dir", { id, rel }),

  terminalOpen: (projectId: string | null, cols: number, rows: number, cwd?: string) =>
    invoke<TerminalInfo>("terminal_open", { projectId, cwd: cwd ?? null, cols, rows }),
  terminalWrite: (id: string, data: string) => invoke<void>("terminal_write", { id, data }),
  terminalResize: (id: string, cols: number, rows: number) =>
    invoke<void>("terminal_resize", { id, cols, rows }),
  terminalAttach: (id: string, afterSeq: number) =>
    invoke<Attached>("terminal_attach", { id, afterSeq }),
  terminalList: () => invoke<TerminalInfo[]>("terminal_list"),
  terminalClose: (id: string) => invoke<void>("terminal_close", { id }),
};

export const errorMessage = (e: unknown) => (typeof e === "string" ? e : String(e));
