import { MutableRefObject, useEffect, useRef, useState } from "react";
import { Copy, Eye, FolderOpen, Pencil, X } from "lucide-react";
import { errorMessage, FilePreview } from "../api";
import { usePick, useStore } from "../store";
import { tools } from "../tools-api";
import Markdown from "./Markdown";
import Modal from "./Modal";

function Body({
  file,
  projectId,
  onClose,
  closer,
}: {
  file: FilePreview;
  projectId: string | null;
  onClose: () => void;
  /** Lets Escape and the backdrop ask before dropping edits too. */
  closer: MutableRefObject<() => void>;
}) {
  const { showError } = usePick("showError");
  const [draft, setDraft] = useState<string | null>(null);
  const [rendered, setRendered] = useState(/\.(md|markdown)$/i.test(file.relPath));
  const [discard, setDiscard] = useState(false);
  const [copied, setCopied] = useState("");
  const dirty = draft !== null && draft !== file.content;

  useEffect(() => {
    if (!copied) return;
    const timer = setTimeout(() => setCopied(""), 1500);
    return () => clearTimeout(timer);
  }, [copied]);

  const fail = (e: unknown) => showError(errorMessage(e));

  async function copy(label: string, text: () => Promise<string> | string) {
    try {
      await navigator.clipboard.writeText(await text());
      setCopied(label);
    } catch (e) {
      fail(e);
    }
  }

  async function save() {
    if (!projectId || draft === null) return;
    try {
      const saved = await tools.writeFile(projectId, file.relPath, draft);
      useStore.setState({ previewFile: saved });
      setDraft(null);
      await useStore.getState().refreshGitStatus();
    } catch (e) {
      fail(e);
    }
  }

  function close() {
    if (dirty && !discard) return setDiscard(true);
    onClose();
  }
  closer.current = close;

  return (
    <>
      <div className="modal-head">
        <div className="modal-head-title">
          <strong id="file-preview-title">{file.relPath}</strong>
          {!file.image && (
            <span className="num-pill">
              {(file.sizeBytes / 1024).toFixed(1)} KB
              {file.truncated ? " (truncated)" : ""}
            </span>
          )}
        </div>
        <div className="file-actions">
          {projectId && (
            <>
              <button type="button" className="chip-btn" onClick={() => void tools.reveal(projectId, file.relPath).catch(fail)}>
                <FolderOpen size={12} aria-hidden="true" />
                Reveal
              </button>
              <button type="button" className="chip-btn" onClick={() => void copy("path", () => file.relPath)}>
                <Copy size={12} aria-hidden="true" />
                {copied === "path" ? "Copied" : "Path"}
              </button>
              <button
                type="button"
                className="chip-btn"
                onClick={() => void copy("full", () => tools.fullPath(projectId, file.relPath))}
              >
                <Copy size={12} aria-hidden="true" />
                {copied === "full" ? "Copied" : "Full path"}
              </button>
            </>
          )}
          {!file.image && draft === null && /\.(md|markdown)$/i.test(file.relPath) && (
            <button type="button" className="chip-btn" onClick={() => setRendered((r) => !r)}>
              <Eye size={12} aria-hidden="true" />
              {rendered ? "Source" : "Preview"}
            </button>
          )}
          {projectId && !file.image && !file.truncated && draft === null && (
            <button type="button" className="chip-btn" onClick={() => setDraft(file.content)}>
              <Pencil size={12} aria-hidden="true" />
              Edit
            </button>
          )}
          {draft !== null && (
            <>
              <button type="button" className="chip-btn" onClick={() => setDraft(null)}>
                Cancel
              </button>
              <button type="button" className="btn-primary" disabled={!dirty} onClick={() => void save()}>
                Save
              </button>
            </>
          )}
          <button
            type="button"
            className={discard ? "chip-btn danger" : "icon-btn"}
            onClick={close}
            aria-label="Close file preview"
          >
            <X size={15} aria-hidden="true" />
            {discard && "Discard edits?"}
          </button>
        </div>
      </div>
      {file.image ? (
        <div className="file-image" data-ctx-rel={file.relPath}>
          <img src={file.image} alt={file.relPath} />
        </div>
      ) : draft !== null ? (
        <textarea
          className="modal-code file-editor"
          value={draft}
          spellCheck={false}
          autoFocus
          aria-label={`Contents of ${file.relPath}`}
          onChange={(e) => {
            setDraft(e.target.value);
            setDiscard(false);
          }}
        />
      ) : rendered ? (
        <div className="file-markdown" tabIndex={0}>
          <Markdown text={file.content} />
        </div>
      ) : (
        <pre className="modal-code" tabIndex={0}>
          {file.content}
        </pre>
      )}
    </>
  );
}

export default function FilePreviewModal() {
  const { previewFile, closeFilePreview, selectedProjectId } = usePick(
    "previewFile",
    "closeFilePreview",
    "selectedProjectId",
  );
  const closer = useRef(closeFilePreview);

  return (
    <Modal open={!!previewFile} onClose={() => closer.current()} className="file-modal" labelledBy="file-preview-title">
      {previewFile && (
        <Body
          key={previewFile.relPath}
          file={previewFile}
          projectId={selectedProjectId}
          onClose={closeFilePreview}
          closer={closer}
        />
      )}
    </Modal>
  );
}
