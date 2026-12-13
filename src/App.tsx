import { useEffect } from "react";
import TitleBar from "./components/TitleBar";
import LeftBar from "./components/LeftBar";
import RightBar from "./components/RightBar";
import ChatStage from "./components/ChatStage";
import FilesView from "./components/FilesView";
import TerminalPanel from "./components/TerminalPanel";
import McpHubView from "./components/McpHubView";
import FilePreviewModal from "./components/FilePreviewModal";
import ModelSelectorModal from "./components/ModelSelectorModal";
import { useStore } from "./store";
import "./App.css";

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

  useEffect(() => {
    bootstrap();
  }, [bootstrap]);

  useEffect(() => {
    if (!notice) return;
    const t = setTimeout(clearNotice, 3800);
    return () => clearTimeout(t);
  }, [notice, clearNotice]);

  useEffect(() => {
    const syncResponsive = () => {
      if (window.innerWidth <= 1040) setRightOpen(false);
      if (window.innerWidth <= 760) setLeftOpen(false);
    };
    syncResponsive();
  }, [setLeftOpen, setRightOpen]);

  return (
    <div className="shell">
      <TitleBar />
      <div className={`workspace-frame ${leftOpen ? "left-on" : "left-off"} ${rightOpen ? "right-on" : "right-off"}`}>
        <div className={`drawer-left ${leftOpen ? "open" : "closed"}`}>
          <LeftBar />
        </div>

        <main className="center-stage">
          {error && (
            <button type="button" className="toast error" onClick={clearError}>
              {error}
            </button>
          )}
          {notice && (
            <button type="button" className="toast notice" onClick={clearNotice}>
              {notice}
            </button>
          )}

          <div className="stage-view" style={{ display: centerView === "chat" ? "flex" : "none" }}>
            <ChatStage />
          </div>
          <div className="stage-view" style={{ display: centerView === "files" ? "flex" : "none" }}>
            <FilesView />
          </div>
          <div
            className="stage-view"
            style={{ display: centerView === "terminal" ? "flex" : "none" }}
          >
            <TerminalPanel key={selectedProjectId ?? "global"} projectId={selectedProjectId} />
          </div>
          <div className="stage-view" style={{ display: centerView === "mcp" ? "flex" : "none" }}>
            <McpHubView />
          </div>
        </main>

        <div className={`drawer-right ${rightOpen ? "open" : "closed"}`}>
          <RightBar />
        </div>
      </div>

      <ModelSelectorModal />
      <FilePreviewModal />
    </div>
  );
}
