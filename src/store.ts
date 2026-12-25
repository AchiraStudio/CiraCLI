import { create } from "zustand";
import { useShallow } from "zustand/react/shallow";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import {
  AgentActivityEvent,
  AgentChunkEvent,
  AgentMediaEvent,
  AgentUsageEvent,
  Usage,
  AgentRun,
  api,
  Attachment,
  Part,
  Step,
  ChatMessage,
  Conversation,
  ConversationDetail,
  DiscoveredMcp,
  DiscoveredSkill,
  errorMessage,
  FilePreview,
  GitChangeItem,
  GitCheckpoint,
  McpServer,
  McpUpsertInput,
  Project,
  ProjectGraph,
  ProjectKnowledge,
  ProjectKnowledgeInput,
  ProjectPatch,
  ProjectStats,
  ProviderStatus,
  QuotaUsageItem,
  RemoteStatus,
  Skill,
  SkillDirectory,
  SkillUpsertInput,
  SyncReportItem,
  TrackedFile,
  WorkspaceStats,
} from "./api";

import { modelFor, saveChoice, savedChoices } from "./models";
import { CiraCodeStatus, contextBlock, ContextKey, EditorContext, samePath } from "./ide";
import { isAssistant, isRemote } from "./remote-bridge";
import { checkSchedule, readScheduled, saveScheduled, ScheduledMessage } from "./schedule";
import { tools } from "./tools-api";

export type CenterView = "chat" | "files" | "terminal" | "tasks" | "mcp" | "skills" | "models" | "settings";

/** Only one quiet git poll at a time. */
let gitWatchBusy = false;

function sameChanges(a: GitChangeItem[], b: GitChangeItem[]) {
  return a.length === b.length && a.every((x, i) => x.relPath === b[i].relPath && x.status === b[i].status && x.staged === b[i].staged);
}
export type FilesTab = "review" | "intelligence" | "graph" | "files" | "search" | "checks";

export const DEFAULT_COMPACT_AT = 400_000;
const COMPACT_KEY = "ciracli.compactAt";

function readCompactAt() {
  try {
    const saved = Number(localStorage.getItem(COMPACT_KEY) ?? NaN);
    if (Number.isFinite(saved) && saved >= 0) return saved;
  } catch {}
  return DEFAULT_COMPACT_AT;
}
export type ChatMode = "chat" | "plan" | "auto";
export type ThemeMode = "light" | "dark";
export type AppMode = "chat" | "code";
const MODE_KEY = "ciracli.mode";

function readMode(): AppMode {
  try {
    return localStorage.getItem(MODE_KEY) === "code" ? "code" : "chat";
  } catch {
    return "chat";
  }
}
export type PaletteMode = "all" | "workspace";

export interface LiveRunState {
  conversationId: string;
  provider: string;
  model: string;
  startedAt: number;
  /** What has arrived so far, text and steps in order. */
  streamingParts: Part[];
  streamingActivity: string | null;
  streamingAttachments: Attachment[];
  usage?: Usage;
  /** Sent from somewhere else; this window only follows it. */
  external?: boolean;
}

export interface QueuedMessage {
  id: string;
  conversationId: string;
  prompt: string;
  attachments: Attachment[];
  provider: string;
  model: string;
  mode: ChatMode;
  createdAt: number;
}

const QUEUE_KEY = "ciracli.queues";

/** Messages still waiting when the window was last closed or reloaded. */
function readQueues(): Record<string, QueuedMessage[]> {
  try {
    const saved = JSON.parse(localStorage.getItem(QUEUE_KEY) ?? "{}") as Record<string, QueuedMessage[]>;
    return Object.fromEntries(Object.entries(saved).filter(([, q]) => Array.isArray(q) && q.length > 0));
  } catch {
    return {};
  }
}
const savedQueues = readQueues();

const CONTEXT_KEY = "ciracli.context";
const GENERAL = "general";

function remember(key: string, value: string) {
  try {
    localStorage.setItem(key, value);
  } catch {}
}

const asMode = (mode: string): ChatMode =>
  (["chat", "plan", "auto"].includes(mode) ? mode : "chat") as ChatMode;

function readInitialTheme(): ThemeMode {
  try {
    const saved = localStorage.getItem("ciracli.theme");
    if (saved === "light" || saved === "dark") return saved;
  } catch {}
  return "light";
}

interface State {
  theme: ThemeMode;
  bootstrapping: boolean;
  loadingChats: boolean;
  projects: Project[];
  selectedProjectId: string | null;
  projectStats: ProjectStats | null;
  gitChanges: GitChangeItem[];
  gitCheckpoints: GitCheckpoint[];
  projectKnowledge: ProjectKnowledge[];

  conversations: Conversation[];
  selectedConversationId: string | null;
  messages: ChatMessage[];
  trackedFiles: TrackedFile[];

  providers: ProviderStatus[];
  refreshingProviders: boolean;
  quotaUsage: QuotaUsageItem[];
  activeProvider: string;
  activeModel: string;
  chatMode: ChatMode;

  /** Concurrent in-flight runs keyed by conversationId. */
  activeRuns: Record<string, LiveRunState>;
  /** Queued follow-up messages keyed by conversationId. */
  messageQueues: Record<string, QueuedMessage[]>;
  /** Conversations whose queue paused after a cancelled or failed run. */
  pausedQueues: Record<string, boolean>;
  /** Persisted run history (running + recent). */
  agentRuns: AgentRun[];
  palette: PaletteMode | null;

  mcpServers: McpServer[];
  discoveredMcp: DiscoveredMcp[];
  launchConfigs: SyncReportItem[];
  skills: Skill[];
  skillDirs: SkillDirectory[];
  discoveredSkills: DiscoveredSkill[];
  stats: WorkspaceStats | null;

  centerView: CenterView;
  filesTab: FilesTab;
  reviewFile: string | null;
  leftOpen: boolean;
  rightOpen: boolean;
  modelModalOpen: boolean;
  remoteModalOpen: boolean;
  remoteStatus: RemoteStatus | null;
  previewFile: FilePreview | null;
  error: string | null;
  notice: string | null;

  /** Estimated tokens at which a chat is compacted; 0 switches it off. */
  compactAt: number;
  setCompactAt: (tokens: number) => void;
  compactingId: string | null;
  compactNow: () => Promise<void>;
  graph: ProjectGraph | null;
  checkingMcp: string | null;
  checkMcp: (id: string) => Promise<void>;
  setMcpBlockedTools: (id: string, tools: string[]) => Promise<void>;
  scanMcp: () => Promise<void>;
  newTaskOpen: boolean;
  setNewTaskOpen: (open: boolean) => void;
  startTask: (input: { title: string; prompt: string; role: string; isolated: boolean }) => Promise<void>;
  applyTask: (conversationId: string) => Promise<void>;
  discardTask: (conversationId: string) => Promise<void>;
  reloadProviders: () => Promise<void>;

  bootstrap: () => Promise<void>;
  setTheme: (theme: ThemeMode) => void;
  toggleTheme: () => void;
  refreshProviders: () => Promise<void>;
  refreshGitStatus: () => Promise<void>;
  watchGitStatus: () => Promise<void>;
  refreshCheckpoints: () => Promise<void>;
  createCheckpoint: (label: string) => Promise<void>;
  restoreCheckpoint: (refName: string) => Promise<void>;
  discardGitFile: (relPath: string) => Promise<void>;
  refreshKnowledge: () => Promise<void>;
  upsertKnowledge: (input: ProjectKnowledgeInput) => Promise<void>;
  removeKnowledge: (id: string) => Promise<void>;
  refreshRuns: () => Promise<void>;
  /** Reloads live runs and the open chat. */
  resync: () => Promise<void>;
  clearError: () => void;
  showError: (msg: string) => void;
  clearNotice: () => void;
  setCenterView: (v: CenterView) => void;
  setFilesTab: (tab: FilesTab) => void;
  setReviewFile: (rel: string | null) => void;
  openChangeReview: (rel?: string | null) => void;
  openProjectIntelligence: () => void;
  toggleLeft: () => void;
  toggleRight: () => void;
  setLeftOpen: (open: boolean) => void;
  setRightOpen: (open: boolean) => void;
  setModelModalOpen: (open: boolean) => void;
  setRemoteModalOpen: (open: boolean) => void;
  refreshRemoteStatus: () => Promise<void>;
  setProviderAndModel: (providerId: string, modelId: string) => Promise<void>;
  setChatMode: (mode: ChatMode) => void;

  registerProject: (path: string) => Promise<void>;
  selectProject: (id: string | null) => Promise<void>;
  updateProject: (id: string, patch: ProjectPatch) => Promise<void>;
  removeProject: (id: string) => Promise<void>;

  openFolder: () => Promise<void>;
  /** Which of the two ways of working was last chosen; restored at the next start. */
  mode: AppMode;
  ciracode: CiraCodeStatus | null;
  /** Installs CiraCode if need be, then opens it on the current project. */
  switchMode: (mode: AppMode) => Promise<void>;
  ciracodeAction: (action: "check" | "install" | "close" | "rollback") => Promise<void>;
  /** How tall the editor's title bar is, once it has made room for CiraCLI's controls; 0 until then. */
  editorBar: number;
  /** How far down the editor's title bar starts. */
  editorTop: number;
  /** Whether the editor's title bar is light or dark, whatever theme it wears. */
  editorTone: "light" | "dark" | null;
  editorContext: EditorContext | null;
  contextOff: ContextKey[];
  toggleContext: (key: ContextKey) => void;
  setPalette: (palette: PaletteMode | null) => void;
  archiveConversation: (id: string, archived: boolean) => Promise<void>;
  newChat: () => void;
  selectConversation: (id: string) => Promise<void>;
  jumpToRunConversation: (run: AgentRun) => Promise<void>;
  renameConversation: (id: string, title: string) => Promise<void>;
  deleteConversation: (id: string) => Promise<void>;
  deleteMessage: (messageId: string) => Promise<void>;
  /** Copies this chat, up to `messageId`, into a new one and opens it. */
  forkChat: (messageId?: string) => Promise<void>;
  /** Sends the request of a failed or stopped run again. */
  retryRun: (run: AgentRun) => Promise<void>;
  retryMessage: (messageId: string) => Promise<void>;
  regenerateMessage: (messageId: string) => Promise<void>;
  sendPrompt: (
    prompt: string,
    attachments?: Attachment[],
    /** Sends to another chat without switching to it, as that chat's agent. */
    options?: { conversationId?: string; provider?: string; model?: string; mode?: ChatMode },
  ) => Promise<{ ok: boolean; conversationId: string | null; reply?: string; cancelled?: boolean }>;
  enqueueMessage: (prompt: string, attachments?: Attachment[], conversationId?: string) => void;
  editQueuedMessage: (conversationId: string, id: string, prompt: string) => void;
  removeQueuedMessage: (conversationId: string, id: string) => void;
  clearQueuedMessages: (conversationId: string) => void;
  dispatchNextQueued: (conversationId: string) => Promise<void>;
  scheduled: ScheduledMessage[];
  scheduleMessage: (prompt: string, attachments: Attachment[], at: number) => Promise<boolean>;
  updateScheduled: (id: string, patch: Partial<ScheduledMessage>) => void;
  removeScheduled: (id: string) => void;
  sendScheduled: (id: string) => Promise<void>;
  cancelRun: (conversationId?: string) => Promise<void>;
  trackFile: (relPath: string, action?: string) => Promise<void>;
  openFilePreview: (relPath: string) => Promise<void>;
  closeFilePreview: () => void;

  refreshMcp: () => Promise<void>;
  upsertMcp: (input: McpUpsertInput) => Promise<void>;
  toggleMcp: (id: string, enabled: boolean) => Promise<void>;
  setMcpTargets: (id: string, targets: string[]) => Promise<void>;
  removeMcp: (id: string) => Promise<void>;
  importDiscoveredMcp: (items: DiscoveredMcp[]) => Promise<void>;
  syncMcpToClis: (scope: "project" | "global", targets: string[]) => Promise<void>;

  refreshSkills: () => Promise<void>;
  upsertSkill: (input: SkillUpsertInput) => Promise<void>;
  toggleSkill: (id: string, enabled: boolean) => Promise<void>;
  setSkillTargets: (id: string, targets: string[]) => Promise<void>;
  removeSkill: (id: string) => Promise<void>;
  importDiscoveredSkills: (items: DiscoveredSkill[], scope?: "global" | "project") => Promise<void>;
  importSkillFromPath: (path: string, scope?: "global" | "project") => Promise<void>;
  addSkillDir: (path: string, label?: string, scope?: "global" | "project") => Promise<void>;
  removeSkillDir: (id: string) => Promise<void>;
  syncSkillsToClis: (scope: "project" | "global", targets: string[]) => Promise<void>;
  replaceSkill: (skill: Skill, notice?: string) => void;
}

let listening = false;

/** Subscribe to just these fields, so streaming text does not redraw everything. */
export function usePick<K extends keyof State>(...keys: K[]): Pick<State, K> {
  return useStore(
    useShallow((s) => {
      const picked = {} as Pick<State, K>;
      for (const key of keys) picked[key] = s[key];
      return picked;
    }),
  );
}

function addText(parts: Part[], chunk: string): Part[] {
  const last = parts[parts.length - 1];
  return last?.type === "text"
    ? [...parts.slice(0, -1), { type: "text", text: last.text + chunk }]
    : [...parts, { type: "text", text: chunk }];
}

/** Adds a step, or updates the one with the same id. */
function putStep(parts: Part[], step: Step): Part[] {
  const at = parts.findIndex((p) => p.type === "step" && p.id === step.id);
  const part: Part = { ...step, type: "step" };
  return at < 0 ? [...parts, part] : parts.map((p, i) => (i === at ? part : p));
}

const LAYOUT_KEY = "ciracli.layout";

/** Where the desktop window was left: sidebars, view and open chat. */
interface Layout {
  leftOpen?: boolean;
  rightOpen?: boolean;
  view?: CenterView;
  conversation?: string | null;
}

function readLayout(): Layout {
  try {
    return isRemote ? {} : (JSON.parse(localStorage.getItem(LAYOUT_KEY) ?? "{}") as Layout);
  } catch {
    return {};
  }
}
const savedLayout = readLayout();

/** Keeps the sidebar chat on the folder, file and selection open in CiraCode. */
function followEditor() {
  let folder = "";
  window.addEventListener("message", (event) => {
    if (event.source !== window.parent || !/^http:\/\/[a-z0-9]+\.localhost(:\d+)?$/.test(event.origin)) return;
    if (event.data?.type !== "ciracli:context") return;
    const context = event.data.context as EditorContext;
    useStore.setState({ editorContext: context });
    const { theme } = event.data;
    if ((theme === "light" || theme === "dark") && theme !== useStore.getState().theme) useStore.getState().setTheme(theme);
    if (event.data.focus) document.querySelector<HTMLTextAreaElement>(".composer textarea")?.focus();
    if (!context.folder || samePath(context.folder, folder)) return;
    const { projects, selectProject, registerProject, bootstrapping } = useStore.getState();
    // Asked again with the next message if the projects are not loaded yet.
    if (bootstrapping) return;
    folder = context.folder;
    const project = projects.find((p) => samePath(p.root, folder));
    void (project ? selectProject(project.id) : registerProject(folder));
  });
  const ready = () => window.parent.postMessage({ type: "ciracli:ready" }, "*");
  ready();
  // The first answer can arrive before the projects do.
  const settle = setInterval(() => {
    if (useStore.getState().bootstrapping) return;
    clearInterval(settle);
    ready();
  }, 300);
}

let following = false;

export const useStore = create<State>((set, get) => {
  const guard = async (fn: () => Promise<void>) => {
    try {
      await fn();
    } catch (e) {
      set({ error: errorMessage(e) });
    }
  };

  const refreshStatsAndFiles = async () => {
    const { selectedProjectId, selectedConversationId } = get();
    const [stats, trackedFiles] = await Promise.all([
      api.workspaceStats(selectedProjectId, selectedConversationId),
      api.conversationListFiles(selectedProjectId, selectedConversationId),
    ]);
    set({ stats, trackedFiles });
  };

  const openDetail = (detail: ConversationDetail) =>
    set({
      selectedConversationId: detail.conversation.id,
      messages: detail.messages,
      trackedFiles: detail.files,
      activeProvider: detail.conversation.provider,
      activeModel: detail.conversation.model,
      chatMode: asMode(detail.conversation.mode),
    });

  const loadConversations = async (projectId: string | null) => {
    const conversations = await api.conversationList(projectId);
    const currentId = get().selectedConversationId;
    const resume =
      conversations.find((c) => c.id === currentId) ?? conversations.find((c) => !c.archived);
    const detail = resume ? await api.conversationGet(resume.id) : null;
    if (get().selectedProjectId !== projectId) return;
    set({ conversations, loadingChats: false });
    if (detail) openDetail(detail);
    else set({ selectedConversationId: null, messages: [], trackedFiles: [] });
  };

  const createConversation = async () => {
    const { selectedProjectId, activeProvider, activeModel, chatMode, providers } = get();
    const prov = providers.find((p) => p.id === activeProvider);
    const mod = prov?.models.find((m) => m.id === activeModel);
    const conv = await api.conversationCreate({
      projectId: selectedProjectId,
      provider: activeProvider,
      model: activeModel,
      mode: chatMode,
      contextLimit: mod?.contextLimit || prov?.contextLimit || 1_000_000,
    });
    set({
      selectedConversationId: conv.id,
      conversations: [conv, ...get().conversations],
      messages: [],
      trackedFiles: [],
    });
    return conv.id;
  };

  const refreshGraph = (pid: string) =>
    api.graphGet(pid).then((graph) => {
      if (get().selectedProjectId === pid) set({ graph });
    }).catch(() => {});

  const loadProjectSideData = (pid: string | null) => {
    set({ graph: null });
    api.graphWatch(pid).catch(() => {});
    if (pid) refreshGraph(pid);
    api.skillList(pid).then((skills) => {
      if (get().selectedProjectId === pid) set({ skills });
    }).catch(() => {});
    api.skillDirList(pid).then((skillDirs) => {
      if (get().selectedProjectId === pid) set({ skillDirs });
    }).catch(() => {});
    api.mcpDiscover(pid).then((discoveredMcp) => set({ discoveredMcp })).catch(() => {});
    api.skillDiscover(pid).then((discoveredSkills) => set({ discoveredSkills })).catch(() => {});
    api.agentRunList(pid, 25).then((agentRuns) => set({ agentRuns })).catch(() => {});
    if (pid) {
      api.projectKnowledgeList(pid).then((projectKnowledge) => {
        if (get().selectedProjectId === pid) set({ projectKnowledge });
      }).catch(() => {});
      api.projectGitCheckpointList(pid).then((gitCheckpoints) => {
        if (get().selectedProjectId === pid) set({ gitCheckpoints });
      }).catch(() => {});
    } else {
      set({ projectKnowledge: [], gitCheckpoints: [] });
    }
  };

  let lastScheduleCheck = 0;
  const runSchedule = () => {
    const now = Date.now();
    const { scheduled, activeRuns } = get();
    const { missed, due } = checkSchedule(scheduled, now, lastScheduleCheck, (id) => Boolean(activeRuns[id]));
    lastScheduleCheck = now;
    if (missed.size > 0) {
      set({
        scheduled: scheduled.map((m) => (missed.has(m.id) ? { ...m, missed: true } : m)),
        notice: `${missed.size} scheduled ${missed.size === 1 ? "message was" : "messages were"} missed and not sent.`,
      });
    }
    for (const m of due) void get().sendScheduled(m.id);
  };

  /** Streamed text waiting to be drawn, by conversation. */
  const pendingText = new Map<string, string>();

  /** Fills in what a run had already shown before this window started following it. */
  const catchUp = async (id: string) => {
    const live = await api.agentRunLive(id).catch(() => null);
    if (!live) return;
    // The snapshot already holds any text still waiting to be drawn.
    pendingText.delete(id);
    set((s) => {
      const run = s.activeRuns[id];
      if (!run?.external) return s;
      const running = [...live.parts].reverse().find((p) => p.type === "step" && !p.done);
      return {
        activeRuns: {
          ...s.activeRuns,
          [id]: {
            ...run,
            streamingParts: live.parts,
            streamingAttachments: live.attachments,
            streamingActivity: running?.type === "step" ? running.title : null,
            usage: live.usage ?? run.usage,
          },
        },
      };
    });
  };

  /** Mirrors a run this window did not send, so it streams here as well. */
  const followRun = (run: AgentRun) => {
    const id = run.conversationId;
    const live = get().activeRuns[id];
    const going = run.status === "running" || run.status === "queued";
    if (going && !live) {
      const mirrored: LiveRunState = {
        conversationId: id,
        provider: run.provider,
        model: run.model,
        startedAt: Date.parse(run.startedAt) || Date.now(),
        streamingParts: [],
        streamingActivity: null,
        streamingAttachments: [],
        external: true,
      };
      set((s) => ({ activeRuns: { ...s.activeRuns, [id]: mirrored } }));
      void catchUp(id);
      void reloadChat(id);
    } else if (!going && live?.external) {
      set((s) => {
        const activeRuns = { ...s.activeRuns };
        delete activeRuns[id];
        return { activeRuns };
      });
      void reloadChat(id).then(() => {
        if (run.status === "completed") void get().dispatchNextQueued(id);
      });
    }
  };

  const reloadChat = (id: string) =>
    guard(async () => {
      set({ conversations: await api.conversationList(get().selectedProjectId) });
      if (get().selectedConversationId !== id) return;
      const detail = await api.conversationGet(id);
      if (get().selectedConversationId !== id) return;
      set({ messages: detail.messages, trackedFiles: detail.files });
      await refreshStatsAndFiles();
    });

  return {
    theme: readInitialTheme(),
    compactAt: readCompactAt(),
    compactingId: null,
    graph: null,
    checkingMcp: null,
    newTaskOpen: false,
    setNewTaskOpen: (newTaskOpen) => set({ newTaskOpen }),
    setCompactAt: (tokens) => {
      remember(COMPACT_KEY, String(tokens));
      set({ compactAt: tokens });
    },

    compactNow: async () => {
      const { selectedConversationId: cid, activeProvider, activeModel, activeRuns, compactingId } = get();
      if (!cid || activeRuns[cid] || compactingId) return;
      set({ compactingId: cid });
      try {
        const done = await api.conversationCompact(cid, activeProvider, activeModel);
        await loadConversations(get().selectedProjectId);
        await refreshStatsAndFiles();
        set({ notice: done ? "Earlier messages compacted." : "Nothing old enough to compact yet." });
      } catch (e) {
        set({ error: errorMessage(e) });
      } finally {
        set({ compactingId: null });
      }
    },

    checkMcp: async (id) => {
      set({ checkingMcp: id });
      try {
        const updated = await api.mcpCheck(id, get().selectedProjectId);
        set((s) => ({ mcpServers: s.mcpServers.map((m) => (m.id === id ? updated : m)) }));
      } catch (e) {
        set({ error: errorMessage(e) });
      } finally {
        set({ checkingMcp: null });
      }
    },

    setMcpBlockedTools: (id, tools) =>
      guard(async () => {
        const updated = await api.mcpSetBlockedTools(id, tools);
        set((s) => ({ mcpServers: s.mcpServers.map((m) => (m.id === id ? updated : m)) }));
      }),

    scanMcp: () =>
      guard(async () => {
        const discoveredMcp = await api.mcpDiscover(get().selectedProjectId, true);
        set({ discoveredMcp });
        await get().refreshMcp();
      }),

    startTask: (input) =>
      guard(async () => {
        const { selectedProjectId, activeProvider, activeModel } = get();
        if (!selectedProjectId) return;
        const conv = await api.taskCreate({
          projectId: selectedProjectId,
          title: input.title,
          role: input.role,
          isolated: input.isolated,
          provider: activeProvider,
          model: activeModel,
        });
        set({ newTaskOpen: false });
        set({ conversations: await api.conversationList(selectedProjectId) });
        await get().selectConversation(conv.id);
        // Not awaited: the task keeps running while the user does other things.
        void get().sendPrompt(input.prompt);
      }),

    applyTask: (conversationId) =>
      guard(async () => {
        const count = await api.taskApply(conversationId);
        await get().refreshGitStatus();
        set({ notice: `${count} ${count === 1 ? "file" : "files"} brought into the project, uncommitted.` });
        get().openChangeReview(null);
      }),

    discardTask: (conversationId) =>
      guard(async () => {
        await api.taskDiscard(conversationId);
        await loadConversations(get().selectedProjectId);
        set({ notice: "Task workspace removed." });
      }),

    reloadProviders: () =>
      guard(async () => {
        const providers = await api.providerDetect();
        set({ providers });
        if (!providers.some((p) => p.id === get().activeProvider)) {
          const next = providers.find((p) => p.installed);
          set({ activeProvider: next?.id ?? "", activeModel: next ? modelFor(next) : "" });
        }
      }),

    bootstrapping: true,
    loadingChats: false,
    projects: [],
    selectedProjectId: null,
    projectStats: null,
    gitChanges: [],
    gitCheckpoints: [],
    projectKnowledge: [],
    conversations: [],
    selectedConversationId: null,
    messages: [],
    trackedFiles: [],
    providers: [],
    refreshingProviders: false,
    quotaUsage: [],
    activeProvider: "",
    activeModel: "",
    chatMode: "chat",
    activeRuns: {},
    messageQueues: savedQueues,
    // Restored messages wait for the user: opening the app never starts an agent.
    pausedQueues: Object.fromEntries(Object.keys(savedQueues).map((id) => [id, true])),
    agentRuns: [],
    palette: null,
    mcpServers: [],
    discoveredMcp: [],
    launchConfigs: [],
    skills: [],
    skillDirs: [],
    discoveredSkills: [],
    stats: null,
    centerView: savedLayout.view ?? "chat",
    filesTab: "review",
    reviewFile: null,
    leftOpen: savedLayout.leftOpen ?? true,
    rightOpen: savedLayout.rightOpen ?? true,
    modelModalOpen: false,
    remoteModalOpen: false,
    remoteStatus: null,
    previewFile: null,
    error: null,
    notice: null,

    clearError: () => set({ error: null }),
    showError: (error) => set({ error }),
    clearNotice: () => set({ notice: null }),
    setTheme: (theme) => {
      remember("ciracli.theme", theme);
      const apply = () => {
        document.documentElement.dataset.theme = theme;
        set({ theme });
      };
      const reduce = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
      if (!reduce && "startViewTransition" in document) document.startViewTransition(apply);
      else apply();
    },
    toggleTheme: () => get().setTheme(get().theme === "light" ? "dark" : "light"),
    setPalette: (palette) => set({ palette }),
    setCenterView: (centerView) => {
      // These views belong to Chat, so asking for one while in Code goes there.
      if (get().mode === "code") remember(MODE_KEY, "chat");
      set({ centerView, mode: "chat" });
    },
    setFilesTab: (filesTab) => set({ filesTab }),
    setReviewFile: (reviewFile) => set({ reviewFile }),
    openChangeReview: (rel = null) => {
      if (isAssistant) return void window.parent.postMessage({ type: "ciracli:openChanges", path: rel }, "*");
      set({ centerView: "files", filesTab: "review", reviewFile: rel });
    },
    openProjectIntelligence: () =>
      set({ centerView: "files", filesTab: "intelligence" }),
    toggleLeft: () => set((s) => ({ leftOpen: !s.leftOpen })),
    toggleRight: () => set((s) => ({ rightOpen: !s.rightOpen })),
    setLeftOpen: (leftOpen) => set({ leftOpen }),
    setRightOpen: (rightOpen) => set({ rightOpen }),
    setModelModalOpen: (modelModalOpen) => set({ modelModalOpen }),
    setRemoteModalOpen: (remoteModalOpen) => set({ remoteModalOpen }),
    refreshRemoteStatus: async () => {
      const remoteStatus = await api.remoteStatus().catch(() => null);
      if (remoteStatus) set({ remoteStatus });
    },
    closeFilePreview: () => set({ previewFile: null }),
    setChatMode: (chatMode) => set({ chatMode }),

    setProviderAndModel: async (providerId, modelId) => {
      const prov = get().providers.find((p) => p.id === providerId);
      const mod = prov?.models.find((m) => m.id === modelId);
      const limit = mod?.contextLimit || prov?.contextLimit || 1_000_000;
      set({ activeProvider: providerId, activeModel: modelId });
      saveChoice(providerId, modelId);
      // Keep the sidebar's badge for this chat in step.
      set((s) => ({
        conversations: s.conversations.map((c) =>
          c.id === s.selectedConversationId ? { ...c, provider: providerId, model: modelId } : c,
        ),
      }));
      const cid = get().selectedConversationId;
      if (cid) {
        await api
          .conversationUpdate(cid, { provider: providerId, model: modelId, contextLimit: limit })
          .catch(() => {});
        await refreshStatsAndFiles();
      }
    },

    refreshProviders: async () => {
      set({ refreshingProviders: true });
      try {
        const [providers, quotaUsage] = await Promise.all([
          api.providerDetect(true),
          api.providerUsage(),
        ]);
        set({ providers, quotaUsage });
      } catch (e) {
        set({ error: errorMessage(e) });
      } finally {
        set({ refreshingProviders: false });
      }
    },

    refreshGitStatus: () =>
      guard(async () => {
        const pid = get().selectedProjectId;
        if (!pid) {
          set({ gitChanges: [] });
          return;
        }
        const gitChanges = await api.projectGitStatus(pid);
        set({ gitChanges });
      }),

    // Keeps the Changes list current while a git project is open. Quiet: a failed
    // poll is retried on the next tick, and nothing re-renders unless the list changed.
    watchGitStatus: async () => {
      const pid = get().selectedProjectId;
      if (!pid || gitWatchBusy) return;
      gitWatchBusy = true;
      try {
        const next = await api.projectGitStatus(pid);
        const current = get();
        if (current.selectedProjectId === pid && !sameChanges(current.gitChanges, next)) {
          set({ gitChanges: next });
        }
      } catch {
        // Picked up by the next poll.
      } finally {
        gitWatchBusy = false;
      }
    },

    refreshCheckpoints: () =>
      guard(async () => {
        const pid = get().selectedProjectId;
        if (!pid) {
          set({ gitCheckpoints: [] });
          return;
        }
        const gitCheckpoints = await api.projectGitCheckpointList(pid);
        set({ gitCheckpoints });
      }),

    createCheckpoint: (label) =>
      guard(async () => {
        const pid = get().selectedProjectId;
        if (!pid) return;
        const cp = await api.projectGitCheckpointCreate(pid, label);
        await get().refreshCheckpoints();
        set({ notice: `Checkpoint "${cp.label}" saved (${cp.commit}).` });
      }),

    restoreCheckpoint: (refName) =>
      guard(async () => {
        const pid = get().selectedProjectId;
        if (!pid) return;
        await api.projectGitCheckpointRestore(pid, refName);
        await Promise.all([get().refreshGitStatus(), get().refreshCheckpoints()]);
        set({ notice: "Restored working tree files from checkpoint." });
      }),

    discardGitFile: (relPath) =>
      guard(async () => {
        const pid = get().selectedProjectId;
        if (!pid) return;
        await api.projectGitDiscardFile(pid, relPath);
        await get().refreshGitStatus();
        set({ notice: `Reverted ${relPath}.` });
      }),

    refreshKnowledge: () =>
      guard(async () => {
        const pid = get().selectedProjectId;
        if (!pid) {
          set({ projectKnowledge: [] });
          return;
        }
        const projectKnowledge = await api.projectKnowledgeList(pid);
        set({ projectKnowledge });
        await refreshStatsAndFiles();
      }),

    upsertKnowledge: (input) =>
      guard(async () => {
        await api.projectKnowledgeUpsert(input);
        await get().refreshKnowledge();
        set({ notice: `Saved "${input.title}" to Project Intelligence.` });
      }),

    removeKnowledge: (id) =>
      guard(async () => {
        await api.projectKnowledgeRemove(id);
        await get().refreshKnowledge();
      }),

    refreshRuns: () =>
      guard(async () => {
        const agentRuns = await api.agentRunList(get().selectedProjectId, 25);
        set({ agentRuns });
      }),

    resync: () =>
      guard(async () => {
        const runs = await api.agentRunList(get().selectedProjectId, 25);
        set({ agentRuns: runs });
        // A mirrored run that ended while we were away is dropped first.
        const going = new Set(
          runs.filter((r) => r.status === "running" || r.status === "queued").map((r) => r.conversationId),
        );
        set((s) => ({
          activeRuns: Object.fromEntries(
            Object.entries(s.activeRuns).filter(([id, r]) => !r.external || going.has(id)),
          ),
        }));
        runs.forEach(followRun);
        const current = get().selectedConversationId;
        if (current) await reloadChat(current);
      }),

    bootstrap: () =>
      guard(async () => {
        if (!listening) {
          listening = true;
          let flushQueued = false;
          const flush = () => {
            flushQueued = false;
            set((s) => {
              const activeRuns = { ...s.activeRuns };
              for (const [id, chunk] of pendingText) {
                const run = activeRuns[id];
                if (run) activeRuns[id] = { ...run, streamingParts: addText(run.streamingParts, chunk), streamingActivity: null };
              }
              pendingText.clear();
              return { activeRuns };
            });
          };
          await listen<AgentChunkEvent>("agent:chunk", ({ payload }) => {
            const id = payload.conversationId;
            pendingText.set(id, (pendingText.get(id) ?? "") + payload.chunk);
            if (!flushQueued) {
              flushQueued = true;
              // A timer, not a frame callback: frames stop while the window is hidden.
              setTimeout(flush, 50);
            }
          });
          await listen<ProviderStatus[]>("providers:updated", () => {
            void get().reloadProviders();
          });
          await listen<string[]>("cli-updates:notice", ({ payload }) => {
            set({ notice: payload.join(" ") });
          });
          await listen<{ projectId: string }>("graph:updated", ({ payload }) => {
            if (payload.projectId === get().selectedProjectId) void refreshGraph(payload.projectId);
          });
          await listen<AgentActivityEvent>("agent:activity", ({ payload }) => {
            // Text that arrived first must land first.
            if (pendingText.size > 0) flush();
            set((s) => {
              const run = s.activeRuns[payload.conversationId];
              if (!run) return s;
              const { step } = payload;
              return {
                activeRuns: {
                  ...s.activeRuns,
                  [payload.conversationId]: {
                    ...run,
                    streamingActivity: step.done ? null : step.kind === "thinking" ? "thinking" : step.title,
                    streamingParts: putStep(run.streamingParts, step),
                  },
                },
              };
            });
          });
          await listen<{ conversationId: string; tokens: number }>("agent:context", ({ payload }) => {
            set((s) =>
              s.stats && s.selectedConversationId === payload.conversationId
                ? { stats: { ...s.stats, context: { ...s.stats.context, usedTokens: payload.tokens, isEstimated: false } } }
                : s,
            );
          });
          if (isAssistant) followEditor();
          else if (!isRemote) {
            await listen<CiraCodeStatus>("ciracode:status", ({ payload }) => set({ ciracode: payload }));
            // CiraCode's "CiraCLI Chat" and "MCP Hub" buttons.
            await listen<{ view: "chat" | "mcp"; folder: string | null }>("ciracode:focus", async ({ payload }) => {
              remember(MODE_KEY, "chat");
              set({ mode: "chat" });
              const project = get().projects.find((p) => payload.folder && samePath(p.root, payload.folder));
              if (project) await get().selectProject(project.id);
              set({ centerView: payload.view });
            });
          }
          await listen<AgentUsageEvent>("agent:usage", ({ payload }) => {
            set((s) => {
              const run = s.activeRuns[payload.conversationId];
              if (!run) return s;
              return {
                activeRuns: { ...s.activeRuns, [payload.conversationId]: { ...run, usage: payload.usage } },
              };
            });
          });
          await listen<AgentMediaEvent>("agent:media", ({ payload }) => {
            set((s) => {
              const run = s.activeRuns[payload.conversationId];
              if (!run) return s;
              if (run.streamingAttachments.some((a) => a.path === payload.attachment.path)) {
                return s;
              }
              return {
                activeRuns: {
                  ...s.activeRuns,
                  [payload.conversationId]: {
                    ...run,
                    streamingAttachments: [...run.streamingAttachments, payload.attachment],
                  },
                },
              };
            });
          });
          await listen<AgentRun>("agent:run-updated", ({ payload }) => {
            set((s) => {
              const rest = s.agentRuns.filter((r) => r.id !== payload.id);
              const next = [payload, ...rest].sort((a, b) => {
                const aRun = a.status === "running" ? 0 : 1;
                const bRun = b.status === "running" ? 0 : 1;
                if (aRun !== bRun) return aRun - bRun;
                return b.startedAt.localeCompare(a.startedAt);
              });
                return { agentRuns: next.slice(0, 30) };
              });
              followRun(payload);
            });
          // Sent by the remote bridge after it reconnects.
          await listen("remote:resync", () => void get().resync());
          await listen<RemoteStatus>("remote:status-changed", ({ payload }) => {
            set({ remoteStatus: payload });
          });
          await listen<string>("remote:conversations-changed", async ({ payload: cid }) => {
            const { selectedProjectId, selectedConversationId } = get();
            const conversations = await api.conversationList(selectedProjectId).catch(() => null);
            if (conversations) set({ conversations });
            if (selectedConversationId && selectedConversationId === cid) {
              const detail = await api.conversationGet(cid).catch(() => null);
              if (detail) set({ messages: detail.messages, trackedFiles: detail.files });
            }
          });
        }
        set({ bootstrapping: true });
        const [projects, providers, mcpServers, launchConfigs] = await Promise.all([
          api.projectList(),
          api.providerDetect(),
          api.mcpList(),
          api.mcpLaunchConfigs(),
        ]);
        const last = savedChoices().provider;
        const preferred =
          providers.find((p) => p.id === last && p.installed) ?? providers.find((p) => p.installed) ?? providers[0];
        let saved: string | null = null;
        try {
          saved = localStorage.getItem(CONTEXT_KEY);
        } catch {}
        const firstProj =
          saved === GENERAL
            ? null
            : (projects.find((p) => p.id === saved)?.id ?? projects[0]?.id ?? null);
        set({
          projects,
          providers,
          mcpServers,
          launchConfigs,
          selectedProjectId: firstProj,
          activeProvider: preferred?.id ?? "",
          activeModel: preferred ? modelFor(preferred) : "",
        });

        api.providerUsage().then((quotaUsage) => set({ quotaUsage })).catch(() => {});
        if (!isRemote) {
          api.ciracodeStatus().then((ciracode) => {
            set({ ciracode });
            // Back to where the user left off, without downloading anything unasked.
            if (get().mode === "code" && ciracode.installed && !ciracode.running) void get().switchMode("code");
          }, () => {});
        }
        // Quota windows move while agents work, not only when they finish.
        setInterval(() => {
          if (Object.keys(get().activeRuns).length === 0) return;
          api.providerUsage().then((quotaUsage) => set({ quotaUsage })).catch(() => {});
        }, 90_000);
        loadProjectSideData(firstProj);
        if (firstProj) {
          const [projectStats, gitChanges] = await Promise.all([
            api.projectStats(firstProj).catch(() => null),
            api.projectGitStatus(firstProj).catch(() => []),
          ]);
          set({ projectStats, gitChanges });
        }
        await loadConversations(firstProj);
        await refreshStatsAndFiles();
        const lastChat = savedLayout.conversation;
        if (lastChat && get().conversations.some((c) => c.id === lastChat)) {
          const view = get().centerView;
          await get().selectConversation(lastChat);
          // Opening a chat shows it; stay on the view that was left.
          set({ centerView: view });
        }
        // A reload leaves agents running: pick them up again.
        await get().resync();
      }).finally(() => {
        set({ bootstrapping: false });
        if (isRemote || following) return;
        following = true;
        // Only the desktop window sends, so nothing is ever sent twice.
        runSchedule();
        setInterval(runSchedule, 10_000);
        useStore.subscribe((s) => {
          remember(
            LAYOUT_KEY,
            JSON.stringify({
              leftOpen: s.leftOpen,
              rightOpen: s.rightOpen,
              view: s.centerView,
              conversation: s.selectedConversationId,
            } satisfies Layout),
          );
        });
      }),

    registerProject: (path) =>
      guard(async () => {
        const p = await api.projectRegister(path);
        const projects = await api.projectList();
        remember(CONTEXT_KEY, p.id);
        set({
          projects,
          selectedProjectId: p.id,
          projectStats: null,
          gitChanges: [],
          gitCheckpoints: [],
          projectKnowledge: [],
          selectedConversationId: null,
          conversations: [],
          messages: [],
          trackedFiles: [],
          loadingChats: true,
        });
        api.projectStats(p.id).then((projectStats) => {
          if (get().selectedProjectId === p.id) set({ projectStats });
        }).catch(() => {});
        api.projectGitStatus(p.id).then((gitChanges) => {
          if (get().selectedProjectId === p.id) set({ gitChanges });
        }).catch(() => {});
        loadProjectSideData(p.id);
        await loadConversations(p.id).finally(() => set({ loadingChats: false }));
        await refreshStatsAndFiles();
      }),

    mode: readMode(),
    ciracode: null,
    editorBar: 0,
    editorTop: 0,
    editorTone: null,
    editorContext: null,
    contextOff: [],
    toggleContext: (key) =>
      set((s) => ({
        contextOff: s.contextOff.includes(key) ? s.contextOff.filter((k) => k !== key) : [...s.contextOff, key],
      })),

    switchMode: (mode) =>
      guard(async () => {
        remember(MODE_KEY, mode);
        set({ mode });
        if (mode === "chat") return;
        try {
          const status = await api.ciracodeStatus();
          if (!status.installed) await api.ciracodeInstall();
          const project = get().projects.find((p) => p.id === get().selectedProjectId);
          set({ ciracode: await api.ciracodeOpen(project?.root ?? null) });
        } catch (e) {
          // An editor that would not open is not the mode to come back to.
          remember(MODE_KEY, "chat");
          set({ mode: "chat" });
          throw e;
        }
      }),

    ciracodeAction: (action) =>
      guard(async () => {
        if (action === "close") return api.ciracodeClose();
        const run = { check: api.ciracodeCheck, install: api.ciracodeInstall, rollback: api.ciracodeRollback };
        set({ ciracode: await run[action]() });
      }),

    openFolder: () =>
      guard(async () => {
        const path = await open({ directory: true, multiple: false, title: "Open project folder" });
        if (typeof path === "string") await get().registerProject(path);
      }),

    selectProject: (id) =>
      guard(async () => {
        if (id === get().selectedProjectId) return;
        remember(CONTEXT_KEY, id ?? GENERAL);
        set({
          selectedProjectId: id,
          selectedConversationId: null,
          conversations: [],
          messages: [],
          trackedFiles: [],
          loadingChats: true,
          projectStats: null,
          gitChanges: [],
          gitCheckpoints: [],
          projectKnowledge: [],
          previewFile: null,
        });
        const chats = loadConversations(id).finally(() => set({ loadingChats: false }));
        loadProjectSideData(id);
        if (id) {
          await api.projectOpen(id);
          const [projects, projectStats, gitChanges] = await Promise.all([
            api.projectList(),
            api.projectStats(id),
            api.projectGitStatus(id),
          ]);
          if (get().selectedProjectId !== id) return;
          set({ projects, projectStats, gitChanges });
        }
        await chats;
        await refreshStatsAndFiles();
      }),

    updateProject: (id, patch) =>
      guard(async () => {
        await api.projectUpdate(id, patch);
        set({ projects: await api.projectList() });
        await refreshStatsAndFiles();
      }),

    removeProject: (id) =>
      guard(async () => {
        await api.projectRemove(id);
        const nextId = get().selectedProjectId === id ? null : get().selectedProjectId;
        remember(CONTEXT_KEY, nextId ?? GENERAL);
        set({ selectedProjectId: nextId, projects: await api.projectList() });
        if (nextId === null) set({ projectStats: null, gitChanges: [], gitCheckpoints: [], projectKnowledge: [] });
        loadProjectSideData(nextId);
        await loadConversations(nextId);
        await refreshStatsAndFiles();
      }),

    newChat: () => {
      set({ selectedConversationId: null, messages: [], trackedFiles: [], centerView: "chat" });
      guard(refreshStatsAndFiles);
    },

    selectConversation: (id) =>
      guard(async () => {
        openDetail(await api.conversationGet(id));
        set({ centerView: "chat" });
        await refreshStatsAndFiles();
      }),

    jumpToRunConversation: (run) =>
      guard(async () => {
        if (run.projectId !== get().selectedProjectId) {
          await get().selectProject(run.projectId);
        }
        await get().selectConversation(run.conversationId);
      }),

    archiveConversation: (id, archived) =>
      guard(async () => {
        await api.conversationUpdate(id, { archived });
        if (archived && get().selectedConversationId === id) {
          set({ selectedConversationId: null });
        }
        await loadConversations(get().selectedProjectId);
        await refreshStatsAndFiles();
      }),

    renameConversation: (id, title) =>
      guard(async () => {
        const clean = title.trim();
        if (!clean) return;
        await api.conversationUpdate(id, { title: clean });
        set({ conversations: await api.conversationList(get().selectedProjectId) });
      }),

    deleteConversation: (id) =>
      guard(async () => {
        await api.conversationDelete(id);
        get().clearQueuedMessages(id);
        set((s) => ({ scheduled: s.scheduled.filter((m) => m.conversationId !== id) }));
        const { selectedProjectId, selectedConversationId } = get();
        if (selectedConversationId === id) {
          set({ selectedConversationId: null });
        }
        await loadConversations(selectedProjectId);
        await refreshStatsAndFiles();
      }),

    deleteMessage: (messageId) =>
      guard(async () => {
        const cid = get().selectedConversationId;
        if (!cid || get().activeRuns[cid]) return;
        await api.conversationDeleteMessage(messageId);
        const detail = await api.conversationGet(cid);
        set({ messages: detail.messages, trackedFiles: detail.files });
        await refreshStatsAndFiles();
      }),

    retryRun: async (run) => {
      await get().jumpToRunConversation(run);
      const { selectedConversationId, messages, retryMessage } = get();
      if (selectedConversationId !== run.conversationId) return;
      const last = [...messages].reverse().find((m) => m.role === "user");
      if (last) await retryMessage(last.id);
    },

    forkChat: (messageId) =>
      guard(async () => {
        const cid = get().selectedConversationId;
        if (!cid) return;
        const copy = await api.conversationFork(cid, messageId);
        set({ conversations: await api.conversationList(copy.projectId) });
        await get().selectConversation(copy.id);
      }),

    retryMessage: (messageId) =>
      guard(async () => {
        const { selectedConversationId, messages, activeRuns } = get();
        if (!selectedConversationId || activeRuns[selectedConversationId]) return;
        const target = messages.find((m) => m.id === messageId && m.role === "user");
        if (!target) return;
        await api.conversationTruncateFrom(selectedConversationId, messageId, true);
        const detail = await api.conversationGet(selectedConversationId);
        set({ messages: detail.messages, trackedFiles: detail.files });
        await get().sendPrompt(target.content, target.attachments ?? []);
      }),

    regenerateMessage: (messageId) =>
      guard(async () => {
        const { selectedConversationId, messages, activeRuns } = get();
        if (!selectedConversationId || activeRuns[selectedConversationId]) return;
        const idx = messages.findIndex((m) => m.id === messageId);
        if (idx < 0) return;
        let userMsg = null;
        for (let i = idx - 1; i >= 0; i--) {
          if (messages[i].role === "user") {
            userMsg = messages[i];
            break;
          }
        }
        if (!userMsg) return;
        await api.conversationTruncateFrom(selectedConversationId, userMsg.id, true);
        const detail = await api.conversationGet(selectedConversationId);
        set({ messages: detail.messages, trackedFiles: detail.files });
        await get().sendPrompt(userMsg.content, userMsg.attachments ?? []);
      }),

    sendPrompt: async (prompt, attachments = [], options) => {
      const typed = prompt.trim();
      // In CiraCode's sidebar the message carries what the user is looking at.
      const clean =
        isAssistant && typed && !typed.startsWith("/")
          ? typed +
            contextBlock(
              get().editorContext,
              get().contextOff,
              get().projects.find((p) => p.id === get().selectedProjectId)?.root,
            )
          : typed;
      const currentCid = options?.conversationId ?? get().selectedConversationId;
      if (!clean && attachments.length === 0) {
        return { ok: false, conversationId: currentCid };
      }
      if (currentCid && get().activeRuns[currentCid]) {
        return { ok: false, conversationId: currentCid };
      }

      const { selectedProjectId } = get();
      const activeProvider = options?.provider ?? get().activeProvider;
      const activeModel = options?.model ?? get().activeModel;
      const chatMode = options?.mode ?? get().chatMode;
      let convId = currentCid;
      const stillViewing = () => get().selectedConversationId === convId;
      const reload = async () => {
        if (!convId) return;
        const [detail, conversations] = await Promise.all([
          api.conversationGet(convId),
          api.conversationList(get().selectedProjectId),
        ]);
        if (get().selectedProjectId === selectedProjectId) {
          set({ conversations });
        }
        if (stillViewing()) set({ messages: detail.messages, trackedFiles: detail.files });
      };

      let turnCancelled = false;
      let turnFailed = false;
      try {
        convId ??= await createConversation();
        const display = clean || attachments.map((a) => a.name).join(", ");
        const liveRun: LiveRunState = {
          conversationId: convId,
          provider: activeProvider,
          model: activeModel,
          startedAt: Date.now(),
          streamingParts: [],
          streamingActivity: null,
          streamingAttachments: [],
        };

        set((s) => ({
          error: null,
          centerView: options?.conversationId ? s.centerView : "chat",
          activeRuns: { ...s.activeRuns, [convId!]: liveRun },
          conversations: s.conversations.map((c) =>
            c.id === convId && c.title === "New chat"
              ? { ...c, title: display.replace(/\s+/g, " ").slice(0, 48) }
              : c,
          ),
          messages:
            s.selectedConversationId === convId
              ? [
                  ...s.messages,
                  {
                    id: `pending-${Date.now()}`,
                    conversationId: convId!,
                    role: "user",
                    content: display,
                    provider: activeProvider,
                    model: activeModel,
                    inputTokens: Math.ceil(display.length / 4),
                    outputTokens: 0,
                    costUsd: 0,
                    createdAt: new Date().toISOString(),
                    attachments,
                  },
                ]
              : s.messages,
        }));

        const turnResult = await api.agentSendPrompt({
          conversationId: convId,
          prompt: clean,
          provider: activeProvider,
          model: activeModel,
          executionMode: chatMode,
          compactAt: get().compactAt,
          attachmentsList: attachments.length > 0 ? attachments : undefined,
        });

        await reload();
        // The summary lives on the conversation, which compaction may have changed.
        if (get().selectedProjectId === selectedProjectId) {
          set({ conversations: await api.conversationList(selectedProjectId) });
        }
        await get().refreshGitStatus();
        await refreshStatsAndFiles();
        api.providerUsage().then((quotaUsage) => set({ quotaUsage })).catch(() => {});
        turnCancelled = Boolean(turnResult.cancelled);
        return {
          ok: true,
          conversationId: convId,
          reply: turnResult.assistantMessage.content,
          cancelled: turnResult.cancelled,
        };
      } catch (e) {
        turnFailed = true;
        set({ error: errorMessage(e) });
        if (convId) await reload().catch(() => {});
        // Over Remote Control a lost connection does not stop the run itself.
        queueMicrotask(() => void get().resync());
        return { ok: false, conversationId: convId };
      } finally {
        if (convId) {
          const cid = convId;
          set((s) => {
            const next = { ...s.activeRuns };
            delete next[cid];
            const hasQueued = (s.messageQueues[cid]?.length ?? 0) > 0;
            return {
              activeRuns: next,
              pausedQueues: (turnCancelled || turnFailed) && hasQueued
                ? { ...s.pausedQueues, [cid]: true }
                : s.pausedQueues,
            };
          });
          if (!turnCancelled && !turnFailed && (get().messageQueues[cid]?.length ?? 0) > 0) {
            queueMicrotask(() => void get().dispatchNextQueued(cid));
          }
        }
      }
    },

    enqueueMessage: (prompt, attachments = [], conversationId) => {
      const clean = prompt.trim();
      const cid = conversationId ?? get().selectedConversationId;
      if (!cid || (!clean && attachments.length === 0)) return;
      const { activeProvider, activeModel, chatMode } = get();
      const item: QueuedMessage = {
        id: crypto.randomUUID(),
        conversationId: cid,
        prompt: clean,
        attachments,
        provider: activeProvider,
        model: activeModel,
        mode: chatMode,
        createdAt: Date.now(),
      };
      set((s) => ({
        messageQueues: {
          ...s.messageQueues,
          [cid]: [...(s.messageQueues[cid] ?? []), item],
        },
      }));
    },

    editQueuedMessage: (conversationId, id, prompt) => {
      const clean = prompt.trim();
      set((s) => {
        const current = s.messageQueues[conversationId] ?? [];
        const updated = current.flatMap((m) => {
          if (m.id !== id) return [m];
          if (!clean && m.attachments.length === 0) return [];
          return [{ ...m, prompt: clean }];
        });
        return {
          messageQueues: { ...s.messageQueues, [conversationId]: updated },
        };
      });
    },

    removeQueuedMessage: (conversationId, id) => {
      set((s) => {
        const updated = (s.messageQueues[conversationId] ?? []).filter((m) => m.id !== id);
        const pausedQueues = { ...s.pausedQueues };
        if (updated.length === 0) delete pausedQueues[conversationId];
        return {
          messageQueues: { ...s.messageQueues, [conversationId]: updated },
          pausedQueues,
        };
      });
    },

    clearQueuedMessages: (conversationId) => {
      set((s) => {
        const messageQueues = { ...s.messageQueues };
        delete messageQueues[conversationId];
        const pausedQueues = { ...s.pausedQueues };
        delete pausedQueues[conversationId];
        return { messageQueues, pausedQueues };
      });
    },

    dispatchNextQueued: async (conversationId) => {
      if (get().activeRuns[conversationId]) return;
      const queue = get().messageQueues[conversationId] ?? [];
      if (queue.length === 0) return;
      const [next, ...rest] = queue;
      set((s) => {
        const pausedQueues = { ...s.pausedQueues };
        delete pausedQueues[conversationId];
        return {
          messageQueues: { ...s.messageQueues, [conversationId]: rest },
          pausedQueues,
        };
      });
      await get().sendPrompt(next.prompt, next.attachments, {
        conversationId,
        provider: next.provider,
        model: next.model,
        mode: next.mode,
      });
    },

    scheduled: isRemote ? [] : readScheduled(),

    scheduleMessage: async (prompt, attachments, at) => {
      const clean = prompt.trim();
      if (!clean && attachments.length === 0) return false;
      const { activeProvider, activeModel, chatMode } = get();
      const title = (clean || attachments[0].name).replace(/\s+/g, " ").slice(0, 48);
      try {
        let id = get().selectedConversationId;
        if (!id) {
          id = await createConversation();
          await api.conversationUpdate(id, { title });
          set({ conversations: await api.conversationList(get().selectedProjectId) });
        }
        const chat = get().conversations.find((c) => c.id === id)?.title;
        const item: ScheduledMessage = {
          id: crypto.randomUUID(),
          conversationId: id,
          chat: chat && chat !== "New chat" ? chat : title,
          prompt: clean,
          attachments,
          provider: activeProvider,
          model: activeModel,
          mode: chatMode,
          at,
        };
        set((s) => ({ scheduled: [...s.scheduled, item] }));
        return true;
      } catch (e) {
        set({ error: errorMessage(e) });
        return false;
      }
    },

    updateScheduled: (id, patch) =>
      set((s) => ({ scheduled: s.scheduled.map((m) => (m.id === id ? { ...m, ...patch } : m)) })),

    removeScheduled: (id) => set((s) => ({ scheduled: s.scheduled.filter((m) => m.id !== id) })),

    sendScheduled: async (id) => {
      const item = get().scheduled.find((m) => m.id === id);
      if (!item) return;
      if (get().activeRuns[item.conversationId]) {
        set({ notice: "That chat is still working. Try again when it finishes." });
        return;
      }
      // Removed first, so the next look at the clock cannot send it again.
      get().removeScheduled(id);
      const { ok } = await get().sendPrompt(item.prompt, item.attachments, {
        conversationId: item.conversationId,
        provider: item.provider,
        model: item.model,
        mode: item.mode,
      });
      // A send that failed is kept, for the user to try again.
      if (!ok) set((s) => ({ scheduled: [...s.scheduled, { ...item, missed: true }] }));
    },

    cancelRun: async (conversationId) => {
      const id = conversationId ?? get().selectedConversationId;
      if (id) await api.agentRunCancel(id).catch(() => {});
    },

    trackFile: (relPath, action = "referenced") =>
      guard(async () => {
        const convId = get().selectedConversationId ?? (await createConversation());
        await api.conversationTrackFile({
          conversationId: convId,
          projectId: get().selectedProjectId,
          relPath,
          action,
        });
        await refreshStatsAndFiles();
      }),

    openFilePreview: (relPath) =>
      guard(async () => {
        if (isAssistant) return void window.parent.postMessage({ type: "ciracli:openFile", path: relPath }, "*");
        const pid = get().selectedProjectId;
        if (!pid) return;
        const preview = /\.(png|jpe?g|gif|webp|bmp|svg|ico|avif)$/i.test(relPath)
          ? { relPath, content: "", sizeBytes: 0, truncated: false, image: await tools.image(pid, relPath) }
          : await api.projectReadFile(pid, relPath);
        set({ previewFile: preview });
      }),

    refreshMcp: () =>
      guard(async () => {
        const [mcpServers, discoveredMcp, launchConfigs] = await Promise.all([
          api.mcpList(),
          api.mcpDiscover(get().selectedProjectId),
          api.mcpLaunchConfigs(),
        ]);
        set({ mcpServers, discoveredMcp, launchConfigs });
        await refreshStatsAndFiles();
      }),

    upsertMcp: (input) =>
      guard(async () => {
        await api.mcpUpsert(input);
        await get().refreshMcp();
        set({ notice: `Installed "${input.name}" into Unified MCP registry.` });
      }),

    toggleMcp: (id, enabled) =>
      guard(async () => {
        await api.mcpSetEnabled(id, enabled);
        await get().refreshMcp();
      }),

    setMcpTargets: (id, targets) =>
      guard(async () => {
        await api.mcpSetTargets(id, targets);
        await get().refreshMcp();
      }),

    removeMcp: (id) =>
      guard(async () => {
        await api.mcpRemove(id);
        await get().refreshMcp();
      }),

    importDiscoveredMcp: (items) =>
      guard(async () => {
        const imported = await api.mcpImport(items);
        await get().refreshMcp();
        set({ notice: `Imported ${imported.length} MCP server(s) across all agent CLIs.` });
      }),

    syncMcpToClis: (scope, targets) =>
      guard(async () => {
        const report = await api.mcpSyncToClis(scope, get().selectedProjectId, targets);
        set({
          notice: `Synced Unified MCP to ${report.length} ${scope} CLI config(s).`,
        });
      }),

    refreshSkills: () =>
      guard(async () => {
        const pid = get().selectedProjectId;
        const [skills, skillDirs, discoveredSkills] = await Promise.all([
          api.skillList(pid),
          api.skillDirList(pid),
          api.skillDiscover(pid),
        ]);
        set({ skills, skillDirs, discoveredSkills });
        await refreshStatsAndFiles();
      }),

    upsertSkill: (input) =>
      guard(async () => {
        await api.skillUpsert(input);
        await get().refreshSkills();
        set({ notice: `Saved skill "${input.name}".` });
      }),

    toggleSkill: (id, enabled) =>
      guard(async () => {
        await api.skillSetEnabled(id, enabled);
        const skills = await api.skillList(get().selectedProjectId);
        set({ skills });
        await refreshStatsAndFiles();
      }),

    setSkillTargets: (id, targets) =>
      guard(async () => {
        await api.skillSetTargets(id, targets);
        const skills = await api.skillList(get().selectedProjectId);
        set({ skills });
      }),

    removeSkill: (id) =>
      guard(async () => {
        await api.skillRemove(id);
        const skills = await api.skillList(get().selectedProjectId);
        set({ skills });
        await refreshStatsAndFiles();
      }),

    importDiscoveredSkills: (items, scope = "global") =>
      guard(async () => {
        const imported = await api.skillImport(items, scope, scope === "project" ? get().selectedProjectId : null);
        await get().refreshSkills();
        const extraFiles = imported.reduce((sum, s) => sum + (s.supportingFiles?.length ?? 0), 0);
        const suffix = extraFiles > 0 ? ` (with ${extraFiles} supporting file(s))` : "";
        set({ notice: `Imported ${imported.length} skill(s)${suffix} into Unified Skills.` });
      }),

    importSkillFromPath: (path, scope = "global") =>
      guard(async () => {
        const imported = await api.skillImportPath(
          path,
          scope,
          scope === "project" ? get().selectedProjectId : null,
        );
        await get().refreshSkills();
        const extraFiles = imported.reduce((sum, s) => sum + (s.supportingFiles?.length ?? 0), 0);
        const suffix = extraFiles > 0 ? ` and ${extraFiles} supporting file(s)` : "";
        set({ notice: `Imported ${imported.length} custom skill(s)${suffix} from disk.` });
      }),

    addSkillDir: (path, label, scope = "global") =>
      guard(async () => {
        const dir = await api.skillDirAdd({
          path,
          label,
          scope,
          projectId: scope === "project" ? get().selectedProjectId : null,
        });
        await get().refreshSkills();
        set({ notice: `Added custom skills folder "${dir.label}".` });
      }),

    removeSkillDir: (id) =>
      guard(async () => {
        await api.skillDirRemove(id);
        await get().refreshSkills();
      }),

    syncSkillsToClis: (scope, targets) =>
      guard(async () => {
        const report = await api.skillSyncToClis(scope, get().selectedProjectId, targets);
        const files = report.reduce((sum, r) => sum + (r.supportingFileCount ?? 0), 0);
        const suffix = files > 0 ? ` (${files} supporting file(s) copied)` : "";
        set({
          notice: `Exported Unified Skills to ${report.length} ${scope} CLI folder(s)${suffix}.`,
        });
      }),

    replaceSkill: (skill, notice) => {
      set((state) => ({
        skills: state.skills.map((s) => (s.id === skill.id ? skill : s)),
        ...(notice ? { notice } : {}),
      }));
    },
  };
});

useStore.subscribe((s, previous) => {
  if (s.messageQueues !== previous.messageQueues) remember(QUEUE_KEY, JSON.stringify(s.messageQueues));
  if (!isRemote && s.scheduled !== previous.scheduled) saveScheduled(s.scheduled);
});
