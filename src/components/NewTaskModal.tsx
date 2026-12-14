import { useState } from "react";
import { usePick } from "../store";
import { providerLabel } from "../labels";
import Modal from "./Modal";

const ROLES = [
  { id: "research", label: "Research", hint: "Investigates and explains. Changes nothing." },
  { id: "implement", label: "Implement", hint: "Makes the change and verifies it." },
  { id: "review", label: "Review", hint: "Reports concrete problems. Changes nothing." },
];

export default function NewTaskModal() {
  const { newTaskOpen, setNewTaskOpen, startTask, activeProvider, activeModel, projects, selectedProjectId, setModelModalOpen } =
    usePick(
      "newTaskOpen",
      "setNewTaskOpen",
      "startTask",
      "activeProvider",
      "activeModel",
      "projects",
      "selectedProjectId",
      "setModelModalOpen",
    );
  const [role, setRole] = useState("implement");
  const [prompt, setPrompt] = useState("");
  const [isolated, setIsolated] = useState(true);
  const [starting, setStarting] = useState(false);
  const project = projects.find((p) => p.id === selectedProjectId);

  async function submit(e: React.FormEvent) {
    e.preventDefault();
    const text = prompt.trim();
    if (!text || starting) return;
    setStarting(true);
    const title = text.replace(/\s+/g, " ").slice(0, 52);
    await startTask({ title, prompt: text, role, isolated: isolated && role === "implement" });
    setStarting(false);
    setPrompt("");
  }

  return (
    <Modal open={newTaskOpen && Boolean(project)} onClose={() => setNewTaskOpen(false)} className="update-modal" labelledBy="task-title">
      <form onSubmit={submit} className="task-form">
        <div>
          <h2 id="task-title">New agent task in {project?.name}</h2>
          <p className="muted-note">
            Runs in its own chat in the background, with {providerLabel(activeProvider)} {activeModel}.{" "}
            <button
              type="button"
              className="inline-link"
              onClick={() => {
                setNewTaskOpen(false);
                setModelModalOpen(true);
              }}
            >
              Change agent
            </button>
          </p>
        </div>

        <div className="role-row" role="radiogroup" aria-label="Role">
          {ROLES.map((r) => (
            <button
              key={r.id}
              type="button"
              role="radio"
              aria-checked={role === r.id}
              className={role === r.id ? "role-card on" : "role-card"}
              onClick={() => setRole(r.id)}
            >
              <strong>{r.label}</strong>
              <span>{r.hint}</span>
            </button>
          ))}
        </div>

        <label className="field">
          <span>What should it do?</span>
          <textarea rows={4} value={prompt} onChange={(e) => setPrompt(e.target.value)} data-autofocus required />
        </label>

        {role === "implement" && (
          <label className="check-row">
            <input type="checkbox" checked={isolated} onChange={(e) => setIsolated(e.target.checked)} />
            <span>
              Isolated workspace (a git worktree from the last commit), so parallel tasks cannot overwrite each other.
              Uncommitted changes are not included.
            </span>
          </label>
        )}

        <div className="form-footer">
          <button type="button" className="btn-ghost" onClick={() => setNewTaskOpen(false)}>
            Cancel
          </button>
          <button type="submit" className="btn-primary" disabled={!prompt.trim() || starting}>
            {starting ? "Starting..." : "Start task"}
          </button>
        </div>
      </form>
    </Modal>
  );
}
