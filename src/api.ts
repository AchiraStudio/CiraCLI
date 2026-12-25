import type { CiraCodeStatus } from "./ide";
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
  /** Set for pictures, which have no text to show. */
  image?: string;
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
  /** Already in the index, so a commit would take it. */
  staged: boolean;
}

export interface GitCheckpoint {
  refName: string;
  label: string;
  commit: string;
  createdAt: string;
}

export interface ProjectKnowledge {
  id: string;
  projectId: string;
  kind: "architecture" | "decision" | "convention" | "note" | string;
  title: string;
  content: string;
  pinned: boolean;
  createdAt: string;
  updatedAt: string;
}

export interface ProjectKnowledgeInput {
  id?: string;
  projectId: string;
  kind?: string;
  title: string;
  content: string;
  pinned?: boolean;
}

export interface AgentRun {
  id: string;
  conversationId: string;
  projectId: string | null;
  provider: string;
  model: string;
  mode: string;
  promptPreview: string;
  status: "running" | "completed" | "failed" | "cancelled" | "interrupted" | string;
  startedAt: string;
  finishedAt: string | null;
  inputTokens: number;
  outputTokens: number;
  costUsd: number;
  filesChanged: string[];
  errorMessage: string;
}

/** What a run has shown so far. */
export interface LiveSnapshot {
  parts: Part[];
  attachments: Attachment[];
  usage: Usage | null;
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
  summary: string;
  summaryUpto: string;
  role: string;
  workdir: string;
}

export interface Attachment {
  path: string;
  name: string;
  kind: string;
  size: number;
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
  /** The part of the input read from the provider's cache. */
  cachedTokens?: number;
  /** The provider reported no usage, so the counts are estimates. */
  usageEstimated?: boolean;
  costUsd: number;
  createdAt: string;
  attachments?: Attachment[];
  /** Text and tool steps in order; empty when the reply is text alone. */
  parts?: Part[];
}

export interface Step {
  id: string;
  tool: string;
  kind: string;
  title: string;
  detail: string;
  path: string;
  output: string;
  added: number;
  removed: number;
  done: boolean;
  failed: boolean;
  images?: string[];
}

export type Part = { type: "text"; text: string } | ({ type: "step" } & Step);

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

export interface ContextSourceItem {
  label: string;
  kind: string;
  tokens: number;
  detail: string;
}

export interface ContextBreakdown {
  usedTokens: number;
  limitTokens: number;
  systemTokens: number;
  knowledgeTokens: number;
  skillsTokens: number;
  historyTokens: number;
  mcpTokens: number;
  filesTokens: number;
  reportedInputTokens: number;
  isEstimated: boolean;
  sources: ContextSourceItem[];
}

export interface ProviderUsageStat {
  provider: string;
  messages: number;
  inputTokens: number;
  outputTokens: number;
  costUsd: number;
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
  byProvider?: ProviderUsageStat[];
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
  blockedTools: string[];
  lastCheck: McpCheck | null;
  createdAt: string;
  updatedAt: string;
}

export interface McpCheck {
  ok: boolean;
  serverInfo: string;
  tools: { name: string; description: string }[];
  resources: string[];
  error: string;
  log: string;
  checkedAt: string;
  lastOkAt: string | null;
  elapsedMs: number;
}

export interface ApiEndpoint {
  id: string;
  name: string;
  kind: "openai" | "anthropic" | string;
  baseUrl: string;
  models: string[];
  hasKey: boolean;
  options: EndpointOptions;
  headerNames: string[];
}

export interface EndpointOptions {
  maxTokens: number | null;
  temperature: number | null;
  effort: string | null;
  timeoutSecs: number | null;
}

export interface TaskDiff {
  files: string[];
  patch: string;
  truncated: boolean;
}

export interface ProjectGraph {
  files: {
    path: string;
    language: string;
    lines: number;
    symbols: { name: string; kind: string; line: number }[];
    notes: { tag: string; text: string; line: number }[];
    community: number;
    degree: number;
  }[];
  edges: { from: number; to: number; kind: string; confidence: string }[];
  communities: { id: number; name: string; size: number; files: number[] }[];
  hubs: number[];
  godSymbols: { name: string; file: number; referencedBy: number }[];
  surprises: number[];
  truncated: boolean;
  builtAt: string;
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

export interface McpSyncPreviewItem {
  target: string;
  path: string;
  fileExists: boolean;
  serversToWrite: string[];
  conflicts: string[];
  note: string;
}

export interface Skill {
  id: string;
  name: string;
  description: string;
  instructions: string;
  tags: string[];
  category: string;
  version: string;
  scope: "global" | "project" | string;
  projectId: string | null;
  sourceCli: string;
  sourcePath: string;
  enabled: boolean;
  targets: string[];
  supportingFiles: string[];
  createdAt: string;
  updatedAt: string;
}

export interface SkillFileContent {
  relPath: string;
  content: string;
  sizeBytes: number;
  isBinary: boolean;
}

export interface SkillUpsertInput {
  id?: string;
  name: string;
  description?: string;
  instructions?: string;
  tags?: string[];
  category?: string;
  version?: string;
  scope?: string;
  projectId?: string | null;
  sourceCli?: string;
  sourcePath?: string;
  enabled?: boolean;
  targets?: string[];
}

export interface SkillDirectory {
  id: string;
  path: string;
  label: string;
  scope: "global" | "project" | string;
  projectId: string | null;
  enabled: boolean;
  createdAt: string;
}

export interface DiscoveredSkill {
  name: string;
  description: string;
  instructions: string;
  tags: string[];
  category: string;
  version: string;
  sourceCli: string;
  sourcePath: string;
  supportingFiles?: string[];
}

export interface SkillSyncReportItem {
  target: string;
  path: string;
  skillCount: number;
  supportingFileCount: number;
}

export interface SkillSyncPreviewItem {
  target: string;
  path: string;
  skillNames: string[];
  existingCount: number;
  supportingFileCount: number;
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
  provider: string;
  group: string;
  window: string;
  remainingPct: number;
  resetsAt: string | null;
}

export interface AgentChunkEvent {
  conversationId: string;
  chunk: string;
}

export interface AgentActivityEvent {
  conversationId: string;
  step: Step;
}

export interface AgentMediaEvent {
  conversationId: string;
  attachment: Attachment;
}

/** What a running reply has used. `input` includes `cached`; an input of 0 is unknown. */
export interface Usage {
  input: number;
  cached: number;
  output: number;
  reasoning: number;
  costUsd: number | null;
  source: "reported" | "estimated" | "final";
}

export interface AgentUsageEvent {
  conversationId: string;
  usage: Usage;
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
  projectGitDiff: (id: string, rel?: string | null) =>
    invoke<string>("project_git_diff", { id, rel: rel ?? null }),
  projectGitCommit: (id: string, message: string) =>
    invoke<string>("project_git_commit", { id, message }),
  projectGitCheckpointList: (id: string) =>
    invoke<GitCheckpoint[]>("project_git_checkpoint_list", { id }),
  projectGitCheckpointCreate: (id: string, label: string) =>
    invoke<GitCheckpoint>("project_git_checkpoint_create", { id, label }),
  projectGitCheckpointRestore: (id: string, refName: string) =>
    invoke<string>("project_git_checkpoint_restore", { id, refName }),
  projectGitDiscardFile: (id: string, rel: string) =>
    invoke<void>("project_git_discard_file", { id, rel }),
  projectKnowledgeList: (projectId: string) =>
    invoke<ProjectKnowledge[]>("project_knowledge_list", { projectId }),
  projectKnowledgeUpsert: (input: ProjectKnowledgeInput) =>
    invoke<ProjectKnowledge>("project_knowledge_upsert", { input }),
  projectKnowledgeRemove: (id: string) =>
    invoke<void>("project_knowledge_remove", { id }),

  conversationFork: (conversationId: string, messageId?: string) =>
    invoke<Conversation>("conversation_fork", { conversationId, messageId: messageId ?? null }),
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
  conversationDeleteMessage: (id: string) => invoke<void>("conversation_delete_message", { id }),
  conversationTruncateFrom: (conversationId: string, messageId: string, keepAttachments?: boolean) =>
    invoke<void>("conversation_truncate_from", {
      conversationId,
      messageId,
      keepAttachments: keepAttachments ?? false,
    }),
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
  mcpDiscover: (projectId: string | null, askClis = false) =>
    invoke<DiscoveredMcp[]>("mcp_discover", { projectId, askClis }),
  mcpCheck: (id: string, projectId: string | null) => invoke<McpServer>("mcp_check", { id, projectId }),
  mcpSetBlockedTools: (id: string, tools: string[]) =>
    invoke<McpServer>("mcp_set_blocked_tools", { id, tools }),

  conversationCompact: (conversationId: string, provider: string, model: string) =>
    invoke<boolean>("conversation_compact", { conversationId, provider, model }),

  taskCreate: (params: {
    includeUncommitted?: boolean;
    projectId: string;
    title: string;
    role: string;
    isolated: boolean;
    provider: string;
    model: string;
  }) => invoke<Conversation>("task_create", params),
  taskDiff: (conversationId: string) => invoke<TaskDiff>("task_diff", { conversationId }),
  taskApply: (conversationId: string) => invoke<number>("task_apply", { conversationId }),
  taskDiscard: (conversationId: string) => invoke<void>("task_discard", { conversationId }),

  apiEndpointList: () => invoke<ApiEndpoint[]>("api_endpoint_list"),
  apiEndpointSave: (input: {
    id?: string;
    name: string;
    kind: string;
    baseUrl: string;
    models: string[];
    apiKey?: string;
    options?: EndpointOptions;
    /** Left out keeps the stored headers; an empty object removes them. */
    headers?: Record<string, string>;
  }) => invoke<ApiEndpoint[]>("api_endpoint_save", { input }),
  apiEndpointRemove: (id: string) => invoke<ApiEndpoint[]>("api_endpoint_remove", { id }),
  apiEndpointModels: (id: string) => invoke<string[]>("api_endpoint_models", { id }),

  graphWatch: (projectId: string | null) => invoke<void>("graph_watch", { projectId }),
  graphGet: (projectId: string) => invoke<ProjectGraph | null>("graph_get", { projectId }),
  graphRebuild: () => invoke<void>("graph_rebuild"),
  graphReport: (projectId: string) => invoke<string>("graph_report", { projectId }),
  mcpImport: (items: DiscoveredMcp[]) => invoke<McpServer[]>("mcp_import", { items }),
  mcpSyncPreview: (scope: "project" | "global", projectId: string | null, targets: string[]) =>
    invoke<McpSyncPreviewItem[]>("mcp_sync_preview", { scope, projectId, targets }),
  mcpSyncToClis: (scope: "project" | "global", projectId: string | null, targets: string[]) =>
    invoke<SyncReportItem[]>("mcp_sync_to_clis", { scope, projectId, targets }),
  mcpLaunchConfigs: () => invoke<SyncReportItem[]>("mcp_launch_configs"),

  skillList: (projectId: string | null) => invoke<Skill[]>("skill_list", { projectId }),
  skillUpsert: (input: SkillUpsertInput) => invoke<Skill>("skill_upsert", { input }),
  skillSetEnabled: (id: string, enabled: boolean) =>
    invoke<Skill>("skill_set_enabled", { id, enabled }),
  skillSetTargets: (id: string, targets: string[]) =>
    invoke<Skill>("skill_set_targets", { id, targets }),
  skillRemove: (id: string) => invoke<void>("skill_remove", { id }),
  skillDirList: (projectId: string | null) =>
    invoke<SkillDirectory[]>("skill_dir_list", { projectId }),
  skillDirAdd: (params: {
    path: string;
    label?: string;
    scope?: "global" | "project";
    projectId?: string | null;
  }) => invoke<SkillDirectory>("skill_dir_add", params),
  skillDirRemove: (id: string) => invoke<void>("skill_dir_remove", { id }),
  skillDiscover: (projectId: string | null) =>
    invoke<DiscoveredSkill[]>("skill_discover", { projectId }),
  skillImport: (items: DiscoveredSkill[], scope?: string, projectId?: string | null) =>
    invoke<Skill[]>("skill_import", { items, scope, projectId: projectId ?? null }),
  skillImportPath: (path: string, scope?: string, projectId?: string | null) =>
    invoke<Skill[]>("skill_import_path", { path, scope, projectId: projectId ?? null }),
  skillSyncPreview: (scope: "project" | "global", projectId: string | null, targets: string[]) =>
    invoke<SkillSyncPreviewItem[]>("skill_sync_preview", { scope, projectId, targets }),
  skillSyncToClis: (scope: "project" | "global", projectId: string | null, targets: string[]) =>
    invoke<SkillSyncReportItem[]>("skill_sync_to_clis", { scope, projectId, targets }),
  skillFileRead: (id: string, relPath: string) =>
    invoke<SkillFileContent>("skill_file_read", { id, relPath }),
  skillFileWrite: (id: string, relPath: string, content: string) =>
    invoke<Skill>("skill_file_write", { id, relPath, content }),
  skillFileDelete: (id: string, relPath: string) =>
    invoke<Skill>("skill_file_delete", { id, relPath }),
  skillFilesImport: (id: string, paths: string[], targetDir?: string | null) =>
    invoke<Skill>("skill_files_import", { id, paths, targetDir: targetDir ?? null }),
  skillRefreshSource: (id: string) => invoke<Skill>("skill_refresh_source", { id }),
  skillOpenFolder: (id: string) => invoke<void>("skill_open_folder", { id }),

  providerDetect: (refresh = false) => invoke<ProviderStatus[]>("provider_detect", { refresh }),
  ciracodeStatus: () => invoke<CiraCodeStatus>("ciracode_status"),
  ciracodeCheck: () => invoke<CiraCodeStatus>("ciracode_check"),
  ciracodeInstall: () => invoke<CiraCodeStatus>("ciracode_install"),
  ciracodeOpen: (folder: string | null) => invoke<CiraCodeStatus>("ciracode_open", { folder }),
  ciracodeClose: () => invoke<void>("ciracode_close"),
  ciracodeTell: (theme: string, command?: string) => invoke<void>("ciracode_tell", { theme, command: command ?? null }),
  ciracodeRollback: () => invoke<CiraCodeStatus>("ciracode_rollback"),
  providerUsage: () => invoke<QuotaUsageItem[]>("provider_usage"),
  agentSendPrompt: (params: {
    conversationId: string;
    prompt: string;
    provider: string;
    model: string;
    executionMode?: string;
    attachmentsList?: Attachment[];
    compactAt?: number;
  }) => invoke<PromptTurnResult>("agent_send_prompt", params),
  agentRunList: (projectId: string | null, limit?: number) =>
    invoke<AgentRun[]>("agent_run_list", { projectId, limit }),
  agentRunLive: (conversationId: string) =>
    invoke<LiveSnapshot | null>("agent_run_live", { conversationId }),
  agentRunCancel: (conversationId: string) =>
    invoke<boolean>("agent_run_cancel", { conversationId }),

  attachmentAddPath: (path: string) => invoke<Attachment>("attachment_add_path", { path }),
  attachmentAddData: (name: string, data: string) => invoke<Attachment>("attachment_add_data", { name, data }),
  attachmentAddUrl: (url: string) => invoke<Attachment>("attachment_add_url", { url }),
  attachmentCapture: () => invoke<Attachment | null>("attachment_capture"),
  attachmentPreview: (path: string) => invoke<string>("attachment_preview", { path }),
  attachmentOpen: (path: string) => invoke<void>("attachment_open", { path }),
  attachmentCopy: (path: string) => invoke<void>("attachment_copy", { path }),
  projectCopyFile: (id: string, rel: string) => invoke<void>("project_copy_file", { id, rel }),

  terminalOpen: (projectId: string | null, cols: number, rows: number, cwd?: string) =>
    invoke<TerminalInfo>("terminal_open", { projectId, cwd: cwd ?? null, cols, rows }),
  terminalWrite: (id: string, data: string) => invoke<void>("terminal_write", { id, data }),
  terminalResize: (id: string, cols: number, rows: number) =>
    invoke<void>("terminal_resize", { id, cols, rows }),
  terminalAttach: (id: string, afterSeq: number) =>
    invoke<Attached>("terminal_attach", { id, afterSeq }),
  terminalList: () => invoke<TerminalInfo[]>("terminal_list"),
  terminalClose: (id: string) => invoke<void>("terminal_close", { id }),

  remoteStatus: () => invoke<RemoteStatus>("remote_status"),
  remoteStart: (useTunnel: boolean, allowLan: boolean) =>
    invoke<RemoteStatus>("remote_start", { useTunnel, allowLan }),
  remoteStop: () => invoke<RemoteStatus>("remote_stop"),
  remoteRegenerateToken: () => invoke<RemoteStatus>("remote_regenerate_token"),
  remoteInstallCloudflared: () => invoke<RemoteStatus>("remote_install_cloudflared"),
};

export interface RemoteStatus {
  running: boolean;
  port: number | null;
  token: string;
  localUrl: string | null;
  lanUrl: string | null;
  publicUrl: string | null;
  tunnelStatus: "off" | "starting" | "connected" | "error" | "missing_binary" | string;
  tunnelError: string | null;
  allowLan: boolean;
  useTunnel: boolean;
  cloudflaredInstalled: boolean;
  cloudflaredPath: string | null;
}

export const errorMessage = (e: unknown) => (typeof e === "string" ? e : String(e));
