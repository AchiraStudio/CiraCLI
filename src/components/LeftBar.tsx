import { useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import {
  Archive,
  ArchiveRestore,
  Check,
  ChevronRight,
  Cpu,
  ListTodo,
  FolderPlus,
  MessageSquare,
  Pencil,
  Pin,
  Plug,
  Plus,
  Search,
  Sparkles,
  Trash2,
  X,
} from "lucide-react";
import { Conversation, Project } from "../api";
import { usePick } from "../store";
import { shortProvider } from "../labels";
import { listItem, spring } from "../ui/motion";

const DAY = 86_400_000;

function timeAgo(iso: string) {
  const at = new Date(iso.includes("T") ? iso : iso.replace(" ", "T") + "Z").getTime();
  if (Number.isNaN(at)) return "";
  const minutes = Math.floor((Date.now() - at) / 60_000);
  if (minutes < 1) return "now";
  if (minutes < 60) return `${minutes}m`;
  if (minutes < 1440) return `${Math.floor(minutes / 60)}h`;
  return `${Math.floor(minutes / 1440)}d`;
}

function groupByDay(chats: Conversation[]) {
  const today = new Date();
  today.setHours(0, 0, 0, 0);
  const groups: [string, Conversation[]][] = [
    ["Today", []],
    ["Yesterday", []],
    ["Earlier", []],
  ];
  for (const c of chats) {
    const at = new Date(c.updatedAt).getTime();
    const i = at >= today.getTime() ? 0 : at >= today.getTime() - DAY ? 1 : 2;
    groups[i][1].push(c);
  }
  return groups.filter(([, list]) => list.length > 0);
}

/** The highlight slides between rows instead of jumping. */
const Highlight = ({ id }: { id: string }) => (
  <motion.span layoutId={id} className="row-highlight" transition={spring} />
);

function Confirm({ text, action, onYes, onNo }: { text: string; action: string; onYes: () => void; onNo: () => void }) {
  return (
    <div
      className="row-confirm"
      role="alertdialog"
      aria-label={text}
      onKeyDown={(e) => e.key === "Escape" && onNo()}
    >
      <span>{text}</span>
      <div>
        <button type="button" className="chip-btn" autoFocus onClick={onNo}>
          Keep
        </button>
        <button type="button" className="chip-btn danger" onClick={onYes}>
          {action}
        </button>
      </div>
    </div>
  );
}

export default function LeftBar() {
  const { bootstrapping, loadingChats, projects, selectedProjectId, openFolder, selectProject, updateProject, removeProject, conversations, selectedConversationId, activeRuns, newChat, selectConversation, renameConversation, archiveConversation, deleteConversation, setPalette, setCenterView, providers, mcpServers, skills, setNewTaskOpen } = usePick("bootstrapping", "loadingChats", "projects", "selectedProjectId", "openFolder", "selectProject", "updateProject", "removeProject", "conversations", "selectedConversationId", "activeRuns", "newChat", "selectConversation", "renameConversation", "archiveConversation", "deleteConversation", "setPalette", "setCenterView", "providers", "mcpServers", "skills", "setNewTaskOpen");

  const [query, setQuery] = useState("");
  const [editingId, setEditingId] = useState<string | null>(null);
  const [editTitle, setEditTitle] = useState("");
  const [confirmId, setConfirmId] = useState<string | null>(null);
  const [showArchived, setShowArchived] = useState(false);
  const [showProjects, setShowProjects] = useState(() => {
    try {
      return localStorage.getItem("ciracli.showProjects") !== "0";
    } catch {
      return true;
    }
  });
  const toggleProjects = () => {
    try {
      localStorage.setItem("ciracli.showProjects", showProjects ? "0" : "1");
    } catch {}
    setShowProjects(!showProjects);
  };
  const q = query.trim().toLowerCase();

  const project = projects.find((p) => p.id === selectedProjectId);
  const shownProjects = projects
    .filter((p) => !q || p.name.toLowerCase().includes(q) || p.root.toLowerCase().includes(q))
    .sort((a, b) => Number(b.pinned) - Number(a.pinned));
  const matching = conversations.filter(
    (c) => !q || c.title.toLowerCase().includes(q) || c.provider.toLowerCase().includes(q),
  );
  const live = matching.filter((c) => !c.archived);
  const archived = matching.filter((c) => c.archived);
  const installedCount = providers.filter((p) => p.installed).length;
  const activeMcps = mcpServers.filter((s) => s.enabled).length;
  const activeSkills = skills.filter((s) => s.enabled).length;

  async function commitRename(id: string) {
    if (editTitle.trim()) await renameConversation(id, editTitle);
    setEditingId(null);
  }

  const projectRow = (p: Project) => (
    <motion.li key={p.id} layout="position" {...listItem}>
      {confirmId === p.id ? (
        <Confirm
          text={`Remove ${p.name} and its chats? Files stay on disk.`}
          action="Remove"
          onNo={() => setConfirmId(null)}
          onYes={() => removeProject(p.id)}
        />
      ) : (
        <div className={p.id === selectedProjectId ? "mod-row active" : "mod-row"}>
          {p.id === selectedProjectId && <Highlight id="workspace-row" />}
          <button
            type="button"
            className="mod-row-main"
            onClick={() => selectProject(p.id)}
            aria-current={p.id === selectedProjectId || undefined}
            title={p.root}
          >
            <span className="ws-row">
              <span className="ws-avatar" aria-hidden="true">
                {p.name.slice(0, 1).toUpperCase()}
              </span>
              <span className="mod-row-title">{p.name}</span>
            </span>
          </button>
          <div className="mod-row-actions">
            <button
              type="button"
              className={p.pinned ? "mini-icon pinned" : "mini-icon"}
              aria-label={p.pinned ? `Unpin ${p.name}` : `Pin ${p.name}`}
              aria-pressed={p.pinned}
              onClick={() => updateProject(p.id, { pinned: !p.pinned })}
            >
              <Pin size={12} aria-hidden="true" />
            </button>
            <button
              type="button"
              className="mini-icon danger"
              aria-label={`Remove ${p.name}`}
              onClick={() => setConfirmId(p.id)}
            >
              <X size={12} aria-hidden="true" />
            </button>
          </div>
        </div>
      )}
    </motion.li>
  );

  const chatRow = (c: Conversation) => (
    <motion.li key={c.id} layout="position" {...listItem}>
      {confirmId === c.id ? (
        <Confirm
          text={`Delete "${c.title}"? This cannot be undone.`}
          action="Delete"
          onNo={() => setConfirmId(null)}
          onYes={() => deleteConversation(c.id)}
        />
      ) : editingId === c.id ? (
        <form
          className="inline-rename"
          onSubmit={(e) => {
            e.preventDefault();
            commitRename(c.id);
          }}
        >
          <label htmlFor={`rename-${c.id}`} className="sr-only">
            Chat title
          </label>
          <input
            id={`rename-${c.id}`}
            value={editTitle}
            onChange={(e) => setEditTitle(e.target.value)}
            autoFocus
            onKeyDown={(e) => e.key === "Escape" && setEditingId(null)}
          />
          <button type="submit" className="mini-icon" aria-label="Save title">
            <Check size={13} aria-hidden="true" />
          </button>
        </form>
      ) : (
        <div className={c.id === selectedConversationId ? "mod-row active" : "mod-row"}>
          {c.id === selectedConversationId && <Highlight id="chat-row" />}
          <button
            type="button"
            className="mod-row-main"
            onClick={() => selectConversation(c.id)}
            aria-current={c.id === selectedConversationId || undefined}
            title={`${c.title}\n${shortProvider(c.provider)}, ${c.messageCount} messages`}
          >
            <span className="chat-row-top">
              <span className="mod-row-title">{c.title}</span>
              {c.role && <span className="chat-role">{c.role}</span>}
              {activeRuns[c.id] ? (
                <span className="chat-when">
                  <i className="run-dot running" aria-hidden="true" />
                  <span className="sr-only">running</span>
                </span>
              ) : (
                <span className="chat-when">{timeAgo(c.updatedAt)}</span>
              )}
            </span>
          </button>
          <div className="mod-row-actions">
            <button
              type="button"
              className="mini-icon"
              aria-label={`Rename ${c.title}`}
              title="Rename"
              onClick={() => {
                setEditingId(c.id);
                setEditTitle(c.title);
              }}
            >
              <Pencil size={12} aria-hidden="true" />
            </button>
            <button
              type="button"
              className="mini-icon"
              aria-label={`${c.archived ? "Restore" : "Archive"} ${c.title}`}
              title={c.archived ? "Restore" : "Archive"}
              onClick={() => archiveConversation(c.id, !c.archived)}
            >
              {c.archived ? <ArchiveRestore size={12} aria-hidden="true" /> : <Archive size={12} aria-hidden="true" />}
            </button>
            <button
              type="button"
              className="mini-icon danger"
              aria-label={`Delete ${c.title}`}
              title="Delete"
              onClick={() => setConfirmId(c.id)}
            >
              <Trash2 size={12} aria-hidden="true" />
            </button>
          </div>
        </div>
      )}
    </motion.li>
  );

  const skeleton = (
    <div className="skeleton" role="status">
      <span className="sr-only">Loading</span>
      <i />
      <i />
      <i />
    </div>
  );

  return (
    <aside className="left-bar" aria-label="Workspaces and chats">
      <div className="left-top">
        <div className="new-row">
          <button type="button" className="new-chat-btn" onClick={newChat} title="New chat (Ctrl+N)">
            <Plus size={15} aria-hidden="true" />
            <span>New chat</span>
          </button>
          {project && (
            <button
              type="button"
              className="new-task-btn"
              onClick={() => setNewTaskOpen(true)}
              title="New agent task: research, implement or review"
              aria-label="New agent task"
            >
              <ListTodo size={15} aria-hidden="true" />
            </button>
          )}
        </div>

        <div className="search-field">
          <label htmlFor="left-search" className="sr-only">
            Filter chats and projects
          </label>
          <Search size={13} aria-hidden="true" className="muted-icon" />
          <input id="left-search" value={query} onChange={(e) => setQuery(e.target.value)} placeholder="Filter" />
          {query ? (
            <button type="button" className="mini-icon" onClick={() => setQuery("")} aria-label="Clear filter">
              <X size={12} aria-hidden="true" />
            </button>
          ) : (
            <button
              type="button"
              className="kbd-btn"
              onClick={() => setPalette("all")}
              title="Command palette (Ctrl+K)"
            >
              <kbd>Ctrl K</kbd>
            </button>
          )}
        </div>
      </div>

      <div className="left-scroll">
        <section className="side-section">
          <div className="module-head">
            <h2 className="module-title">
              <button type="button" className="section-toggle" onClick={toggleProjects} aria-expanded={showProjects || Boolean(q)}>
                <ChevronRight size={12} aria-hidden="true" className={showProjects || q ? "acc-chev open" : "acc-chev"} />
                Workspaces
                <span className="section-count">{projects.length}</span>
              </button>
            </h2>
            <button
              type="button"
              className="mini-icon"
              onClick={openFolder}
              title="Open a folder as a project"
              aria-label="Open a folder as a project"
            >
              <FolderPlus size={14} aria-hidden="true" />
            </button>
          </div>

          <ul className="mod-list">
            <li>
              <div className={selectedProjectId === null ? "mod-row active" : "mod-row"}>
                {selectedProjectId === null && <Highlight id="workspace-row" />}
                <button
                  type="button"
                  className="mod-row-main"
                  onClick={() => selectProject(null)}
                  aria-current={selectedProjectId === null || undefined}
                >
                  <span className="ws-row">
                    <span className="ws-avatar" aria-hidden="true">
                      <MessageSquare size={12} />
                    </span>
                    <span className="mod-row-title">General chat</span>
                  </span>
                </button>
              </div>
            </li>
            <AnimatePresence initial={false}>
              {shownProjects
                .filter((p) => showProjects || q || p.id === selectedProjectId)
                .map(projectRow)}
            </AnimatePresence>
          </ul>
          {bootstrapping
            ? skeleton
            : shownProjects.length === 0 && (
                <div className="module-empty">
                  {q ? "No matching projects." : "Open a folder to let an agent work on it."}
                </div>
              )}
        </section>

        <section className="side-section">
          <div className="module-head">
            <h2 className="module-title">Chats in {project ? project.name : "General"}</h2>
          </div>

          {bootstrapping || loadingChats ? (
            skeleton
          ) : live.length === 0 ? (
            <div className="module-empty">
              {q ? "No matching chats." : "No chats here yet. Your first message starts one."}
            </div>
          ) : (
            groupByDay(live).map(([label, chats]) => (
              <div key={label}>
                <h3 className="day-label">{label}</h3>
                <ul className="mod-list">
                  <AnimatePresence initial={false}>{chats.map(chatRow)}</AnimatePresence>
                </ul>
              </div>
            ))
          )}

          {archived.length > 0 && (
            <>
              <button
                type="button"
                className="archived-toggle"
                aria-expanded={showArchived}
                onClick={() => setShowArchived((v) => !v)}
              >
                <ChevronRight size={13} aria-hidden="true" />
                Archived ({archived.length})
              </button>
              {showArchived && (
                <ul className="mod-list">
                  <AnimatePresence initial={false}>{archived.map(chatRow)}</AnimatePresence>
                </ul>
              )}
            </>
          )}
        </section>
      </div>

      <nav className="side-footer side-nav" aria-label="Tools">
        <button type="button" onClick={() => setCenterView("mcp")} title={`${activeMcps} MCP servers enabled`}>
          <Plug size={14} aria-hidden="true" />
          MCP
        </button>
        <button type="button" onClick={() => setCenterView("skills")} title={`${activeSkills} skills enabled`}>
          <Sparkles size={14} aria-hidden="true" />
          Skills
        </button>
        <button type="button" onClick={() => setCenterView("models")} title={`${installedCount} agents ready`}>
          <Cpu size={14} aria-hidden="true" />
          Models
        </button>
      </nav>
    </aside>
  );
}
