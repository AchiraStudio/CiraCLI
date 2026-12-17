import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { motion } from "motion/react";
import {
  ChevronsUpDown,
  FolderGit2,
  Globe,
  MessageSquare,
  Moon,
  PanelLeft,
  PanelRight,
  Sun,
} from "lucide-react";
import { usePick } from "../store";
import { spring } from "../ui/motion";
import { isRemote } from "../remote-bridge";
import ModeSwitch from "./ModeSwitch";

const win = getCurrentWindow();

const APPS = {
  chat: { name: "CiraCLI", icon: "/icon.png" },
  code: { name: "CiraCode", icon: "/ciracode.png" },
};

export default function TitleBar() {
  const [maximized, setMaximized] = useState(false);
  const { projects, selectedProjectId, leftOpen, rightOpen, toggleLeft, toggleRight, setPalette, theme, toggleTheme, remoteStatus, setRemoteModalOpen } = usePick("projects", "selectedProjectId", "leftOpen", "rightOpen", "toggleLeft", "toggleRight", "setPalette", "theme", "toggleTheme", "remoteStatus", "setRemoteModalOpen");
  // Code has no CiraCLI sidebars to show or hide.
  const code = usePick("mode").mode === "code" && !isRemote;
  const app = code ? APPS.code : APPS.chat;
  // Over the editor's own title bar, match it rather than CiraCLI's theme.
  const editorTone = usePick("editorTone").editorTone;

  // The taskbar and Alt+Tab follow too.
  useEffect(() => {
    if (isRemote) return;
    void win.setTitle(app.name);
    fetch(app.icon)
      .then((response) => response.arrayBuffer())
      .then((icon) => win.setIcon(icon))
      .catch(() => {});
  }, [app]);

  useEffect(() => {
    const sync = () => win.isMaximized().then(setMaximized);
    sync();
    const unlisten = win.onResized(sync);
    return () => {
      unlisten.then((fn) => fn());
    };
  }, []);

  // Capture phase on `window`, so this runs before Tauri starts the drag.
  useEffect(() => {
    if (isRemote) return;
    const reset = (e: MouseEvent) => {
      if (e.button === 0 && (e.target as Element).hasAttribute?.("data-tauri-drag-region")) void invoke("window_drag_reset");
    };
    window.addEventListener("mousedown", reset, true);
    return () => window.removeEventListener("mousedown", reset, true);
  }, []);

  const project = projects.find((p) => p.id === selectedProjectId);
  const themeLabel = theme === "light" ? "Switch to dark mode" : "Switch to light mode";

  return (
    <header className="titlebar" data-tone={code ? (editorTone ?? undefined) : undefined} data-tauri-drag-region>
      <div className="titlebar-left" data-tauri-drag-region>
        {!code && <button
          type="button"
          className="icon-btn"
          onClick={toggleLeft}
          aria-expanded={leftOpen}
          aria-label={leftOpen ? "Hide sidebar" : "Show sidebar"}
          title={leftOpen ? "Hide sidebar (Ctrl+B)" : "Show sidebar (Ctrl+B)"}
        >
          <PanelLeft size={15} aria-hidden="true" />
        </button>}

        <div className="titlebar-brand" data-tauri-drag-region>
          <motion.img
            key={app.icon}
            className="brand-mark"
            src={app.icon}
            alt=""
            aria-hidden="true"
            draggable={false}
            data-tauri-drag-region
            initial={{ rotate: -90, scale: 0.6 }}
            animate={{ rotate: 0, scale: 1 }}
            transition={spring}
          />
          <span className="brand-name" data-tauri-drag-region>
            {app.name}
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

      <div className="titlebar-spacer" data-tauri-drag-region />

      <div className="titlebar-right" data-tauri-drag-region>
        {remoteStatus?.running && (
          <button
            type="button"
            className="rc-title-pill"
            onClick={() => setRemoteModalOpen(true)}
            title="Remote Control is active — click to view link"
          >
            <Globe size={12} aria-hidden="true" />
            <span>RC Live</span>
          </button>
        )}
        {!code && <button
          type="button"
          className="icon-btn"
          onClick={toggleRight}
          aria-expanded={rightOpen}
          aria-label={rightOpen ? "Hide inspector" : "Show inspector"}
          title={rightOpen ? "Hide inspector" : "Show inspector"}
        >
          <PanelRight size={15} aria-hidden="true" />
        </button>}

        {!isRemote && <ModeSwitch />}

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

        {isRemote ? <span className="rc-title-pill">Remote</span> : <div className="titlebar-controls">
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
        </div>}
      </div>
    </header>
  );
}
