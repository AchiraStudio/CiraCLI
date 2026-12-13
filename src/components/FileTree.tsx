import { useEffect, useState } from "react";
import { api, errorMessage, FileEntry } from "../api";

interface Props {
  projectId: string;
  onSelectFile?: (relPath: string) => void;
}

function Node({
  projectId,
  entry,
  onSelectFile,
}: {
  projectId: string;
  entry: FileEntry;
  onSelectFile?: (relPath: string) => void;
}) {
  const [open, setOpen] = useState(false);
  return (
    <li>
      <button
        className="tree-row"
        onClick={() => {
          if (entry.isDir) setOpen((o) => !o);
          else onSelectFile?.(entry.relPath);
        }}
      >
        <span className="tree-icon">{entry.isDir ? (open ? "\u25BE" : "\u25B8") : "\u00B7"}</span>
        <span>{entry.name}</span>
      </button>
      {open && <Dir projectId={projectId} rel={entry.relPath} onSelectFile={onSelectFile} />}
    </li>
  );
}

function Dir({
  projectId,
  rel,
  onSelectFile,
}: {
  projectId: string;
  rel: string;
  onSelectFile?: (relPath: string) => void;
}) {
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
        <Node key={e.relPath} projectId={projectId} entry={e} onSelectFile={onSelectFile} />
      ))}
    </ul>
  );
}

export default function FileTree({ projectId, onSelectFile }: Props) {
  return <Dir projectId={projectId} rel="" onSelectFile={onSelectFile} />;
}
