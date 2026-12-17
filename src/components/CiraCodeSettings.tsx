import { useEffect, useState } from "react";
import { Code2, RefreshCw } from "lucide-react";
import { phaseText } from "../ide";
import { usePick } from "../store";
import { AppSettings, tools } from "../tools-api";

/** Installing, updating and going back a version of the editor. */
export default function CiraCodeSettings() {
  const { ciracode, ciracodeAction } = usePick("ciracode", "ciracodeAction");
  const [settings, setSettings] = useState<AppSettings | null>(null);

  useEffect(() => {
    tools.settingsGet().then(setSettings, () => {});
  }, []);

  if (!ciracode?.supported || !settings) return null;
  const busy = ciracode.phase !== "idle";
  const { installed, latest, staged, previous, running } = ciracode;

  return (
    <section className="surface-card">
      <div className="card-head">
        <div>
          <h2>
            <Code2 size={14} aria-hidden="true" /> CiraCode
          </h2>
          <p className="card-sub">
            {installed
              ? `Version ${installed}${running ? ", running" : ""}.`
              : "The editor built from Code - OSS. Not installed yet."}
            {staged && ` ${staged} is ready and applies the next time CiraCode starts.`}
            {installed && latest === installed && " Up to date."}
          </p>
        </div>
        {installed && (
          <button type="button" className="btn-ghost" disabled={busy} onClick={() => void ciracodeAction("check")}>
            <RefreshCw size={13} aria-hidden="true" />
            Check now
          </button>
        )}
      </div>
      <p className="card-sub" role="status">
        {phaseText(ciracode)}
      </p>
      {ciracode.error && <p className="card-sub ciracode-error">{ciracode.error}</p>}
      <label className="check-row">
        <input
          type="checkbox"
          checked={settings.ciracodeAutoUpdate}
          onChange={(e) => {
            const next = { ...settings, ciracodeAutoUpdate: e.target.checked };
            setSettings(next);
            void tools.settingsSet(next);
          }}
        />
        <span>Download updates by themselves. They apply the next time CiraCode starts.</span>
      </label>
      <div className="ciracode-actions">
        {!installed && (
          <button type="button" className="btn-primary" disabled={busy} onClick={() => void ciracodeAction("install")}>
            Install CiraCode
          </button>
        )}
        {running && (
          <button type="button" className="btn-ghost" onClick={() => void ciracodeAction("close")}>
            Stop CiraCode
          </button>
        )}
        {previous && (
          <button
            type="button"
            className="btn-ghost"
            disabled={busy || running}
            title={running ? "Stop CiraCode first" : undefined}
            onClick={() => void ciracodeAction("rollback")}
          >
            Go back to {previous}
          </button>
        )}
      </div>
    </section>
  );
}
