import { useEffect } from "react";
import { AnimatePresence, motion, MotionConfig } from "motion/react";
import TitleBar from "./components/TitleBar";
import LeftBar from "./components/LeftBar";
import RightBar from "./components/RightBar";
import ChatStage from "./components/ChatStage";
import FilesView from "./components/FilesView";
import TerminalPanel from "./components/TerminalPanel";
import McpHubView from "./components/McpHubView";
import FilePreviewModal from "./components/FilePreviewModal";
import ModelSelectorModal from "./components/ModelSelectorModal";
import CommandPalette from "./components/CommandPalette";
import { useStore } from "./store";
import { spring } from "./ui/motion";
import "@fontsource-variable/bricolage-grotesque";
import "@fontsource-variable/atkinson-hyperlegible-next";
import "./App.css";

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
  const {
    theme,
    selectedProjectId,
    centerView,
    leftOpen,
    rightOpen,
    setLeftOpen,
    setRightOpen,
    error,
    notice,
    bootstrap,
    clearError,
    clearNotice,
  } = useStore();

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

  return (
    <MotionConfig reducedMotion="user">
      <div className="shell">
        <TitleBar />
        <div className="workspace-frame">
          <div className={leftOpen ? "drawer-left open" : "drawer-left closed"} inert={!leftOpen}>
            <LeftBar />
          </div>

          <main className="center-stage">
            <AnimatePresence>
              {error && <Toast key="error" kind="error" text={error} onClose={clearError} />}
              {notice && !error && <Toast key="notice" kind="notice" text={notice} onClose={clearNotice} />}
            </AnimatePresence>

            <div {...view("chat")}>
              <ChatStage />
            </div>
            <div {...view("files")}>
              <FilesView />
            </div>
            <div {...view("terminal")}>
              <TerminalPanel key={selectedProjectId ?? "global"} projectId={selectedProjectId} />
            </div>
            <div {...view("mcp")}>
              <McpHubView />
            </div>
          </main>

          <div className={rightOpen ? "drawer-right open" : "drawer-right closed"} inert={!rightOpen}>
            <RightBar />
          </div>
        </div>

        <ModelSelectorModal />
        <FilePreviewModal />
        <CommandPalette />
      </div>
    </MotionConfig>
  );
}
