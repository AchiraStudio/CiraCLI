import { useEffect, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { motion } from "motion/react";
import {
  ChevronsUpDown,
  FolderGit2,
  FolderTree,
  MessageSquare,
  Moon,
  PanelLeft,
  PanelRight,
  Plug,
  Sun,
  TerminalSquare,
} from "lucide-react";
import { CenterView, useStore } from "../store";
import { spring } from "../ui/motion";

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
    centerView,
    setCenterView,
    leftOpen,
    rightOpen,
    toggleLeft,
    toggleRight,
    mcpServers,
    setPalette,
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
  const themeLabel = theme === "light" ? "Switch to dark mode" : "Switch to light mode";

  return (
    <header className="titlebar" data-tauri-drag-region>
      <div className="titlebar-left" data-tauri-drag-region>
        <button
          type="button"
          className="icon-btn"
          onClick={toggleLeft}
          aria-expanded={leftOpen}
          aria-label={leftOpen ? "Hide sidebar" : "Show sidebar"}
          title={leftOpen ? "Hide sidebar (Ctrl+B)" : "Show sidebar (Ctrl+B)"}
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

        <button
          type="button"
          className="workspace-chip"
          onClick={() => setPalette("workspace")}
          title={project ? `${project.root}\nSwitch workspace` : "Switch workspace"}
          aria-haspopup="dialog"
        >
          {project ? <FolderGit2 size={13} aria-hidden="true" /> : <MessageSquare size={13} aria-hidden="true" />}
          <motion.span
            key={selectedProjectId ?? "general"}
            className="workspace-chip-name"
            initial={{ opacity: 0, y: 8 }}
            animate={{ opacity: 1, y: 0 }}
            transition={spring}
          >
            {project?.name ?? "General chat"}
          </motion.span>
          <ChevronsUpDown size={12} aria-hidden="true" />
        </button>
      </div>

      <nav className="titlebar-center" aria-label="Views">
        {NAV_ITEMS.map(({ id, label, Icon }) => (
          <button
            key={id}
            type="button"
            className={centerView === id ? "seg-btn on" : "seg-btn"}
            aria-current={centerView === id ? "page" : undefined}
            aria-label={label}
            onClick={() => setCenterView(id)}
          >
            {centerView === id && <motion.span layoutId="nav-pill" className="seg-pill" transition={spring} />}
            <Icon size={13} aria-hidden="true" />
            <span className="seg-label">{label}</span>
            {id === "mcp" && activeMcps > 0 && <span className="seg-badge">{activeMcps}</span>}
          </button>
        ))}
      </nav>

      <div className="titlebar-right" data-tauri-drag-region>
        <button type="button" className="icon-btn" onClick={toggleTheme} aria-label={themeLabel} title={themeLabel}>
          <motion.span
            key={theme}
            className="icon-swap"
            initial={{ rotate: -90, scale: 0.4 }}
            animate={{ rotate: 0, scale: 1 }}
            transition={spring}
          >
            {theme === "light" ? <Moon size={15} aria-hidden="true" /> : <Sun size={15} aria-hidden="true" />}
          </motion.span>
        </button>

        <button
          type="button"
          className="icon-btn"
          onClick={toggleRight}
          aria-expanded={rightOpen}
          aria-label={rightOpen ? "Hide inspector" : "Show inspector"}
          title={rightOpen ? "Hide inspector" : "Show inspector"}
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
          <button type="button" className="close" aria-label="Close window" onClick={() => win.close()}>
            <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true">
              <path d="M0 0l10 10M10 0L0 10" stroke="currentColor" strokeWidth="1.2" />
            </svg>
          </button>
        </div>
      </div>
    </header>
  );
}
