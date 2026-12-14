/** The task board: what is planned, running, waiting for review and done. */
import { useCallback, useEffect, useState } from "react";
import { Check, ListChecks, MessageSquare, Pencil, Play, Plus, ScanSearch, Sparkles, Trash2, Undo2, X } from "lucide-react";
import { errorMessage } from "../api";
import { accept, approve, onBoardChange, plan, reject, requestChanges, reviewByAgent, startTask } from "../orchestrate";
import { usePick } from "../store";
import { BoardTask, BoardTaskInput, TaskState, tools } from "../tools-api";
import Modal from "./Modal";
import CustomSelect from "./CustomSelect";

const COLUMNS: { title: string; states: TaskState[] }[] = [
  { title: "Proposed", states: ["draft"] },
  { title: "Queued", states: ["ready"] },
  { title: "Running", states: ["running"] },
  { title: "Needs review", states: ["review", "failed"] },
  { title: "Done", states: ["accepted", "rejected"] },
];

const PRIORITY = ["", "High", "Normal", "Low"];

function emptyTask(projectId: string): BoardTaskInput {
  return {
    projectId,
    title: "",
    description: "",
    acceptance: "",
    role: "implement",
    priority: 2,
    dependsOn: [],
    isolated: true,
  };
}

function TaskForm({
  value,
  others,
  onClose,
  onSaved,
}: {
  value: BoardTaskInput | null;
  others: BoardTask[];
  onClose: () => void;
  onSaved: () => void;
}) {
  const { showError } = usePick("showError");
  const [form, setForm] = useState<BoardTaskInput | null>(value);
  useEffect(() => setForm(value), [value]);
  if (!form) return null;
  const set = (patch: Partial<BoardTaskInput>) => setForm({ ...form, ...patch });

  async function save(e: React.FormEvent) {
    e.preventDefault();
    try {
      await tools.taskSave(form!);
      onSaved();
      onClose();
    } catch (error) {
      showError(errorMessage(error));
    }
  }

  return (
    <Modal open={Boolean(value)} onClose={onClose} className="update-modal" labelledBy="board-form-title">
      <form className="task-form" onSubmit={save}>
        <h2 id="board-form-title">{form.id ? "Edit task" : "New task"}</h2>
        <label className="field">
          <span>Title</span>
          <input value={form.title} onChange={(e) => set({ title: e.target.value })} data-autofocus required />
        </label>
        <label className="field">
          <span>What to do</span>
          <textarea rows={3} value={form.description} onChange={(e) => set({ description: e.target.value })} />
        </label>
        <label className="field">
          <span>Done when (one check per line)</span>
          <textarea rows={3} value={form.acceptance} onChange={(e) => set({ acceptance: e.target.value })} />
        </label>
        <div className="form-grid">
          <label className="field">
            <span>Role</span>
            <CustomSelect
              value={form.role}
              onChange={(role) => set({ role })}
              options={[
                { value: "implement", label: "Implement" },
                { value: "research", label: "Research" },
                { value: "review", label: "Review" },
              ]}
            />
          </label>
          <label className="field">
            <span>Priority</span>
            <CustomSelect
              value={String(form.priority)}
              onChange={(v) => set({ priority: Number(v) })}
              options={[
                { value: "1", label: "High" },
                { value: "2", label: "Normal" },
                { value: "3", label: "Low" },
              ]}
            />
          </label>
        </div>
        {others.length > 0 && (
          <fieldset className="depends">
            <legend>Starts after these are accepted</legend>
            {others.map((t) => (
              <label key={t.id} className="check-row">
                <input
                  type="checkbox"
                  checked={form.dependsOn.includes(t.id)}
                  onChange={(e) =>
                    set({
                      dependsOn: e.target.checked
                        ? [...form.dependsOn, t.id]
                        : form.dependsOn.filter((id) => id !== t.id),
                    })
                  }
                />
                <span>{t.title}</span>
              </label>
            ))}
          </fieldset>
        )}
        {form.role === "implement" && (
          <label className="check-row">
            <input type="checkbox" checked={form.isolated} onChange={(e) => set({ isolated: e.target.checked })} />
            <span>Isolated workspace (a git worktree), so parallel tasks cannot overwrite each other.</span>
          </label>
        )}
        <div className="form-footer">
          <button type="button" className="btn-ghost" onClick={onClose}>
            Cancel
          </button>
          <button type="submit" className="btn-primary" disabled={!form.title.trim()}>
            Save
          </button>
        </div>
      </form>
    </Modal>
  );
}

function Card({
  task,
  tasks,
  onEdit,
  onChanged,
}: {
  task: BoardTask;
  tasks: BoardTask[];
  onEdit: () => void;
  onChanged: () => void;
}) {
  const { selectConversation, setCenterView, showError } = usePick("selectConversation", "setCenterView", "showError");
  const [feedback, setFeedback] = useState<string | null>(null);
  const [confirmRemove, setConfirmRemove] = useState(false);
  const waiting = task.dependsOn
    .map((id) => tasks.find((t) => t.id === id))
    .filter((t): t is BoardTask => Boolean(t) && t!.state !== "accepted");

  async function remove() {
    if (!confirmRemove) return setConfirmRemove(true);
    try {
      await tools.taskRemove(task.id);
      onChanged();
    } catch (error) {
      showError(errorMessage(error));
    }
  }

  return (
    <article className={`board-card ${task.state}`}>
      <header>
        <strong>{task.title}</strong>
        <span className={task.priority === 1 ? "tiny-tag accent" : "tiny-tag"}>{PRIORITY[task.priority]}</span>
      </header>
      {task.description && <p>{task.description}</p>}
      {task.acceptance && <p className="board-accept">Done when: {task.acceptance}</p>}
      <div className="board-meta">
        <span>{task.role}</span>
        {task.state === "failed" && <span className="danger-note">failed</span>}
        {task.state === "rejected" && <span>rejected</span>}
        {waiting.length > 0 && <span>after {waiting.map((t) => t.title).join(", ")}</span>}
      </div>
      <div className="board-actions">
        {task.conversationId && (
          <button
            type="button"
            className="chip-btn"
            onClick={() => {
              setCenterView("chat");
              void selectConversation(task.conversationId!);
            }}
          >
            <MessageSquare size={12} aria-hidden="true" />
            Open chat
          </button>
        )}
        {task.state === "draft" && (
          <button type="button" className="chip-btn" onClick={() => void approve(task.projectId, [task.id])}>
            <Play size={12} aria-hidden="true" />
            Approve
          </button>
        )}
        {task.state === "failed" && (
          <button type="button" className="chip-btn" onClick={() => void startTask(task)}>
            <Play size={12} aria-hidden="true" />
            Retry
          </button>
        )}
        {task.state === "review" && (
          <>
            <button type="button" className="chip-btn" onClick={() => void accept(task)}>
              <Check size={12} aria-hidden="true" />
              Accept
            </button>
            <button type="button" className="chip-btn" onClick={() => setFeedback(feedback === null ? "" : null)}>
              <Undo2 size={12} aria-hidden="true" />
              Ask for changes
            </button>
            <button type="button" className="chip-btn" onClick={() => void reviewByAgent(task)}>
              <ScanSearch size={12} aria-hidden="true" />
              Agent review
            </button>
            <button type="button" className="chip-btn danger" onClick={() => void reject(task)}>
              <X size={12} aria-hidden="true" />
              Reject
            </button>
          </>
        )}
        {(task.state === "draft" || task.state === "ready") && (
          <button type="button" className="chip-btn" onClick={onEdit}>
            <Pencil size={12} aria-hidden="true" />
            Edit
          </button>
        )}
        {task.state !== "running" && (
          <button
            type="button"
            className={confirmRemove ? "chip-btn danger" : "chip-btn"}
            onClick={() => void remove()}
            onBlur={() => setConfirmRemove(false)}
          >
            <Trash2 size={12} aria-hidden="true" />
            {confirmRemove ? "Remove?" : "Remove"}
          </button>
        )}
      </div>
      {feedback !== null && (
        <form
          className="board-feedback"
          onSubmit={(e) => {
            e.preventDefault();
            void requestChanges(task, feedback);
            setFeedback(null);
          }}
        >
          <textarea
            rows={2}
            value={feedback}
            autoFocus
            placeholder="What should change?"
            onChange={(e) => setFeedback(e.target.value)}
          />
          <button type="submit" className="btn-primary" disabled={!feedback.trim()}>
            Send
          </button>
        </form>
      )}
    </article>
  );
}

export default function TasksView() {
  const { projects, selectedProjectId, openFolder, showError, activeRuns } = usePick(
    "projects",
    "selectedProjectId",
    "openFolder",
    "showError",
    "activeRuns",
  );
  const project = projects.find((p) => p.id === selectedProjectId);
  const [tasks, setTasks] = useState<BoardTask[]>([]);
  const [editing, setEditing] = useState<BoardTaskInput | null>(null);
  const [goal, setGoal] = useState("");
  const [planning, setPlanning] = useState(false);

  const load = useCallback(() => {
    if (!selectedProjectId) return setTasks([]);
    tools.taskList(selectedProjectId).then(setTasks, (error) => showError(errorMessage(error)));
  }, [selectedProjectId, showError]);

  useEffect(() => {
    load();
    return onBoardChange(load);
  }, [load, activeRuns]);

  if (!project) {
    return (
      <div className="view-empty">
        <ListChecks size={28} aria-hidden="true" />
        <h2>Tasks belong to a project</h2>
        <p>Open a folder to plan work and hand it to agents.</p>
        <button type="button" className="btn-primary" onClick={openFolder}>
          Open folder
        </button>
      </div>
    );
  }

  const drafts = tasks.filter((t) => t.state === "draft");

  async function makePlan(e: React.FormEvent) {
    e.preventDefault();
    if (!goal.trim() || planning) return;
    setPlanning(true);
    const text = goal.trim();
    setGoal("");
    await plan(project!.id, text);
    setPlanning(false);
  }

  return (
    <div className="board-view">
      <header className="board-head">
        <div>
          <h1>Tasks in {project.name}</h1>
          <p>Agents propose and do the work. You approve the plan and accept each result.</p>
        </div>
        <div className="board-head-actions">
          {drafts.length > 1 && (
            <button type="button" className="btn-ghost" onClick={() => void approve(project.id, drafts.map((t) => t.id))}>
              <Check size={14} aria-hidden="true" />
              Approve all {drafts.length}
            </button>
          )}
          <button type="button" className="btn-primary" onClick={() => setEditing(emptyTask(project.id))}>
            <Plus size={14} aria-hidden="true" />
            New task
          </button>
        </div>
      </header>
      <form className="board-plan" onSubmit={makePlan}>
        <Sparkles size={14} aria-hidden="true" />
        <input
          value={goal}
          onChange={(e) => setGoal(e.target.value)}
          placeholder="Describe a goal and a planner will break it into tasks"
          aria-label="Goal to plan"
        />
        <button type="submit" className="chip-btn" disabled={!goal.trim() || planning}>
          {planning ? "Planning..." : "Plan it"}
        </button>
      </form>
      <div className="board-columns">
        {COLUMNS.map((column) => {
          const inColumn = tasks.filter((t) => column.states.includes(t.state));
          return (
            <section key={column.title} className="board-column" aria-label={column.title}>
              <h2>
                {column.title} <span>{inColumn.length}</span>
              </h2>
              {inColumn.map((task) => (
                <Card
                  key={task.id}
                  task={task}
                  tasks={tasks}
                  onChanged={load}
                  onEdit={() => setEditing({ ...task })}
                />
              ))}
            </section>
          );
        })}
      </div>
      <TaskForm
        value={editing}
        others={tasks.filter((t) => t.id !== editing?.id && t.state !== "rejected")}
        onClose={() => setEditing(null)}
        onSaved={load}
      />
    </div>
  );
}
