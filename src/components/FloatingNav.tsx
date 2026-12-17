import { useEffect, useRef, useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import { Blocks, Bot, Bug, Cpu, Files, FolderTree, GitBranch, ListChecks, MessageSquare, Plug, Search, Settings, Sparkles, TerminalSquare } from "lucide-react";
import { CenterView, usePick } from "../store";
import { spring } from "../ui/motion";
import { isRemote } from "../remote-bridge";
import { tellEditor } from "./IdeStage";

type NavItem = { id: CenterView; label: string; Icon: typeof MessageSquare };
const NAV_ITEMS = ([
  { id: "chat", label: "Chat", Icon: MessageSquare },
  { id: "files", label: "Files", Icon: FolderTree },
  { id: "terminal", label: "Terminal", Icon: TerminalSquare },
  { id: "tasks", label: "Tasks", Icon: ListChecks },
  { id: "mcp", label: "MCP Hub", Icon: Plug },
  { id: "skills", label: "Skills", Icon: Sparkles },
  { id: "models", label: "Models", Icon: Cpu },
  { id: "settings", label: "Settings", Icon: Settings },
// A browser gets no terminal on this computer.
] as NavItem[]).filter((item) => !isRemote || item.id !== "terminal");

// In Code the same bar holds the editor's views, in place of the tabs its sidebar had.
const CODE_ITEMS: { id: string; label: string; Icon: typeof MessageSquare; command?: string }[] = [
  { id: "explorer", label: "Explorer", Icon: Files, command: "workbench.view.explorer" },
  { id: "search", label: "Search", Icon: Search, command: "workbench.view.search" },
  { id: "scm", label: "Git", Icon: GitBranch, command: "workbench.view.scm" },
  { id: "debug", label: "Run", Icon: Bug, command: "workbench.view.debug" },
  { id: "extensions", label: "Extensions", Icon: Blocks, command: "workbench.view.extensions" },
  { id: "terminal", label: "Terminal", Icon: TerminalSquare, command: "workbench.action.terminal.toggleTerminal" },
  { id: "assistant", label: "Assistant", Icon: Bot, command: "ciracli.openChat" },
  { id: "mcp", label: "MCP Hub", Icon: Plug },
];

const DOCK_SPRING = { type: "spring" as const, stiffness: 420, damping: 32, mass: 0.8 };

export default function FloatingNav() {
  const { mode, centerView, setCenterView, mcpServers, skills, editorTone } = usePick("mode", "centerView", "setCenterView", "mcpServers", "skills", "editorTone");
  const code = mode === "code" && !isRemote;
  const items: typeof CODE_ITEMS = code ? CODE_ITEMS : NAV_ITEMS;
  const [visible, setVisible] = useState(false);
  const hoveredRef = useRef(false);
  const focusedRef = useRef(false);
  const hideTimer = useRef<number | null>(null);
  const prevView = useRef(`${mode} ${centerView}`);

  const activeMcps = mcpServers.filter((m) => m.enabled).length;
  const activeSkills = skills.filter((s) => s.enabled).length;

  const cancelHide = () => {
    if (hideTimer.current !== null) {
      window.clearTimeout(hideTimer.current);
      hideTimer.current = null;
    }
  };

  const scheduleHide = (delay = 360) => {
    cancelHide();
    hideTimer.current = window.setTimeout(() => {
      if (!hoveredRef.current && !focusedRef.current) {
        setVisible(false);
      }
    }, delay);
  };

  const reveal = () => {
    cancelHide();
    setVisible(true);
  };

  const onEnter = () => {
    hoveredRef.current = true;
    reveal();
  };

  const onLeave = () => {
    hoveredRef.current = false;
    scheduleHide();
  };

  // Briefly peek the dock when the view or mode changes (e.g. Command Palette).
  useEffect(() => {
    const view = `${mode} ${centerView}`;
    if (prevView.current === view) return;
    prevView.current = view;
    reveal();
    if (!hoveredRef.current && !focusedRef.current) {
      scheduleHide(1100);
    }
  }, [mode, centerView]);

  useEffect(() => () => cancelHide(), []);

  return (
    <div
      className="floating-nav-zone"
      onFocusCapture={() => {
        focusedRef.current = true;
        reveal();
      }}
      onBlurCapture={(e) => {
        if (!e.currentTarget.contains(e.relatedTarget as Node | null)) {
          focusedRef.current = false;
          scheduleHide(260);
        }
      }}
    >
      <div
        className="floating-nav-trigger"
        onMouseEnter={onEnter}
        onMouseLeave={onLeave}
        aria-hidden="true"
      >
        <motion.div
          className="floating-nav-handle"
          animate={{ opacity: visible ? 0 : 0.6, scaleX: visible ? 0.5 : 1 }}
          transition={{ duration: 0.2 }}
        />
      </div>

      <AnimatePresence>
        {visible && (
          <motion.nav
            className="floating-nav"
            data-tone={code ? (editorTone ?? undefined) : undefined}
            aria-label="Views"
            onMouseEnter={onEnter}
            onMouseLeave={onLeave}
            initial={{ opacity: 0, y: 26, scale: 0.94 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={{ opacity: 0, y: 22, scale: 0.95, transition: { duration: 0.18, ease: [0.4, 0, 1, 1] } }}
            transition={DOCK_SPRING}
          >
            {items.map(({ id, label, Icon, command }) => {
              // The editor does not say which view it has open, so none is marked there.
              const active = !code && centerView === id;
              return (
                <button
                  key={id}
                  type="button"
                  className={active ? "seg-btn floating-nav-btn on" : "seg-btn floating-nav-btn"}
                  aria-current={active ? "page" : undefined}
                  aria-label={label}
                  onClick={() => (command ? tellEditor(command) : setCenterView(id as CenterView))}
                >
                  {active && <motion.span layoutId="floating-nav-pill" className="seg-pill" transition={spring} />}
                  <Icon size={14} aria-hidden="true" />
                  <span className={code && command ? "seg-label dock-short" : "seg-label"}>{label}</span>
                  {id === "mcp" && activeMcps > 0 && <span className="seg-badge">{activeMcps}</span>}
                  {id === "skills" && activeSkills > 0 && <span className="seg-badge">{activeSkills}</span>}
                </button>
              );
            })}
          </motion.nav>
        )}
      </AnimatePresence>
    </div>
  );
}
