/** CiraCLI's own updates: check by hand, watch the download, restart into it. */
import { ArrowUpCircle, RefreshCw } from "lucide-react";
import { useUpdater } from "../updater";
import { SwitchSetting } from "./SettingRow";

export default function AppUpdate() {
  const { status, version, nextVersion, progress, error, auto, setAuto, check, download, setOpen } = useUpdater();
  const busy = status === "checking" || status === "downloading" || status === "installing";

  return (
    <section className="surface-card">
      <div className="card-head">
        <div>
          <h2>
            <ArrowUpCircle size={14} aria-hidden="true" /> CiraCLI
          </h2>
          <p className="card-sub">{version ? `Version ${version}` : "Development build"}</p>
        </div>
        <button type="button" className="btn-ghost" onClick={() => void check(true)} disabled={busy}>
          <RefreshCw size={13} aria-hidden="true" className={status === "checking" ? "spin" : ""} />
          Check now
        </button>
      </div>
      <div role="status">
        {status === "checking" && <p className="card-sub">Checking for a new version...</p>}
        {status === "current" && <p className="card-sub">You are up to date.</p>}
        {status === "available" && (
          <p className="card-sub">
            {nextVersion} is available.{" "}
            <button type="button" className="inline-link" onClick={() => void download()}>
              Download it
            </button>
          </p>
        )}
        {status === "downloading" && (
          <>
            <p className="card-sub">
              Downloading {nextVersion}: {progress}%
            </p>
            <div className="quota-bar">
              <div className="quota-fill" style={{ width: `${progress}%` }} />
            </div>
          </>
        )}
        {status === "ready" && (
          <p className="card-sub">
            {nextVersion} is downloaded.{" "}
            <button type="button" className="inline-link" onClick={() => setOpen(true)}>
              Install it
            </button>
          </p>
        )}
        {status === "installing" && <p className="card-sub">Installing {nextVersion}...</p>}
        {status === "error" && <p className="task-bar-error">The update failed: {error}</p>}
      </div>
      <div className="setting-list">
        <SwitchSetting
          label="Download updates in the background"
          hint="CiraCLI asks before it restarts to install one."
          checked={auto}
          onChange={setAuto}
        />
      </div>
    </section>
  );
}
