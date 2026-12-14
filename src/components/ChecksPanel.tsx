/** The project's build and test commands, run on demand with their output. */
import { useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { Play, Square } from "lucide-react";
import { errorMessage } from "../api";
import { usePick } from "../store";
import { CheckCommand, CheckResult, tools } from "../tools-api";

const KEEP = 800;

export default function ChecksPanel({ projectId }: { projectId: string }) {
  const { showError } = usePick("showError");
  const [checks, setChecks] = useState<CheckCommand[] | null>(null);
  const [running, setRunning] = useState<string | null>(null);
  const [result, setResult] = useState<CheckResult | null>(null);
  const [output, setOutput] = useState<string[]>([]);
  const end = useRef<HTMLPreElement>(null);

  useEffect(() => {
    tools.checks(projectId).then(setChecks, (e) => showError(errorMessage(e)));
    const unlisten = listen<{ projectId: string; line: string }>("check:output", ({ payload }) => {
      if (payload.projectId === projectId) setOutput((lines) => [...lines.slice(1 - KEEP), payload.line]);
    });
    return () => {
      void unlisten.then((stop) => stop());
    };
  }, [projectId, showError]);

  useEffect(() => {
    end.current?.scrollTo(0, end.current.scrollHeight);
  }, [output]);

  async function run(label: string) {
    setRunning(label);
    setResult(null);
    setOutput([]);
    try {
      setResult(await tools.checkRun(projectId, label));
    } catch (e) {
      showError(errorMessage(e));
    } finally {
      setRunning(null);
    }
  }

  return (
    <section className="surface-card">
      <div className="card-head">
        <div>
          <h2>Build and test</h2>
          <p className="card-sub">
            Found from the project's files. Add your own under Context, Controls, in any chat of this project.
          </p>
        </div>
        {running && (
          <button type="button" className="btn-ghost" onClick={() => void tools.checkStop(projectId)}>
            <Square size={13} aria-hidden="true" />
            Stop
          </button>
        )}
      </div>
      {checks?.length === 0 && <p className="muted-note">No build or test commands were found.</p>}
      {checks?.map((check) => (
        <div key={check.label} className="settings-row">
          <span>
            <strong>{check.label}</strong> <code>{check.command}</code>
          </span>
          <button type="button" className="chip-btn" disabled={running !== null} onClick={() => void run(check.label)}>
            <Play size={12} aria-hidden="true" />
            {running === check.label ? "Running..." : "Run"}
          </button>
        </div>
      ))}
      {result && (
        <p className={result.ok ? "check-result ok" : "check-result failed"} role="status">
          {result.label} {result.ok ? "passed" : `failed${result.code === null ? "" : ` with code ${result.code}`}`} in{" "}
          {result.seconds} s
        </p>
      )}
      {output.length > 0 && (
        <pre className="check-output" ref={end} tabIndex={0}>
          {output.join("\n")}
        </pre>
      )}
    </section>
  );
}
