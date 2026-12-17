/** Which chat the sidebar shows: any chat of this project, another one, or a general chat. */
import { useEffect, useRef, useState } from "react";
import { Check, ChevronDown, FolderGit2, MessageSquare, Plus } from "lucide-react";
import { usePick } from "../store";

export default function ChatPicker() {
  const { conversations, selectedConversationId, selectConversation, newChat, projects, selectedProjectId, selectProject, loadingChats } = usePick("conversations", "selectedConversationId", "selectConversation", "newChat", "projects", "selectedProjectId", "selectProject", "loadingChats");
  const [open, setOpen] = useState(false);
  const root = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!open) return;
    const away = (e: MouseEvent) => !root.current?.contains(e.target as Node) && setOpen(false);
    const escape = (e: KeyboardEvent) => e.key === "Escape" && setOpen(false);
    // A click in the editor never reaches this frame, but takes its focus.
    const blur = () => setOpen(false);
    window.addEventListener("mousedown", away);
    window.addEventListener("keydown", escape);
    window.addEventListener("blur", blur);
    return () => {
      window.removeEventListener("mousedown", away);
      window.removeEventListener("keydown", escape);
      window.removeEventListener("blur", blur);
    };
  }, [open]);

  const project = projects.find((p) => p.id === selectedProjectId);
  const chats = conversations.filter((c) => !c.archived);
  const current = chats.find((c) => c.id === selectedConversationId);
  const Scope = project ? FolderGit2 : MessageSquare;
  const scopes = [{ id: null as string | null, name: "General chat" }, ...projects];

  return (
    <div className="chat-picker" ref={root}>
      <button
        type="button"
        className={open ? "cselect-trigger open" : "cselect-trigger"}
        aria-haspopup="dialog"
        aria-expanded={open}
        title={project?.root ?? "General chat"}
        onClick={() => setOpen((v) => !v)}
      >
        <Scope size={13} className="chat-picker-icon" aria-hidden="true" />
        <span className="cselect-value">{current?.title ?? `New chat in ${project?.name ?? "General"}`}</span>
        <ChevronDown size={13} className="cselect-chevron" aria-hidden="true" />
      </button>

      {open && (
        <div className="cselect-menu chat-picker-menu" role="dialog" aria-label="Choose a chat">
          <div className="popover-label">Chats in {project?.name ?? "General"}</div>
          <button
            type="button"
            className="cselect-item"
            onClick={() => {
              newChat();
              setOpen(false);
            }}
          >
            <Plus size={13} aria-hidden="true" />
            <span className="cselect-item-label">New chat</span>
          </button>
          {chats.map((c) => (
            <button
              key={c.id}
              type="button"
              className={c.id === selectedConversationId ? "cselect-item selected" : "cselect-item"}
              aria-current={c.id === selectedConversationId}
              title={c.title}
              onClick={() => {
                void selectConversation(c.id);
                setOpen(false);
              }}
            >
              <span className="cselect-item-label">{c.title}</span>
              {c.id === selectedConversationId && <Check size={13} className="cselect-check" aria-hidden="true" />}
            </button>
          ))}
          {chats.length === 0 && <div className="chat-picker-empty">{loadingChats ? "Loading chats..." : "No chats here yet."}</div>}

          <div className="popover-label">Show chats from</div>
          {scopes.map(({ id, name }) => (
            // Stays open, so a chat can be picked right after.
            <button
              key={id ?? "general"}
              type="button"
              className={id === selectedProjectId ? "cselect-item selected" : "cselect-item"}
              aria-current={id === selectedProjectId}
              onClick={() => void selectProject(id)}
            >
              {id ? <FolderGit2 size={13} aria-hidden="true" /> : <MessageSquare size={13} aria-hidden="true" />}
              <span className="cselect-item-label">{name}</span>
              {id === selectedProjectId && <Check size={13} className="cselect-check" aria-hidden="true" />}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}
