import { useCallback, useEffect, useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import { ArrowDown, ArrowUp, ClipboardPaste, Copy, Eraser, Plus, Search, TerminalSquare, X } from "lucide-react";
import { api, errorMessage, TerminalInfo } from "../api";
import { listItem, spring } from "../ui/motion";
import TerminalView, { findInTerminal, pasteInto, terminals } from "./TerminalView";

export default function TerminalPanel({ projectId }: { projectId: string | null }) {
  const [tabs, setTabs] = useState<TerminalInfo[]>([]);
  const [active, setActive] = useState<string | null>(null);
  const [exited, setExited] = useState<Record<string, number | null>>({});
  const [error, setError] = useState<string | null>(null);
  const [query, setQuery] = useState("");
  const [found, setFound] = useState(true);

  // Recover sessions that are still alive in the backend (e.g. after a UI reload).
  useEffect(() => {
    api.terminalList().then(
      (all) => {
        const mine = all.filter((t) => t.projectId === projectId);
        setTabs(mine);
        setActive(mine[0]?.id ?? null);
      },
      (e) => setError(errorMessage(e)),
    );
  }, [projectId]);

  const onExit = useCallback((id: string, code: number | null) => {
    setExited((m) => ({ ...m, [id]: code }));
  }, []);

  async function newTab() {
    try {
      const info = await api.terminalOpen(projectId, 100, 30);
      setTabs((t) => [...t, info]);
      setActive(info.id);
      setError(null);
    } catch (e) {
      setError(errorMessage(e));
    }
  }

  async function closeTab(id: string) {
    await api.terminalClose(id).catch(() => {});
    setTabs((t) => {
      const rest = t.filter((x) => x.id !== id);
      if (active === id) setActive(rest[rest.length - 1]?.id ?? null);
      return rest;
    });
  }

  const current = () => (active ? terminals.get(active) : undefined);

  function find(backwards: boolean) {
    const term = current();
    if (term) setFound(findInTerminal(term, query, backwards));
  }

  function copy() {
    const selection = current()?.getSelection();
    if (selection) void navigator.clipboard.writeText(selection);
  }

  return (
    <div className="terminals">
      <div className="tabs">
        <AnimatePresence initial={false}>
          {tabs.map((t, i) => (
            <motion.div key={t.id} layout="position" {...listItem} className={t.id === active ? "tab active" : "tab"}>
              {t.id === active && <motion.span layoutId="term-pill" className="seg-pill" transition={spring} />}
              <button type="button" onClick={() => setActive(t.id)} aria-current={t.id === active || undefined}>
                Terminal {i + 1}
                {t.id in exited && <span className="exit-badge"> exited ({exited[t.id] ?? "?"})</span>}
              </button>
              <button type="button" className="mini-icon" aria-label={`Close terminal ${i + 1}`} onClick={() => closeTab(t.id)}>
                <X size={12} aria-hidden="true" />
              </button>
            </motion.div>
          ))}
        </AnimatePresence>
        <button type="button" className="icon-btn" aria-label="New terminal" title="New terminal" onClick={newTab}>
          <Plus size={14} aria-hidden="true" />
        </button>
        {tabs.length > 0 && (
          <div className="term-tools">
            <form
              className={found ? "term-find" : "term-find missing"}
              onSubmit={(e) => {
                e.preventDefault();
                find(true);
              }}
            >
              <Search size={12} aria-hidden="true" />
              <input
                value={query}
                placeholder="Find in output"
                aria-label="Find in output"
                onChange={(e) => {
                  setQuery(e.target.value);
                  setFound(true);
                }}
              />
              <button type="button" className="mini-icon" aria-label="Previous match" onClick={() => find(true)}>
                <ArrowUp size={12} aria-hidden="true" />
              </button>
              <button type="button" className="mini-icon" aria-label="Next match" onClick={() => find(false)}>
                <ArrowDown size={12} aria-hidden="true" />
              </button>
            </form>
            <button type="button" className="icon-btn" aria-label="Copy selection" title="Copy (Ctrl+Shift+C)" onClick={copy}>
              <Copy size={13} aria-hidden="true" />
            </button>
            <button
              type="button"
              className="icon-btn"
              aria-label="Paste"
              title="Paste (Ctrl+Shift+V)"
              onClick={() => {
                const term = current();
                if (term) void pasteInto(term).catch((e) => setError(errorMessage(e)));
              }}
            >
              <ClipboardPaste size={13} aria-hidden="true" />
            </button>
            <button type="button" className="icon-btn" aria-label="Clear" title="Clear" onClick={() => current()?.clear()}>
              <Eraser size={13} aria-hidden="true" />
            </button>
          </div>
        )}
      </div>
      {error && (
        <div className="term-error" role="alert">
          {error}
        </div>
      )}
      <div className="terminal-area">
        {tabs.length === 0 && (
          <div className="term-empty">
            <TerminalSquare size={26} aria-hidden="true" />
            <p>No terminal open. A shell starts in {projectId ? "this project folder" : "your home folder"}.</p>
            <button type="button" className="btn-primary" onClick={newTab}>
              <Plus size={14} aria-hidden="true" />
              Open terminal
            </button>
          </div>
        )}
        {tabs.map((t) => (
          <TerminalView key={t.id} id={t.id} active={t.id === active} onExit={onExit} />
        ))}
      </div>
    </div>
  );
}
