import { useCallback, useEffect, useState } from "react";
import { api, errorMessage, TerminalInfo } from "../api";
import TerminalView from "./TerminalView";

export default function TerminalPanel({ projectId }: { projectId: string | null }) {
  const [tabs, setTabs] = useState<TerminalInfo[]>([]);
  const [active, setActive] = useState<string | null>(null);
  const [exited, setExited] = useState<Record<string, number | null>>({});
  const [error, setError] = useState<string | null>(null);

  // Recover sessions that are still alive in the backend (e.g. after a UI reload).
  useEffect(() => {
    api.terminalList().then((all) => {
      const mine = all.filter((t) => t.projectId === projectId);
      setTabs(mine);
      setActive(mine[0]?.id ?? null);
    });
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

  return (
    <div className="terminals">
      <div className="tabs">
        {tabs.map((t, i) => (
          <div key={t.id} className={t.id === active ? "tab active" : "tab"}>
            <button onClick={() => setActive(t.id)}>
              Terminal {i + 1}
              {t.id in exited && <span className="exit-badge"> exited ({exited[t.id] ?? "?"})</span>}
            </button>
            <button className="icon-btn" aria-label="Close terminal" onClick={() => closeTab(t.id)}>
              &times;
            </button>
          </div>
        ))}
        <button className="icon-btn new-tab" aria-label="New terminal" onClick={newTab}>
          +
        </button>
      </div>
      {error && <div className="banner error">{error}</div>}
      <div className="terminal-area">
        {tabs.length === 0 && (
          <div className="empty-box">
            No terminals open. Press <strong>+</strong> to launch an interactive shell
            {projectId ? " in this project folder." : " in your home folder."}
          </div>
        )}
        {tabs.map((t) => (
          <TerminalView key={t.id} id={t.id} active={t.id === active} onExit={onExit} />
        ))}
      </div>
    </div>
  );
}
