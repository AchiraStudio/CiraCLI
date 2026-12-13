import { X } from "lucide-react";
import { useStore } from "../store";
import Modal from "./Modal";

export default function FilePreviewModal() {
  const { previewFile, closeFilePreview } = useStore();

  return (
    <Modal open={!!previewFile} onClose={closeFilePreview} className="file-modal" labelledBy="file-preview-title">
      {previewFile && (
        <>
          <div className="modal-head">
            <div className="modal-head-title">
              <strong id="file-preview-title">{previewFile.relPath}</strong>
              <span className="num-pill">
                {(previewFile.sizeBytes / 1024).toFixed(1)} KB
                {previewFile.truncated ? " (truncated)" : ""}
              </span>
            </div>
            <button type="button" className="icon-btn" onClick={closeFilePreview} aria-label="Close file preview">
              <X size={15} aria-hidden="true" />
            </button>
          </div>
          <pre className="modal-code" tabIndex={0}>
            {previewFile.content}
          </pre>
        </>
      )}
    </Modal>
  );
}
