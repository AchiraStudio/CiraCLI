import { create } from "zustand";
import { listen } from "@tauri-apps/api/event";
import {
  AgentChunkEvent,
  api,
  ChatMessage,
  Conversation,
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
  sending: boolean;
  streamingText: string;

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

  newChat: () => Promise<void>;
  selectConversation: (id: string) => Promise<void>;
  renameConversation: (id: string, title: string) => Promise<void>;
  deleteConversation: (id: string) => Promise<void>;
  sendPrompt: (prompt: string) => Promise<void>;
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

let chunkUnlisten: (() => void) | null = null;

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

  const loadConversations = async (projectId: string | null) => {
    const conversations = await api.conversationList(projectId);
    const currentId = get().selectedConversationId;
    const stillHere = conversations.find((c) => c.id === currentId);
    if (stillHere) {
      const detail = await api.conversationGet(stillHere.id);
      set({
        conversations,
        messages: detail.messages,
        trackedFiles: detail.files,
      });
    } else if (conversations.length > 0) {
      const first = conversations[0];
      const detail = await api.conversationGet(first.id);
      set({
        conversations,
        selectedConversationId: first.id,
        messages: detail.messages,
        trackedFiles: detail.files,
        activeProvider: first.provider,
        activeModel: first.model,
        chatMode: (["chat", "plan", "auto"].includes(first.mode) ? first.mode : "chat") as ChatMode,
      });
    } else {
      set({
        conversations: [],
        selectedConversationId: null,
        messages: [],
        trackedFiles: [],
      });
    }
  };

  return {
    theme: readInitialTheme(),
    bootstrapping: true,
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
    sending: false,
    streamingText: "",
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
      try {
        localStorage.setItem("ciracli.theme", theme);
      } catch {}
      set({ theme });
    },
    toggleTheme: () => {
      const next: ThemeMode = get().theme === "light" ? "dark" : "light";
      try {
        localStorage.setItem("ciracli.theme", next);
      } catch {}
      set({ theme: next });
    },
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
        if (!chunkUnlisten) {
          chunkUnlisten = await listen<AgentChunkEvent>("agent:chunk", ({ payload }) => {
            if (payload.conversationId === get().selectedConversationId) {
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
        const firstProj = projects[0]?.id ?? null;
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
        set({ bootstrapping: false });
      }),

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
        });
        await loadConversations(p.id);
        await refreshStatsAndFiles();
      }),

    selectProject: (id) =>
      guard(async () => {
        set({
          selectedProjectId: id,
          selectedConversationId: null,
          projectStats: null,
          gitChanges: [],
          previewFile: null,
        });
        if (id) {
          await api.projectOpen(id);
          const [projects, projectStats, gitChanges, discoveredMcp] = await Promise.all([
            api.projectList(),
            api.projectStats(id),
            api.projectGitStatus(id),
            api.mcpDiscover(id),
          ]);
          set({ projects, projectStats, gitChanges, discoveredMcp });
        } else {
          set({ discoveredMcp: await api.mcpDiscover(null) });
        }
        await loadConversations(id);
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
        set({ selectedProjectId: nextId, projects: await api.projectList() });
        await loadConversations(nextId);
        await refreshStatsAndFiles();
      }),

    newChat: () =>
      guard(async () => {
        const { selectedProjectId, activeProvider, activeModel, chatMode, providers } = get();
        const prov = providers.find((p) => p.id === activeProvider);
        const mod = prov?.models.find((m) => m.id === activeModel);
        const limit = mod?.contextLimit ?? prov?.contextLimit ?? 200_000;
        const conv = await api.conversationCreate({
          projectId: selectedProjectId,
          provider: activeProvider,
          model: activeModel,
          mode: chatMode,
          contextLimit: limit,
        });
        const conversations = await api.conversationList(selectedProjectId);
        set({
          conversations,
          selectedConversationId: conv.id,
          messages: [],
          trackedFiles: [],
          streamingText: "",
          centerView: "chat",
        });
        await refreshStatsAndFiles();
      }),

    selectConversation: (id) =>
      guard(async () => {
        const detail = await api.conversationGet(id);
        set({
          selectedConversationId: id,
          messages: detail.messages,
          trackedFiles: detail.files,
          activeProvider: detail.conversation.provider,
          activeModel: detail.conversation.model,
          chatMode: (["chat", "plan", "auto"].includes(detail.conversation.mode)
            ? detail.conversation.mode
            : "chat") as ChatMode,
          streamingText: "",
          centerView: "chat",
        });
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
      if (!clean || get().sending) return;
      set({ sending: true, streamingText: "", error: null });
      try {
        let convId = get().selectedConversationId;
        const { selectedProjectId, activeProvider, activeModel, chatMode, providers } = get();
        if (!convId) {
          const prov = providers.find((p) => p.id === activeProvider);
          const mod = prov?.models.find((m) => m.id === activeModel);
          const limit = mod?.contextLimit ?? prov?.contextLimit ?? 200_000;
          const conv = await api.conversationCreate({
            projectId: selectedProjectId,
            provider: activeProvider,
            model: activeModel,
            mode: chatMode,
            contextLimit: limit,
          });
          convId = conv.id;
          set({ selectedConversationId: convId });
        }

        const optimisticUser: ChatMessage = {
          id: `pending-${Date.now()}`,
          conversationId: convId,
          role: "user",
          content: clean,
          provider: activeProvider,
          model: activeModel,
          inputTokens: Math.ceil(clean.length / 4),
          outputTokens: 0,
          costUsd: 0,
          createdAt: new Date().toISOString(),
        };
        set((s) => ({ messages: [...s.messages, optimisticUser], centerView: "chat" }));

        await api.agentSendPrompt({
          conversationId: convId,
          prompt: clean,
          provider: activeProvider,
          model: activeModel,
          executionMode: chatMode,
        });

        const [detail, conversations] = await Promise.all([
          api.conversationGet(convId),
          api.conversationList(selectedProjectId),
        ]);
        set({
          conversations,
          messages: detail.messages,
          trackedFiles: detail.files,
          streamingText: "",
        });
        await get().refreshGitStatus();
        await refreshStatsAndFiles();
        api.providerUsage().then((quotaUsage) => set({ quotaUsage })).catch(() => {});
      } catch (e) {
        set({ error: errorMessage(e), streamingText: "" });
      } finally {
        set({ sending: false });
      }
    },

    cancelRun: async () => {
      const cid = get().selectedConversationId;
      if (!cid) return;
      await api.agentRunCancel(cid).catch(() => {});
    },

    trackFile: (relPath, action = "referenced") =>
      guard(async () => {
        let convId = get().selectedConversationId;
        if (!convId) {
          await get().newChat();
          convId = get().selectedConversationId;
        }
        if (!convId) return;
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
