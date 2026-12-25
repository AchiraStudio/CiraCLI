import { useEffect, useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import { ChevronRight, File } from "lucide-react";
import { api, errorMessage, FileEntry } from "../api";
import { spring } from "../ui/motion";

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
        type="button"
        className="tree-row"
        data-ctx-project={projectId}
        data-ctx-rel={entry.relPath}
        aria-expanded={entry.isDir ? open : undefined}
        onClick={() => {
          if (entry.isDir) setOpen((o) => !o);
          else onSelectFile?.(entry.relPath);
        }}
      >
        <motion.span className="tree-icon" animate={{ rotate: open ? 90 : 0 }} transition={spring}>
          {entry.isDir ? <ChevronRight size={12} aria-hidden="true" /> : <File size={11} aria-hidden="true" />}
        </motion.span>
        <span>{entry.name}</span>
      </button>
      <AnimatePresence initial={false}>
        {open && (
          <motion.div
            className="tree-branch"
            initial={{ height: 0, opacity: 0 }}
            animate={{ height: "auto", opacity: 1 }}
            exit={{ height: 0, opacity: 0 }}
            transition={spring}
          >
            <Dir projectId={projectId} rel={entry.relPath} onSelectFile={onSelectFile} />
          </motion.div>
        )}
      </AnimatePresence>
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
