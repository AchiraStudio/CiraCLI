import { useEffect, useState } from "react";
import { api, errorMessage, FileEntry } from "../api";

function Node({ projectId, entry }: { projectId: string; entry: FileEntry }) {
  const [open, setOpen] = useState(false);
  return (
    <li>
      <button
        className="tree-row"
        onClick={() => entry.isDir && setOpen((o) => !o)}
        disabled={!entry.isDir}
      >
        <span className="tree-icon">{entry.isDir ? (open ? "\u25BE" : "\u25B8") : "\u00B7"}</span>
        {entry.name}
      </button>
      {open && <Dir projectId={projectId} rel={entry.relPath} />}
    </li>
  );
}

function Dir({ projectId, rel }: { projectId: string; rel: string }) {
  const [entries, setEntries] = useState<FileEntry[] | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    setEntries(null);
    setError(null);
    api.projectListDir(projectId, rel).then(setEntries, (e) => setError(errorMessage(e)));
  }, [projectId, rel]);

  if (error) return <div className="tree-note error">{error}</div>;
  if (!entries) return <div className="tree-note">Loading...</div>;
  if (entries.length === 0) return <div className="tree-note">Empty</div>;
  return (
    <ul className="tree">
      {entries.map((e) => (
        <Node key={e.relPath} projectId={projectId} entry={e} />
      ))}
    </ul>
  );
}

export default function FileTree({ projectId }: { projectId: string }) {
  return <Dir projectId={projectId} rel="" />;
}
