import { useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import {
  Check,
  FolderPlus,
  MessageSquare,
  Pencil,
  Pin,
  Plug,
  Plus,
  Search,
  Trash2,
  X,
} from "lucide-react";
import { useStore } from "../store";

function shortProvider(p: string) {
  if (p === "agy") return "agy";
  if (p === "claude_code") return "Claude";
  if (p === "gemini_cli") return "Gemini";
  if (p === "codex") return "Codex";
  if (p === "opencode") return "OpenCode";
  return p;
}

export default function LeftBar() {
  const {
    bootstrapping,
    projects,
    selectedProjectId,
    registerProject,
    selectProject,
    updateProject,
    removeProject,
    conversations,
    selectedConversationId,
    newChat,
    selectConversation,
    renameConversation,
    deleteConversation,
    providers,
    setCenterView,
    mcpServers,
  } = useStore();

  const [query, setQuery] = useState("");
  const [editingId, setEditingId] = useState<string | null>(null);
  const [editTitle, setEditTitle] = useState("");
  const q = query.trim().toLowerCase();

  async function handleOpenFolder() {
    const path = await open({ directory: true, multiple: false, title: "Open project folder" });
    if (typeof path === "string") await registerProject(path);
  }

  async function commitRename(id: string) {
    if (editTitle.trim()) await renameConversation(id, editTitle);
    setEditingId(null);
  }

  const filteredProjects = projects.filter(
    (p) => !q || p.name.toLowerCase().includes(q) || p.root.toLowerCase().includes(q),
  );
  const pinned = filteredProjects.filter((p) => p.pinned);
  const recent = filteredProjects.filter((p) => !p.pinned);

  const filteredChats = conversations.filter(
    (c) => !q || c.title.toLowerCase().includes(q) || c.provider.toLowerCase().includes(q),
  );

  const installedCount = providers.filter((p) => p.installed).length;
  const activeMcps = mcpServers.filter((m) => m.enabled).length;

  const renderProjectRow = (p: (typeof projects)[number]) => (
    <li key={p.id} className={p.id === selectedProjectId ? "mod-row active" : "mod-row"}>
      <button
        type="button"
        className="mod-row-main"
        onClick={() => selectProject(p.id)}
        title={p.root}
      >
        <span className="mod-row-title">{p.name}</span>
        <span className="mod-row-sub">{p.root}</span>
      </button>
      <div className="mod-row-actions">
        <button
          type="button"
          className={`mini-icon ${p.pinned ? "pinned" : ""}`}
          aria-label={p.pinned ? `Unpin ${p.name}` : `Pin ${p.name}`}
          onClick={() => updateProject(p.id, { pinned: !p.pinned })}
        >
          <Pin size={12} aria-hidden="true" />
        </button>
        <button
          type="button"
          className="mini-icon danger"
          aria-label={`Remove ${p.name}`}
          onClick={() => removeProject(p.id)}
        >
          <X size={12} aria-hidden="true" />
        </button>
      </div>
    </li>
  );

  return (
    <aside className="left-bar" aria-label="Projects and chat history">
      <div className="left-top">
        <div className="search-field">
          <label htmlFor="left-search" className="sr-only">
            Search chats and projects
          </label>
          <Search size={13} aria-hidden="true" className="muted-icon" />
          <input
            id="left-search"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Filter chats or projects..."
          />
          {query && (
            <button
              type="button"
              className="mini-icon"
              onClick={() => setQuery("")}
              aria-label="Clear search"
            >
              <X size={12} aria-hidden="true" />
            </button>
          )}
        </div>

        <button type="button" className="new-chat-btn" onClick={newChat}>
          <Plus size={15} aria-hidden="true" />
          <span>New chat</span>
        </button>
      </div>

      <div className="left-scroll">
        <section className="panel-module">
          <div className="module-head">
            <h2 className="module-title">Projects</h2>
            <button
              type="button"
              className="chip-btn"
              onClick={handleOpenFolder}
              title="Open project folder"
            >
              <FolderPlus size={12} aria-hidden="true" />
              <span>Open</span>
            </button>
          </div>

          {bootstrapping ? (
            <div className="module-empty">Loading projects...</div>
          ) : filteredProjects.length === 0 ? (
            <div className="module-empty">
              {q ? "No matching projects." : "No projects open yet. Click Open to register a folder."}
            </div>
          ) : (
            <ul className="mod-list">
              {pinned.map(renderProjectRow)}
              {recent.map(renderProjectRow)}
            </ul>
          )}
        </section>

        <section className="panel-module">
          <div className="module-head">
            <h2 className="module-title">Past Chats</h2>
            <span className="module-count">{filteredChats.length}</span>
          </div>

          {bootstrapping ? (
            <div className="module-empty">Loading conversations...</div>
          ) : filteredChats.length === 0 ? (
            <div className="module-empty">
              {q ? "No matching chats." : "No conversations yet. Start a new chat above."}
            </div>
          ) : (
            <ul className="mod-list">
              {filteredChats.map((c) => {
                const isEditing = editingId === c.id;
                return (
                  <li
                    key={c.id}
                    className={c.id === selectedConversationId ? "mod-row active" : "mod-row"}
                  >
                    {isEditing ? (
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
                          onKeyDown={(e) => {
                            if (e.key === "Escape") setEditingId(null);
                          }}
                        />
                        <button type="submit" className="mini-icon" aria-label="Save title">
                          <Check size={12} aria-hidden="true" />
                        </button>
                      </form>
                    ) : (
                      <>
                        <button
                          type="button"
                          className="mod-row-main"
                          onClick={() => selectConversation(c.id)}
                          title={c.title}
                        >
                          <span className="chat-row-top">
                            <MessageSquare size={12} aria-hidden="true" className="muted-icon" />
                            <span className="mod-row-title">{c.title}</span>
                          </span>
                          <span className="chat-row-meta">
                            <span className="tiny-tag">{shortProvider(c.provider)}</span>
                            <span>{c.messageCount} msgs</span>
                          </span>
                        </button>
                        <div className="mod-row-actions">
                          <button
                            type="button"
                            className="mini-icon"
                            aria-label={`Rename ${c.title}`}
                            onClick={() => {
                              setEditingId(c.id);
                              setEditTitle(c.title);
                            }}
                          >
                            <Pencil size={12} aria-hidden="true" />
                          </button>
                          <button
                            type="button"
                            className="mini-icon danger"
                            aria-label={`Delete ${c.title}`}
                            onClick={() => deleteConversation(c.id)}
                          >
                            <Trash2 size={12} aria-hidden="true" />
                          </button>
                        </div>
                      </>
                    )}
                  </li>
                );
              })}
            </ul>
          )}
        </section>
      </div>

      <div className="panel-module compact">
        <button type="button" className="footer-pill" onClick={() => setCenterView("mcp")}>
          <Plug size={14} aria-hidden="true" className="accent-icon" />
          <div className="footer-pill-text">
            <span className="footer-title">CLI &amp; MCP Hub</span>
            <span className="footer-sub">
              {installedCount} CLI ready, {activeMcps} MCP active
            </span>
          </div>
        </button>
      </div>
    </aside>
  );
}
