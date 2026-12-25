/** Typed calls for settings, context controls, Git tools, search, tasks and providers. */
import { invoke } from "@tauri-apps/api/core";
import type { Conversation, FilePreview } from "./api";

export interface AppSettings {
  maxParallelRuns: number;
  runTimeoutMinutes: number;
  checkpointBeforeRun: boolean;
  deniedRules: string[];
  cliCheckMinutes: number;
  cliAutoUpdate: boolean;
  ciracodeAutoUpdate: boolean;
}

export interface CliUpdate {
  id: string;
  name: string;
  installed: string;
  /** Empty when the CLI does not publish its latest version where CiraCLI can read it. */
  latest: string;
  state: "current" | "outdated" | "unknown";
  /** Whether CiraCLI can install the update itself. */
  updatable: boolean;
  /** What the last update attempt said, if any. */
  message: string;
}

export interface CheckCommand {
  label: string;
  command: string;
}

export interface ProjectContext {
  pinned: string[];
  excluded: string[];
  layers: { instructions: boolean; knowledge: boolean; codeMap: boolean; skills: boolean };
  mcpOff: string[];
  commands: CheckCommand[];
}

export interface ContextSection {
  name: string;
  text: string;
  tokens: number;
}

export interface ActivityEvent {
  id: number;
  at: string;
  projectId: string | null;
  conversationId: string | null;
  kind: string;
  summary: string;
}

export interface Branches {
  current: string;
  all: string[];
  upstream: string | null;
  ahead: number;
  behind: number;
}

export interface FileHit {
  path: string;
  snippet: string;
}

export interface MessageHit {
  conversationId: string;
  title: string;
  snippet: string;
}

export interface CheckResult {
  label: string;
  ok: boolean;
  code: number | null;
  seconds: number;
}

export type TaskState = "draft" | "ready" | "running" | "review" | "accepted" | "rejected" | "failed";

export interface BoardTask {
  id: string;
  projectId: string;
  conversationId: string | null;
  title: string;
  description: string;
  acceptance: string;
  role: string;
  priority: number;
  dependsOn: string[];
  state: TaskState;
  isolated: boolean;
  createdAt: string;
}

export type BoardTaskInput = Omit<BoardTask, "id" | "conversationId" | "state" | "createdAt"> & { id?: string };

export interface Capability {
  name: string;
  state: "supported" | "unsupported" | "unknown";
}

export interface ProviderInfo {
  id: string;
  version: string;
  auth: "signed_in" | "unknown";
  testedVersion: string;
  capabilities: Capability[];
}

export interface CustomCli {
  id: string;
  name: string;
  command: string;
  args: string[];
  models: string[];
}

export const tools = {
  settingsGet: () => invoke<AppSettings>("settings_get"),
  settingsSet: (settings: AppSettings) => invoke<AppSettings>("settings_set", { settings }),
  cliUpdates: () => invoke<CliUpdate[]>("cli_updates_get"),
  checkCliUpdates: () => invoke<CliUpdate[]>("cli_updates_check"),
  updateCli: (id: string) => invoke<CliUpdate[]>("cli_update_now", { id }),
  contextGet: (projectId: string) => invoke<ProjectContext>("project_context_get", { projectId }),
  contextSet: (projectId: string, context: ProjectContext) =>
    invoke<ProjectContext>("project_context_set", { projectId, context }),
  contextPreview: (projectId: string | null, conversationId: string | null, provider: string) =>
    invoke<ContextSection[]>("context_preview", { projectId, conversationId, provider }),
  setSummary: (conversationId: string, summary: string) =>
    invoke<void>("conversation_set_summary", { conversationId, summary }),
  activityList: (projectId: string | null) => invoke<ActivityEvent[]>("activity_list", { projectId }),
  activityClear: () => invoke<void>("activity_clear"),
  backupExport: (path: string) => invoke<void>("backup_export", { path }),
  backupImport: (path: string) => invoke<void>("backup_import", { path }),
  openDataFolder: () => invoke<void>("open_data_folder"),
  cancelAllRuns: () => invoke<number>("agent_run_cancel_all"),

  gitStage: (id: string, rel: string | null, staged: boolean) =>
    invoke<void>("project_git_stage", { id, rel, staged }),
  gitBranches: (id: string) => invoke<Branches>("project_git_branches", { id }),
  gitSwitch: (id: string, name: string, create: boolean) => invoke<void>("project_git_switch", { id, name, create }),
  gitSync: (id: string, direction: "pull" | "push") => invoke<string>("project_git_sync", { id, direction }),
  searchFiles: (id: string, query: string) => invoke<FileHit[]>("project_search", { id, query }),
  searchMessages: (projectId: string | null, query: string) =>
    invoke<MessageHit[]>("conversation_search", { projectId, query }),
  checks: (id: string) => invoke<CheckCommand[]>("project_checks", { id }),
  checkRun: (id: string, label: string) => invoke<CheckResult>("project_check_run", { id, label }),
  checkStop: (id: string) => invoke<void>("project_check_stop", { id }),
  reveal: (id: string, rel: string) => invoke<void>("project_reveal", { id, rel }),
  fullPath: (id: string, rel: string) => invoke<string>("project_full_path", { id, rel }),
  image: (id: string, rel: string) => invoke<string>("project_image", { id, rel }),
  writeFile: (id: string, rel: string, content: string) =>
    invoke<FilePreview>("project_write_file", { id, rel, content }),

  taskList: (projectId: string) => invoke<BoardTask[]>("task_list", { projectId }),
  taskSave: (input: BoardTaskInput) => invoke<BoardTask>("task_save", { input }),
  taskSetState: (id: string, state: TaskState, conversationId?: string) =>
    invoke<BoardTask>("task_set_state", { id, state, conversationId: conversationId ?? null }),
  taskRemove: (id: string) => invoke<void>("task_remove", { id }),
  taskReview: (conversationId: string, provider: string, model: string) =>
    invoke<Conversation>("task_review", { conversationId, provider, model }),

  providerInfo: () => invoke<ProviderInfo[]>("provider_info"),
  customList: () => invoke<CustomCli[]>("custom_cli_list"),
  customSave: (input: CustomCli) => invoke<CustomCli[]>("custom_cli_save", { input }),
  customRemove: (id: string) => invoke<CustomCli[]>("custom_cli_remove", { id }),
  skillExport: (id: string, path: string, asFolder = false) =>
    invoke<string>("skill_export", { id, path, asFolder }),
  skillPreview: (id: string, provider: string, projectId: string | null) =>
    invoke<{ delivery: string; text: string }>("skill_preview", { id, provider, projectId }),
};
