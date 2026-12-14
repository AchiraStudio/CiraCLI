/** Branch, pull and push for the open project. */
import { useCallback, useEffect, useState } from "react";
import { ArrowDownToLine, ArrowUpFromLine, GitBranch, Plus } from "lucide-react";
import { errorMessage } from "../api";
import { usePick } from "../store";
import { Branches, tools } from "../tools-api";
import CustomSelect from "./CustomSelect";

export default function GitBar({ projectId }: { projectId: string }) {
  const { gitChanges, refreshGitStatus, showError } = usePick("gitChanges", "refreshGitStatus", "showError");
  const [branches, setBranches] = useState<Branches | null>(null);
  const [newName, setNewName] = useState<string | null>(null);
  const [confirm, setConfirm] = useState<"pull" | "push" | null>(null);
  const [busy, setBusy] = useState(false);
  const [report, setReport] = useState("");

  const load = useCallback(() => {
    tools.gitBranches(projectId).then(setBranches, (e) => showError(errorMessage(e)));
  }, [projectId, showError]);

  useEffect(load, [load, gitChanges.length]);

  async function act(action: () => Promise<unknown>) {
    setBusy(true);
    setReport("");
    try {
      const result = await action();
      if (typeof result === "string") setReport(result.trim() || "Done.");
      await refreshGitStatus();
      load();
    } catch (e) {
      showError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  }

  function sync(direction: "pull" | "push") {
    if (confirm !== direction) return setConfirm(direction);
    setConfirm(null);
    void act(() => tools.gitSync(projectId, direction));
  }

  if (!branches) return null;

  return (
    <section className="surface-card git-bar">
      <div className="git-bar-row">
        <GitBranch size={14} aria-hidden="true" />
        <CustomSelect
          compact
          value={branches.current}
          disabled={busy}
          aria-label="Branch"
          onChange={(branch) => void act(() => tools.gitSwitch(projectId, branch, false))}
          options={[
            ...(!branches.all.includes(branches.current)
              ? [{ value: branches.current, label: branches.current }]
              : []),
            ...branches.all.map((name) => ({ value: name, label: name })),
          ]}
        />
        {newName === null ? (
          <button type="button" className="chip-btn" disabled={busy} onClick={() => setNewName("")}>
            <Plus size={12} aria-hidden="true" />
            New branch
          </button>
        ) : (
          <form
            className="git-bar-row"
            onSubmit={(e) => {
              e.preventDefault();
              const name = newName.trim();
              setNewName(null);
              if (name) void act(() => tools.gitSwitch(projectId, name, true));
            }}
          >
            <input
              value={newName}
              autoFocus
              placeholder="branch name"
              aria-label="New branch name"
              onChange={(e) => setNewName(e.target.value)}
              onKeyDown={(e) => e.key === "Escape" && setNewName(null)}
            />
            <button type="submit" className="chip-btn">
              Create
            </button>
          </form>
        )}
        <span className="git-bar-state">
          {branches.upstream ? `${branches.upstream}: ${branches.ahead} ahead, ${branches.behind} behind` : "not published"}
        </span>
        <button
          type="button"
          className={confirm === "pull" ? "btn-primary" : "btn-ghost"}
          disabled={busy || !branches.upstream}
          onClick={() => sync("pull")}
          onBlur={() => setConfirm(null)}
        >
          <ArrowDownToLine size={13} aria-hidden="true" />
          {confirm === "pull" ? "Confirm pull" : "Pull"}
        </button>
        <button
          type="button"
          className={confirm === "push" ? "btn-primary" : "btn-ghost"}
          disabled={busy}
          onClick={() => sync("push")}
          onBlur={() => setConfirm(null)}
        >
          <ArrowUpFromLine size={13} aria-hidden="true" />
          {confirm === "push" ? "Confirm push" : "Push"}
        </button>
      </div>
      {report && <pre className="git-report">{report}</pre>}
    </section>
  );
}
