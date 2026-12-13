import { create } from "zustand";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import {
  AgentChunkEvent,
  api,
  ChatMessage,
  Conversation,
  ConversationDetail,
  DiscoveredMcp,
  errorMessage,
  FilePreview,
  GitChangeItem,
  McpServer,
  McpUpsertInput,
  Project,
  ProjectPatch,
  ProjectStats,
  ProviderStatus,
  QuotaUsageItem,
  SyncReportItem,
  TrackedFile,
  WorkspaceStats,
} from "./api";

export type CenterView = "chat" | "files" | "terminal" | "mcp";
export type ChatMode = "chat" | "plan" | "auto";
export type ThemeMode = "light" | "dark";
export type PaletteMode = "all" | "workspace";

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
  /** Conversation with a CLI run in flight; "new" while it is being created. */
  runningId: string | null;
  runStartedAt: number;
  streamingText: string;
  palette: PaletteMode | null;

  mcpServers: McpServer[];
  discoveredMcp: DiscoveredMcp[];
  launchConfigs: SyncReportItem[];
  stats: WorkspaceStats | null;

  centerView: CenterView;
  leftOpen: boolean;
  rightOpen: boolean;
  modelModalOpen: boolean;
  previewFile: FilePreview | null;
  error: string | null;
  notice: string | null;

  bootstrap: () => Promise<void>;
  setTheme: (theme: ThemeMode) => void;
  toggleTheme: () => void;
  refreshProviders: () => Promise<void>;
  refreshGitStatus: () => Promise<void>;
  clearError: () => void;
  clearNotice: () => void;
  setCenterView: (v: CenterView) => void;
  toggleLeft: () => void;
  toggleRight: () => void;
  setLeftOpen: (open: boolean) => void;
  setRightOpen: (open: boolean) => void;
  setModelModalOpen: (open: boolean) => void;
  setProviderAndModel: (providerId: string, modelId: string) => Promise<void>;
  setChatMode: (mode: ChatMode) => void;

  registerProject: (path: string) => Promise<void>;
  selectProject: (id: string | null) => Promise<void>;
  updateProject: (id: string, patch: ProjectPatch) => Promise<void>;
  removeProject: (id: string) => Promise<void>;

  openFolder: () => Promise<void>;
  setPalette: (palette: PaletteMode | null) => void;
  archiveConversation: (id: string, archived: boolean) => Promise<void>;
  newChat: () => void;
  selectConversation: (id: string) => Promise<void>;
  renameConversation: (id: string, title: string) => Promise<void>;
  deleteConversation: (id: string) => Promise<void>;
  /** `conversationId` is where the text belongs if the run failed. */
  sendPrompt: (prompt: string) => Promise<{ ok: boolean; conversationId: string | null }>;
  cancelRun: () => Promise<void>;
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
}

let listening = false;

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

  /** Lists the workspace's chats and resumes the current or latest one. */
  const loadConversations = async (projectId: string | null) => {
    const conversations = await api.conversationList(projectId);
    const currentId = get().selectedConversationId;
    const resume =
      conversations.find((c) => c.id === currentId) ?? conversations.find((c) => !c.archived);
    const detail = resume ? await api.conversationGet(resume.id) : null;
    if (get().selectedProjectId !== projectId) return; // switched again meanwhile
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
      contextLimit: mod?.contextLimit ?? prov?.contextLimit ?? 200_000,
    });
    set({
      selectedConversationId: conv.id,
      conversations: [conv, ...get().conversations],
      messages: [],
      trackedFiles: [],
    });
    return conv.id;
  };

  return {
    theme: readInitialTheme(),
    bootstrapping: true,
    loadingChats: false,
    projects: [],
    selectedProjectId: null,
    projectStats: null,
    gitChanges: [],
    conversations: [],
    selectedConversationId: null,
    messages: [],
    trackedFiles: [],
    providers: [],
    refreshingProviders: false,
    quotaUsage: [],
    activeProvider: "agy",
    activeModel: "gemini-4-hydrogen-high",
    chatMode: "chat",
    runningId: null,
    runStartedAt: 0,
    streamingText: "",
    palette: null,
    mcpServers: [],
    discoveredMcp: [],
    launchConfigs: [],
    stats: null,
    centerView: "chat",
    leftOpen: true,
    rightOpen: true,
    modelModalOpen: false,
    previewFile: null,
    error: null,
    notice: null,

    clearError: () => set({ error: null }),
    clearNotice: () => set({ notice: null }),
    setTheme: (theme) => {
      remember("ciracli.theme", theme);
      const apply = () => {
        document.documentElement.dataset.theme = theme;
        set({ theme });
      };
      // Crossfade the whole window where the webview supports it.
      const reduce = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
      if (!reduce && "startViewTransition" in document) document.startViewTransition(apply);
      else apply();
    },
    toggleTheme: () => get().setTheme(get().theme === "light" ? "dark" : "light"),
    setPalette: (palette) => set({ palette }),
    setCenterView: (centerView) => set({ centerView }),
    toggleLeft: () => set((s) => ({ leftOpen: !s.leftOpen })),
    toggleRight: () => set((s) => ({ rightOpen: !s.rightOpen })),
    setLeftOpen: (leftOpen) => set({ leftOpen }),
    setRightOpen: (rightOpen) => set({ rightOpen }),
    setModelModalOpen: (modelModalOpen) => set({ modelModalOpen }),
    closeFilePreview: () => set({ previewFile: null }),
    setChatMode: (chatMode) => set({ chatMode }),

    setProviderAndModel: async (providerId, modelId) => {
      const prov = get().providers.find((p) => p.id === providerId);
      const mod = prov?.models.find((m) => m.id === modelId);
      const limit = mod?.contextLimit ?? prov?.contextLimit ?? 200_000;
      set({ activeProvider: providerId, activeModel: modelId });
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
          api.providerDetect(),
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

    bootstrap: () =>
      guard(async () => {
        // Flag before awaiting: StrictMode calls bootstrap twice in a row.
        if (!listening) {
          listening = true;
          await listen<AgentChunkEvent>("agent:chunk", ({ payload }) => {
            if (payload.conversationId === get().runningId) {
              set((s) => ({ streamingText: s.streamingText + payload.chunk }));
            }
          });
        }
        set({ bootstrapping: true });
        const [projects, providers, quotaUsage, mcpServers, launchConfigs] = await Promise.all([
          api.projectList(),
          api.providerDetect(),
          api.providerUsage(),
          api.mcpList(),
          api.mcpLaunchConfigs(),
        ]);
        const preferred = providers.find((p) => p.installed) ?? providers[0];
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
          quotaUsage,
          mcpServers,
          launchConfigs,
          selectedProjectId: firstProj,
          activeProvider: preferred?.id ?? "agy",
          activeModel: preferred?.defaultModel ?? "gemini-4-hydrogen-high",
        });

        const discoveredMcp = await api.mcpDiscover(firstProj);
        set({ discoveredMcp });
        if (firstProj) {
          const [projectStats, gitChanges] = await Promise.all([
            api.projectStats(firstProj).catch(() => null),
            api.projectGitStatus(firstProj).catch(() => []),
          ]);
          set({ projectStats, gitChanges });
        }
        await loadConversations(firstProj);
        await refreshStatsAndFiles();
      }).finally(() => set({ bootstrapping: false })),

    registerProject: (path) =>
      guard(async () => {
        const p = await api.projectRegister(path);
        const [projects, projectStats, gitChanges, discoveredMcp] = await Promise.all([
          api.projectList(),
          api.projectStats(p.id),
          api.projectGitStatus(p.id),
          api.mcpDiscover(p.id),
        ]);
        set({
          projects,
          selectedProjectId: p.id,
          projectStats,
          gitChanges,
          discoveredMcp,
          selectedConversationId: null,
          conversations: [],
          messages: [],
        });
        remember(CONTEXT_KEY, p.id);
        await loadConversations(p.id);
        await refreshStatsAndFiles();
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
          previewFile: null,
        });
        const chats = loadConversations(id).finally(() => set({ loadingChats: false }));
        if (id) {
          await api.projectOpen(id);
          const [projects, projectStats, gitChanges, discoveredMcp] = await Promise.all([
            api.projectList(),
            api.projectStats(id),
            api.projectGitStatus(id),
            api.mcpDiscover(id),
          ]);
          if (get().selectedProjectId !== id) return;
          set({ projects, projectStats, gitChanges, discoveredMcp });
        } else {
          set({ discoveredMcp: await api.mcpDiscover(null) });
        }
        await chats;
        await refreshStatsAndFiles();
      }),

    updateProject: (id, patch) =>
      guard(async () => {
        await api.projectUpdate(id, patch);
        set({ projects: await api.projectList() });
      }),

    removeProject: (id) =>
      guard(async () => {
        await api.projectRemove(id);
        const nextId = get().selectedProjectId === id ? null : get().selectedProjectId;
        remember(CONTEXT_KEY, nextId ?? GENERAL);
        set({ selectedProjectId: nextId, projects: await api.projectList() });
        if (nextId === null) set({ projectStats: null, gitChanges: [] });
        await loadConversations(nextId);
        await refreshStatsAndFiles();
      }),

    // The row is created on first send, so unused chats never pile up.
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
        const { selectedProjectId, selectedConversationId } = get();
        if (selectedConversationId === id) {
          set({ selectedConversationId: null });
        }
        await loadConversations(selectedProjectId);
        await refreshStatsAndFiles();
      }),

    sendPrompt: async (prompt) => {
      const clean = prompt.trim();
      if (!clean || get().runningId) return { ok: false, conversationId: get().selectedConversationId };
      set({ runningId: "new", runStartedAt: Date.now(), streamingText: "", error: null });
      let convId = get().selectedConversationId;
      const stillViewing = () => get().selectedConversationId === convId;
      const reload = async () => {
        const id = convId!;
        const [detail, conversations] = await Promise.all([
          api.conversationGet(id),
          api.conversationList(get().selectedProjectId),
        ]);
        // The user may be reading another chat or workspace by now.
        set({ conversations });
        if (stillViewing()) set({ messages: detail.messages, trackedFiles: detail.files });
      };
      try {
        convId ??= await createConversation();
        const { activeProvider, activeModel, chatMode } = get();
        set((s) => ({
          runningId: convId,
          centerView: "chat",
          // Same rule as the backend, so the title is right while the run is going.
          conversations: s.conversations.map((c) =>
            c.id === convId && c.title === "New chat"
              ? { ...c, title: clean.replace(/\s+/g, " ").slice(0, 52) }
              : c,
          ),
          messages: [
            ...s.messages,
            {
              id: `pending-${Date.now()}`,
              conversationId: convId!,
              role: "user",
              content: clean,
              provider: activeProvider,
              model: activeModel,
              inputTokens: Math.ceil(clean.length / 4),
              outputTokens: 0,
              costUsd: 0,
              createdAt: new Date().toISOString(),
            },
          ],
        }));

        await api.agentSendPrompt({
          conversationId: convId,
          prompt: clean,
          provider: activeProvider,
          model: activeModel,
          executionMode: chatMode,
        });

        await reload();
        await get().refreshGitStatus();
        await refreshStatsAndFiles();
        api.providerUsage().then((quotaUsage) => set({ quotaUsage })).catch(() => {});
        return { ok: true, conversationId: convId };
      } catch (e) {
        set({ error: errorMessage(e) });
        if (convId) await reload().catch(() => {});
        return { ok: false, conversationId: convId };
      } finally {
        set({ runningId: null, streamingText: "" });
      }
    },

    cancelRun: async () => {
      const id = get().runningId;
      if (id && id !== "new") await api.agentRunCancel(id).catch(() => {});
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
        const pid = get().selectedProjectId;
        if (!pid) return;
        const preview = await api.projectReadFile(pid, relPath);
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
  };
});
