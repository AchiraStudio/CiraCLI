import { useEffect, useRef, useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import { Cpu, FolderTree, ListChecks, MessageSquare, Plug, Settings, Sparkles, TerminalSquare } from "lucide-react";
import { CenterView, usePick } from "../store";
import { spring } from "../ui/motion";
import { isRemote } from "../remote-bridge";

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

const DOCK_SPRING = { type: "spring" as const, stiffness: 420, damping: 32, mass: 0.8 };

export default function FloatingNav() {
  const { centerView, setCenterView, mcpServers, skills } = usePick("centerView", "setCenterView", "mcpServers", "skills");
  const [visible, setVisible] = useState(false);
  const hoveredRef = useRef(false);
  const focusedRef = useRef(false);
  const hideTimer = useRef<number | null>(null);
  const prevView = useRef<CenterView>(centerView);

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

  // Briefly peek the dock when the view changes programmatically (e.g. Command Palette).
  useEffect(() => {
    if (prevView.current === centerView) return;
    prevView.current = centerView;
    reveal();
    if (!hoveredRef.current && !focusedRef.current) {
      scheduleHide(1100);
    }
  }, [centerView]);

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
            aria-label="Views"
            onMouseEnter={onEnter}
            onMouseLeave={onLeave}
            initial={{ opacity: 0, y: 26, scale: 0.94 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={{ opacity: 0, y: 22, scale: 0.95, transition: { duration: 0.18, ease: [0.4, 0, 1, 1] } }}
            transition={DOCK_SPRING}
          >
            {NAV_ITEMS.map(({ id, label, Icon }) => {
              const active = centerView === id;
              return (
                <button
                  key={id}
                  type="button"
                  className={active ? "seg-btn floating-nav-btn on" : "seg-btn floating-nav-btn"}
                  aria-current={active ? "page" : undefined}
                  aria-label={label}
                  onClick={() => setCenterView(id)}
                >
                  {active && <motion.span layoutId="floating-nav-pill" className="seg-pill" transition={spring} />}
                  <Icon size={14} aria-hidden="true" />
                  <span className="seg-label">{label}</span>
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
