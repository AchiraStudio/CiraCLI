import { useEffect } from "react";
import { ArrowUpCircle } from "lucide-react";
import { useUpdater } from "../updater";
import { useStore } from "../store";
import Markdown from "./Markdown";
import Modal from "./Modal";

export default function UpdateModal() {
  const { status, version, nextVersion, notes, progress, error, open, setOpen, install, download, start } =
    useUpdater();
  const running = useStore((s) => Object.keys(s.activeRuns).length);
  useEffect(() => start(), [start]);

  const busy = status === "installing" || status === "downloading";
  return (
    <Modal open={open} onClose={() => setOpen(false)} className="update-modal" labelledBy="update-title">
      <div className="update-head">
        <ArrowUpCircle size={22} aria-hidden="true" />
        <div>
          <h2 id="update-title">{status === "ready" ? "Update ready" : "Update available"}</h2>
          <p className="muted-note">
            CiraCLI {nextVersion}
            {version && `, you have ${version}`}
          </p>
        </div>
      </div>
      {notes.trim() && (
        <div className="update-notes">
          <Markdown text={notes} />
        </div>
      )}
      {status === "downloading" && (
        <div className="quota-bar" role="progressbar" aria-valuenow={progress} aria-valuemin={0} aria-valuemax={100}>
          <div className="quota-fill" style={{ width: `${progress}%` }} />
        </div>
      )}
      {error && <p className="task-bar-error">{error}</p>}
      {running > 0 && status === "ready" && (
        <p className="muted-note">
          {running} {running === 1 ? "run is" : "runs are"} still working. Restarting now stops {running === 1 ? "it" : "them"}.
        </p>
      )}
      <div className="form-footer">
        <button type="button" className="btn-ghost" onClick={() => setOpen(false)}>
          Later
        </button>
        <button
          type="button"
          className="btn-primary"
          data-autofocus
          disabled={busy}
          onClick={status === "ready" ? install : download}
        >
          {status === "installing"
            ? "Installing..."
            : status === "downloading"
              ? `Downloading ${progress}%`
              : status === "ready"
                ? "Restart and update"
                : "Download"}
        </button>
      </div>
    </Modal>
  );
}
