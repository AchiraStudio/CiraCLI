import { useEffect } from "react";
import { X } from "lucide-react";
import { useStore } from "../store";

export default function FilePreviewModal() {
  const { previewFile, closeFilePreview } = useStore();

  useEffect(() => {
    if (!previewFile) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") closeFilePreview();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [previewFile, closeFilePreview]);

  if (!previewFile) return null;

  return (
    <div className="modal-scrim" onClick={closeFilePreview} role="presentation">
      <div
        className="file-modal"
        role="dialog"
        aria-modal="true"
        aria-labelledby="file-preview-title"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="modal-head">
          <div className="modal-head-title">
            <strong id="file-preview-title">{previewFile.relPath}</strong>
            <span className="num-pill">
              {(previewFile.sizeBytes / 1024).toFixed(1)} KB
              {previewFile.truncated ? " (truncated)" : ""}
            </span>
          </div>
          <button
            type="button"
            className="icon-btn"
            onClick={closeFilePreview}
            aria-label="Close file preview"
          >
            <X size={15} aria-hidden="true" />
          </button>
        </div>
        <pre className="modal-code">{previewFile.content}</pre>
      </div>
    </div>
  );
}
