import { CSSProperties, lazy, Suspense, useEffect, useState } from "react";
import { AnimatePresence, motion, MotionConfig } from "motion/react";
import TitleBar from "./components/TitleBar";
import FloatingNav from "./components/FloatingNav";
import LeftBar from "./components/LeftBar";
import RightBar from "./components/RightBar";
import IdeStage from "./components/IdeStage";
import ChatStage from "./components/ChatStage";
import UpdateModal from "./components/UpdateModal";
import ViewBoundary from "./components/ViewBoundary";
import NewTaskModal from "./components/NewTaskModal";
import FilePreviewModal from "./components/FilePreviewModal";
import ModelSelectorModal from "./components/ModelSelectorModal";
import RemoteControlModal from "./components/RemoteControlModal";
import ContextMenu from "./components/ContextMenu";
import CommandPalette from "./components/CommandPalette";
import { useStore, usePick } from "./store";
import { registerApiName } from "./labels";
import { spring } from "./ui/motion";
import { isAssistant, isRemote } from "./remote-bridge";
import AssistantApp from "./components/AssistantApp";
import "@fontsource/poppins/400.css";
import "@fontsource/poppins/500.css";
import "@fontsource/poppins/600.css";
import "@fontsource/poppins/700.css";
import "@fontsource/poppins/800.css";
import "./App.css";

// Loaded on first visit: the terminal alone is a third of a megabyte.
const FilesView = lazy(() => import("./components/FilesView"));
const TerminalPanel = lazy(() => import("./components/TerminalPanel"));
const McpHubView = lazy(() => import("./components/McpHubView"));
const SkillsHubView = lazy(() => import("./components/SkillsHubView"));
const ModelsView = lazy(() => import("./components/ModelsView"));
const TasksView = lazy(() => import("./components/TasksView"));
const SettingsView = lazy(() => import("./components/SettingsView"));

function Toast({ kind, text, onClose }: { kind: "error" | "notice"; text: string; onClose: () => void }) {
  return (
    <motion.button
      type="button"
      className={`toast ${kind}`}
      role={kind === "error" ? "alert" : "status"}
      onClick={onClose}
      title="Dismiss"
      initial={{ opacity: 0, y: -16, x: "-50%", scale: 0.94 }}
      animate={{ opacity: 1, y: 0, x: "-50%", scale: 1 }}
      exit={{ opacity: 0, y: -10, x: "-50%" }}
      transition={spring}
    >
      {text}
    </motion.button>
  );
}

export default function App() {
  const { theme, selectedProjectId, centerView, leftOpen, rightOpen, setLeftOpen, setRightOpen, error, notice, bootstrap, clearError, clearNotice } = usePick("theme", "selectedProjectId", "centerView", "leftOpen", "rightOpen", "setLeftOpen", "setRightOpen", "error", "notice", "bootstrap", "clearError", "clearNotice");
  const code = useStore((s) => s.mode === "code") && !isRemote;
  // Once CiraCode has made room in its title bar, CiraCLI's sits on top of it.
  const editorBar = useStore((s) => s.editorBar);
  const editorTop = useStore((s) => s.editorTop);
  const merged = code && editorBar >= 30;

  // Once opened, a view stays mounted so its state survives switching away.
  const [visited, setVisited] = useState(() => new Set([centerView]));
  if (!visited.has(centerView)) setVisited(new Set(visited).add(centerView));

  const providers = useStore((s) => s.providers);
  for (const p of providers) if (/^(api|cli):/.test(p.id)) registerApiName(p.id, p.name);

  useEffect(() => {
    document.documentElement.dataset.theme = theme;
  }, [theme]);

  // The accent follows the workspace, see DESIGN.md.
  useEffect(() => {
    document.documentElement.dataset.context = selectedProjectId ? "project" : "general";
  }, [selectedProjectId]);

  useEffect(() => {
    bootstrap();
  }, [bootstrap]);

  useEffect(() => {
    if (!notice) return;
    const t = setTimeout(clearNotice, 3800);
    return () => clearTimeout(t);
  }, [notice, clearNotice]);

  useEffect(() => {
    if (window.innerWidth <= 1040) setRightOpen(false);
    if (window.innerWidth <= 760) setLeftOpen(false);
  }, [setLeftOpen, setRightOpen]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      // Shells use these keys themselves.
      if ((e.target as HTMLElement).closest?.(".xterm")) return;
      if (!(e.ctrlKey || e.metaKey) || e.altKey || e.shiftKey) return;
      const s = useStore.getState();
      const actions: Record<string, () => void> = {
        k: () => s.setPalette(s.palette ? null : "all"),
        n: s.newChat,
        b: s.toggleLeft,
        m: () => s.setModelModalOpen(true),
        ",": () => s.setCenterView("settings"),
      };
      const action = actions[e.key.toLowerCase()];
      if (!action) return;
      e.preventDefault();
      action();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const view = (id: typeof centerView) => ({
    className: "stage-view",
    style: { display: centerView === id ? "flex" : "none" },
  });

  // A file dropped where nothing takes it would otherwise open in place of the app.
  useEffect(() => {
    const keep = (e: DragEvent) => e.dataTransfer?.types.includes("Files") && e.preventDefault();
    window.addEventListener("dragover", keep);
    window.addEventListener("drop", keep);
    return () => {
      window.removeEventListener("dragover", keep);
      window.removeEventListener("drop", keep);
    };
  }, []);

  const toasts = (
    <AnimatePresence>
      {error && <Toast key="error" kind="error" text={error} onClose={clearError} />}
      {notice && !error && <Toast key="notice" kind="notice" text={notice} onClose={clearNotice} />}
    </AnimatePresence>
  );

  if (isAssistant) return <AssistantApp />;

  return (
    <MotionConfig reducedMotion="user">
      <div
        className={merged ? "shell code merged" : code ? "shell code" : "shell"}
        style={merged ? ({ "--titlebar-h": `${editorBar}px`, "--titlebar-top": `${editorTop}px` } as CSSProperties) : undefined}
      >
        <TitleBar />
        {code && toasts}
        <div className="workspace-frame" style={code ? { display: "none" } : undefined}>
          <div className={leftOpen ? "drawer-left open" : "drawer-left closed"} inert={!leftOpen}>
            <LeftBar />
          </div>

          <main className="center-stage">
            {!code && toasts}

            <div {...view("chat")}>
              <ChatStage />
            </div>
            <Suspense fallback={null}>
              <div {...view("files")}>{visited.has("files") && <ViewBoundary><FilesView /></ViewBoundary>}</div>
              <div {...view("terminal")}>
                {visited.has("terminal") && (
                  <TerminalPanel key={selectedProjectId ?? "global"} projectId={selectedProjectId} />
                )}
              </div>
              <div {...view("mcp")}>{visited.has("mcp") && <ViewBoundary><McpHubView /></ViewBoundary>}</div>
              <div {...view("skills")}>{visited.has("skills") && <ViewBoundary><SkillsHubView /></ViewBoundary>}</div>
              <div {...view("models")}>{visited.has("models") && <ViewBoundary><ModelsView /></ViewBoundary>}</div>
              <div {...view("tasks")}>{visited.has("tasks") && <ViewBoundary><TasksView /></ViewBoundary>}</div>
              <div {...view("settings")}>{visited.has("settings") && <ViewBoundary><SettingsView /></ViewBoundary>}</div>
            </Suspense>
          </main>

          <div className={rightOpen ? "drawer-right open" : "drawer-right closed"} inert={!rightOpen}>
            <RightBar />
          </div>
        </div>

        {!isRemote && <IdeStage />}
        <FloatingNav />
        <ModelSelectorModal />
        {!isRemote && <RemoteControlModal />}
        <FilePreviewModal />
        <CommandPalette />
        <NewTaskModal />
        <UpdateModal />
        <ContextMenu />
      </div>
    </MotionConfig>
  );
}
