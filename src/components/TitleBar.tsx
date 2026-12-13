import { useEffect, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  FolderGit2,
  FolderTree,
  MessageSquare,
  Moon,
  PanelLeft,
  PanelRight,
  Plug,
  SlidersHorizontal,
  Sun,
  TerminalSquare,
} from "lucide-react";
import { CenterView, useStore } from "../store";

const win = getCurrentWindow();

const NAV_ITEMS: { id: CenterView; label: string; Icon: typeof MessageSquare }[] = [
  { id: "chat", label: "Chat", Icon: MessageSquare },
  { id: "files", label: "Files", Icon: FolderTree },
  { id: "terminal", label: "Terminal", Icon: TerminalSquare },
  { id: "mcp", label: "MCP Hub", Icon: Plug },
];

export default function TitleBar() {
  const [maximized, setMaximized] = useState(false);
  const {
    projects,
    selectedProjectId,
    projectStats,
    centerView,
    setCenterView,
    leftOpen,
    rightOpen,
    toggleLeft,
    toggleRight,
    mcpServers,
    setModelModalOpen,
    activeProvider,
    activeModel,
    providers,
    theme,
    toggleTheme,
  } = useStore();

  useEffect(() => {
    const sync = () => win.isMaximized().then(setMaximized);
    sync();
    const unlisten = win.onResized(sync);
    return () => {
      unlisten.then((fn) => fn());
    };
  }, []);

  const project = projects.find((p) => p.id === selectedProjectId);
  const activeMcps = mcpServers.filter((m) => m.enabled).length;
  const provName = providers.find((p) => p.id === activeProvider)?.binary ?? activeProvider;

  return (
    <header className="titlebar" data-tauri-drag-region>
      <div className="titlebar-left" data-tauri-drag-region>
        <button
          type="button"
          className={`icon-btn ${leftOpen ? "active" : ""}`}
          onClick={toggleLeft}
          aria-expanded={leftOpen}
          aria-label={leftOpen ? "Collapse left sidebar" : "Expand left sidebar"}
          title={leftOpen ? "Collapse left sidebar" : "Expand left sidebar"}
        >
          <PanelLeft size={15} aria-hidden="true" />
        </button>

        <div className="titlebar-brand" data-tauri-drag-region>
          <span className="brand-mark" aria-hidden="true" data-tauri-drag-region>
            C
          </span>
          <span className="brand-name" data-tauri-drag-region>
            CiraCLI
          </span>
        </div>

        {project && (
          <div className="project-chip" data-tauri-drag-region title={project.root}>
            <FolderGit2 size={13} aria-hidden="true" />
            <span className="project-chip-name">{project.name}</span>
            {projectStats?.gitBranch && (
              <span className="branch-pill">{projectStats.gitBranch}</span>
            )}
          </div>
        )}
      </div>

      <nav className="titlebar-center" aria-label="Workspace views">
        {NAV_ITEMS.map(({ id, label, Icon }) => (
          <button
            key={id}
            type="button"
            className={centerView === id ? "seg-btn on" : "seg-btn"}
            aria-current={centerView === id ? "page" : undefined}
            onClick={() => setCenterView(id)}
          >
            <Icon size={13} aria-hidden="true" />
            <span>{label}</span>
            {id === "mcp" && activeMcps > 0 && (
              <span className="seg-badge">{activeMcps}</span>
            )}
          </button>
        ))}
      </nav>

      <div className="titlebar-right" data-tauri-drag-region>
        <button
          type="button"
          className="title-model-btn"
          onClick={() => setModelModalOpen(true)}
          title="Select Agent CLI & Model (Ctrl+M)"
        >
          <SlidersHorizontal size={12} aria-hidden="true" />
          <span>{provName}: {activeModel}</span>
        </button>

        <button
          type="button"
          className="icon-btn"
          onClick={toggleTheme}
          aria-pressed={theme === "dark"}
          aria-label={theme === "light" ? "Switch to dark mode" : "Switch to light mode"}
          title={theme === "light" ? "Switch to dark mode" : "Switch to light mode"}
        >
          {theme === "light" ? (
            <Moon size={15} aria-hidden="true" />
          ) : (
            <Sun size={15} aria-hidden="true" />
          )}
        </button>

        <button
          type="button"
          className={`icon-btn ${rightOpen ? "active" : ""}`}
          onClick={toggleRight}
          aria-expanded={rightOpen}
          aria-label={rightOpen ? "Collapse inspector sidebar" : "Expand inspector sidebar"}
          title={rightOpen ? "Collapse inspector sidebar" : "Expand inspector sidebar"}
        >
          <PanelRight size={15} aria-hidden="true" />
        </button>

        <div className="titlebar-controls">
          <button type="button" aria-label="Minimize window" onClick={() => win.minimize()}>
            <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true">
              <path d="M0 5h10" stroke="currentColor" strokeWidth="1.2" />
            </svg>
          </button>
          <button
            type="button"
            aria-label={maximized ? "Restore window" : "Maximize window"}
            onClick={() => win.toggleMaximize()}
          >
            {maximized ? (
              <svg width="10" height="10" viewBox="0 0 10 10" fill="none" stroke="currentColor" aria-hidden="true">
                <path d="M2.5 2.5V.5h7v7h-2" />
                <rect x=".5" y="2.5" width="7" height="7" />
              </svg>
            ) : (
              <svg width="10" height="10" viewBox="0 0 10 10" fill="none" stroke="currentColor" aria-hidden="true">
                <rect x=".5" y=".5" width="9" height="9" />
              </svg>
            )}
          </button>
          <button
            type="button"
            className="close"
            aria-label="Close window"
            onClick={() => win.close()}
          >
            <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true">
              <path d="M0 0l10 10M10 0L0 10" stroke="currentColor" strokeWidth="1.2" />
            </svg>
          </button>
        </div>
      </div>
    </header>
  );
}
