/** Full-text search over the project's files and its chats. */
import { useEffect, useState } from "react";
import { MessageSquare, Search } from "lucide-react";
import { errorMessage } from "../api";
import { usePick } from "../store";
import { FileHit, MessageHit, tools } from "../tools-api";

export default function SearchPanel({ projectId }: { projectId: string }) {
  const { openFilePreview, selectConversation, setCenterView, showError } = usePick(
    "openFilePreview",
    "selectConversation",
    "setCenterView",
    "showError",
  );
  const [query, setQuery] = useState("");
  const [files, setFiles] = useState<FileHit[]>([]);
  const [chats, setChats] = useState<MessageHit[]>([]);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    const text = query.trim();
    if (text.length < 2) {
      setFiles([]);
      setChats([]);
      setBusy(false);
      return;
    }
    let stale = false;
    setBusy(true);
    const timer = setTimeout(() => {
      Promise.all([tools.searchFiles(projectId, text), tools.searchMessages(projectId, text)]).then(
        ([foundFiles, foundChats]) => {
          if (stale) return;
          setFiles(foundFiles);
          setChats(foundChats);
          setBusy(false);
        },
        (e) => {
          if (stale) return;
          setBusy(false);
          showError(errorMessage(e));
        },
      );
    }, 250);
    return () => {
      stale = true;
      clearTimeout(timer);
    };
  }, [query, projectId, showError]);

  const nothing = !busy && query.trim().length >= 2 && files.length === 0 && chats.length === 0;

  return (
    <section className="surface-card">
      <label className="search-box">
        <Search size={14} aria-hidden="true" />
        <input
          type="search"
          value={query}
          autoFocus
          onChange={(e) => setQuery(e.target.value)}
          placeholder="Search file contents and chats"
          aria-label="Search"
        />
      </label>
      {busy && <p className="muted-note">Searching...</p>}
      {nothing && <p className="muted-note">No matches.</p>}
      {chats.length > 0 && (
        <>
          <h2>Chats</h2>
          <ul className="search-hits">
            {chats.map((hit, i) => (
              <li key={`${hit.conversationId}-${i}`}>
                <button
                  type="button"
                  onClick={() => {
                    setCenterView("chat");
                    void selectConversation(hit.conversationId);
                  }}
                >
                  <strong>
                    <MessageSquare size={12} aria-hidden="true" /> {hit.title}
                  </strong>
                  <span>{hit.snippet}</span>
                </button>
              </li>
            ))}
          </ul>
        </>
      )}
      {files.length > 0 && (
        <>
          <h2>Files</h2>
          <ul className="search-hits">
            {files.map((hit) => (
              <li key={hit.path}>
                <button type="button" onClick={() => openFilePreview(hit.path)}>
                  <strong>{hit.path}</strong>
                  <span>{hit.snippet}</span>
                </button>
              </li>
            ))}
          </ul>
        </>
      )}
    </section>
  );
}
