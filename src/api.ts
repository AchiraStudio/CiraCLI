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

export interface FilePreview {
  relPath: string;
  content: string;
  sizeBytes: number;
  truncated: boolean;
}

export interface ProjectStats {
  fileCount: number;
  dirCount: number;
  gitBranch: string | null;
  totalBytes: number;
}

export interface GitChangeItem {
  relPath: string;
  status: "created" | "modified" | "deleted" | string;
}

export interface Conversation {
  id: string;
  projectId: string | null;
  title: string;
  provider: string;
  model: string;
  mode: string;
  contextLimit: number;
  createdAt: string;
  updatedAt: string;
  messageCount: number;
  totalTokens: number;
  archived: boolean;
}

export interface ChatMessage {
  id: string;
  conversationId: string;
  role: "user" | "assistant" | "system" | string;
  content: string;
  provider: string;
  model: string;
  inputTokens: number;
  outputTokens: number;
  costUsd: number;
  createdAt: string;
}

export interface TrackedFile {
  id: string;
  conversationId: string;
  projectId: string | null;
  relPath: string;
  action: "created" | "modified" | "referenced" | string;
  sizeBytes: number;
  createdAt: string;
}

export interface ConversationDetail {
  conversation: Conversation;
  messages: ChatMessage[];
  files: TrackedFile[];
}

export interface ContextBreakdown {
  usedTokens: number;
  limitTokens: number;
  systemTokens: number;
  historyTokens: number;
  mcpTokens: number;
  filesTokens: number;
}

export interface WorkspaceStats {
  totalConversations: number;
  totalMessages: number;
  totalInputTokens: number;
  totalOutputTokens: number;
  totalCostUsd: number;
  trackedFilesCount: number;
  activeMcpCount: number;
  context: ContextBreakdown;
}

export interface McpServer {
  id: string;
  name: string;
  transport: "stdio" | "http" | "sse" | string;
  command: string;
  args: string[];
  url: string;
  env: Record<string, string>;
  enabled: boolean;
  targets: string[];
  sourceCli: string;
  description: string;
  toolsCount: number;
  createdAt: string;
  updatedAt: string;
}

export interface McpUpsertInput {
  id?: string;
  name: string;
  transport: string;
  command?: string;
  args?: string[];
  url?: string;
  env?: Record<string, string>;
  enabled?: boolean;
  targets?: string[];
  sourceCli?: string;
  description?: string;
  toolsCount?: number;
}

export interface DiscoveredMcp {
  name: string;
  transport: string;
  command: string;
  args: string[];
  url: string;
  envKeys: string[];
  sourceCli: string;
  sourcePath: string;
}

export interface SyncReportItem {
  target: string;
  path: string;
  serverCount: number;
}

export interface ModelOption {
  id: string;
  label: string;
  family: string;
  effort: string | null;
  contextLimit: number;
}

export interface ProviderStatus {
  id: string;
  name: string;
  binary: string;
  installed: boolean;
  path: string | null;
  defaultModel: string;
  models: ModelOption[];
  contextLimit: number;
  mcpFormat: string;
  supportsEffort: boolean;
}

export interface QuotaUsageItem {
  group: string;
  window: string;
  remainingPct: number;
  resetsAt: string | null;
}

export interface AgentChunkEvent {
  conversationId: string;
  chunk: string;
}

export interface PromptTurnResult {
  userMessage: ChatMessage;
  assistantMessage: ChatMessage;
  detectedFiles: string[];
  cancelled: boolean;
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
  projectReadFile: (id: string, rel: string) =>
    invoke<FilePreview>("project_read_file", { id, rel }),
  projectStats: (id: string) => invoke<ProjectStats>("project_stats", { id }),
  projectGitStatus: (id: string) => invoke<GitChangeItem[]>("project_git_status", { id }),

  conversationList: (projectId: string | null) =>
    invoke<Conversation[]>("conversation_list", { projectId }),
  conversationCreate: (params: {
    projectId: string | null;
    title?: string;
    provider: string;
    model: string;
    mode: string;
    contextLimit?: number;
  }) => invoke<Conversation>("conversation_create", params),
  conversationGet: (id: string) => invoke<ConversationDetail>("conversation_get", { id }),
  conversationUpdate: (
    id: string,
    patch: Partial<Pick<Conversation, "title" | "provider" | "model" | "mode" | "contextLimit" | "archived">>,
  ) => invoke<Conversation>("conversation_update", { id, patch }),
  conversationDelete: (id: string) => invoke<void>("conversation_delete", { id }),
  conversationTrackFile: (params: {
    conversationId: string;
    projectId: string | null;
    relPath: string;
    action: string;
    sizeBytes?: number;
  }) => invoke<TrackedFile>("conversation_track_file", params),
  conversationListFiles: (projectId: string | null, conversationId: string | null) =>
    invoke<TrackedFile[]>("conversation_list_files", { projectId, conversationId }),
  workspaceStats: (projectId: string | null, conversationId: string | null) =>
    invoke<WorkspaceStats>("workspace_stats", { projectId, conversationId }),

  mcpList: () => invoke<McpServer[]>("mcp_list"),
  mcpUpsert: (input: McpUpsertInput) => invoke<McpServer>("mcp_upsert", { input }),
  mcpSetEnabled: (id: string, enabled: boolean) =>
    invoke<McpServer>("mcp_set_enabled", { id, enabled }),
  mcpSetTargets: (id: string, targets: string[]) =>
    invoke<McpServer>("mcp_set_targets", { id, targets }),
  mcpRemove: (id: string) => invoke<void>("mcp_remove", { id }),
  mcpDiscover: (projectId: string | null) =>
    invoke<DiscoveredMcp[]>("mcp_discover", { projectId }),
  mcpImport: (items: DiscoveredMcp[]) => invoke<McpServer[]>("mcp_import", { items }),
  mcpSyncToClis: (scope: "project" | "global", projectId: string | null, targets: string[]) =>
    invoke<SyncReportItem[]>("mcp_sync_to_clis", { scope, projectId, targets }),
  mcpLaunchConfigs: () => invoke<SyncReportItem[]>("mcp_launch_configs"),

  providerDetect: () => invoke<ProviderStatus[]>("provider_detect"),
  providerUsage: () => invoke<QuotaUsageItem[]>("provider_usage"),
  agentSendPrompt: (params: {
    conversationId: string;
    prompt: string;
    provider: string;
    model: string;
    executionMode?: string;
  }) => invoke<PromptTurnResult>("agent_send_prompt", params),
  agentRunCancel: (conversationId: string) =>
    invoke<boolean>("agent_run_cancel", { conversationId }),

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
