import { useEffect, useState } from "react";
import {
  Bookmark,
  BookOpen,
  Check,
  FileCode2,
  FolderOpen,
  GitBranch,
  GitCommitHorizontal,
  GitCompare,
  History,
  Pin,
  Plus,
  RefreshCw,
  RotateCcw,
  Trash2,
  Waypoints,
  Play,
  Search,
} from "lucide-react";
import GitBar from "./GitBar";
import SearchPanel from "./SearchPanel";
import ChecksPanel from "./ChecksPanel";
import { tools } from "../tools-api";
import GraphView from "./GraphView";
import { api, errorMessage, ProjectKnowledge } from "../api";
import { usePick } from "../store";
import FileTree from "./FileTree";

function DiffLines({ diff }: { diff: string }) {
  const lines = diff.split("\n");
  return (
    <pre className="diff-pre">
      {lines.map((line, i) => {
        const cls =
          line.startsWith("+") && !line.startsWith("+++")
            ? "diff-line add"
            : line.startsWith("-") && !line.startsWith("---")
              ? "diff-line del"
              : line.startsWith("@@")
                ? "diff-line hunk"
                : "diff-line";
        return (
          <div key={i} className={cls}>
            {line || " "}
          </div>
        );
      })}
    </pre>
  );
}

const KNOWLEDGE_KINDS = [
  { id: "architecture", label: "Architecture" },
  { id: "decision", label: "Decision" },
  { id: "convention", label: "Convention" },
  { id: "note", label: "Note" },
];

export default function FilesView() {
  const { projects, selectedProjectId, projectStats, projectKnowledge, gitChanges, gitCheckpoints, filesTab, reviewFile, setFilesTab, setReviewFile, refreshGitStatus, refreshCheckpoints, createCheckpoint, restoreCheckpoint, discardGitFile, upsertKnowledge, removeKnowledge, updateProject, openFilePreview, openFolder, showError } = usePick("projects", "selectedProjectId", "projectStats", "projectKnowledge", "gitChanges", "gitCheckpoints", "filesTab", "reviewFile", "setFilesTab", "setReviewFile", "refreshGitStatus", "refreshCheckpoints", "createCheckpoint", "restoreCheckpoint", "discardGitFile", "upsertKnowledge", "removeKnowledge", "updateProject", "openFilePreview", "openFolder", "showError");

  const project = projects.find((p) => p.id === selectedProjectId);
  const staged = gitChanges.filter((g) => g.staged).length;

  // Diff & Commit state
  const [diffText, setDiffText] = useState("");
  const [loadingDiff, setLoadingDiff] = useState(false);
  const [commitMsg, setCommitMsg] = useState("");
  const [confirmCommit, setConfirmCommit] = useState(false);
  const [committing, setCommitting] = useState(false);
  const [confirmDiscard, setConfirmDiscard] = useState<string | null>(null);

  // Checkpoints state
  const [cpLabel, setCpLabel] = useState("");
  const [confirmRestore, setConfirmRestore] = useState<string | null>(null);

  // Project Intelligence state
  const [instructions, setInstructions] = useState(project?.instructions ?? "");
  const [showNoteForm, setShowNoteForm] = useState(false);
  const [editingNoteId, setEditingNoteId] = useState<string | undefined>(undefined);
  const [noteTitle, setNoteTitle] = useState("");
  const [noteKind, setNoteKind] = useState("architecture");
  const [noteContent, setNoteContent] = useState("");
  const [notePinned, setNotePinned] = useState(true);
  const [confirmDelNote, setConfirmDelNote] = useState<string | null>(null);

  useEffect(() => {
    setInstructions(project?.instructions ?? "");
    setDiffText("");
    setConfirmCommit(false);
    setConfirmDiscard(null);
    setConfirmRestore(null);
  }, [project?.id, project?.instructions]);

  // Automatically load diff when entering Change Review with a target file or when changes exist.
  useEffect(() => {
    if (!project || !project.isGit || filesTab !== "review") return;
    if (gitChanges.length === 0) {
      setDiffText("");
      return;
    }
    const target =
      reviewFile && gitChanges.some((g) => g.relPath === reviewFile)
        ? reviewFile
        : reviewFile === null && gitChanges.length <= 15
          ? null
          : gitChanges[0]?.relPath ?? null;
    void inspectDiff(target);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [project?.id, filesTab, reviewFile, gitChanges.length]);

  async function inspectDiff(rel: string | null) {
    if (!project) return;
    setReviewFile(rel);
    setLoadingDiff(true);
    try {
      const text = await api.projectGitDiff(project.id, rel);
      setDiffText(text);
    } catch (e) {
      showError(errorMessage(e));
    } finally {
      setLoadingDiff(false);
    }
  }

  async function stage(rel: string | null, on: boolean) {
    if (!project) return;
    try {
      await tools.gitStage(project.id, rel, on);
      await refreshGitStatus();
    } catch (e) {
      showError(errorMessage(e));
    }
  }

  async function handleCommit() {
    if (!project || !commitMsg.trim()) return;
    setCommitting(true);
    try {
      await api.projectGitCommit(project.id, commitMsg);
      setCommitMsg("");
      setConfirmCommit(false);
      setReviewFile(null);
      setDiffText("");
      await refreshGitStatus();
    } catch (e) {
      showError(errorMessage(e));
    } finally {
      setCommitting(false);
    }
  }

  async function handleCreateCheckpoint(e: React.FormEvent) {
    e.preventDefault();
    const label = cpLabel.trim() || `Checkpoint ${new Date().toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })}`;
    await createCheckpoint(label);
    setCpLabel("");
  }

  function openNewNote() {
    setEditingNoteId(undefined);
    setNoteTitle("");
    setNoteKind("architecture");
    setNoteContent("");
    setNotePinned(true);
    setShowNoteForm(true);
  }

  function openEditNote(k: ProjectKnowledge) {
    setEditingNoteId(k.id);
    setNoteTitle(k.title);
    setNoteKind(k.kind);
    setNoteContent(k.content);
    setNotePinned(k.pinned);
    setShowNoteForm(true);
  }

  async function saveNote(e: React.FormEvent) {
    e.preventDefault();
    if (!project || !noteTitle.trim()) return;
    await upsertKnowledge({
      id: editingNoteId,
      projectId: project.id,
      kind: noteKind,
      title: noteTitle.trim(),
      content: noteContent.trim(),
      pinned: notePinned,
    });
    setShowNoteForm(false);
    setEditingNoteId(undefined);
  }

  if (!project) {
    return (
      <div className="hub-page empty-state">
        <FolderOpen size={24} aria-hidden="true" />
        <h1>General chat has no project files</h1>
        <p>Open a folder to review Git diffs, save checkpoints, and store project intelligence.</p>
        <button type="button" className="btn-primary" onClick={openFolder}>
          <FolderOpen size={14} aria-hidden="true" />
          Open folder
        </button>
      </div>
    );
  }

  return (
    <div className="hub-page">
      <div className="hub-header">
        <div>
          <h1>
            <FileCode2 size={20} aria-hidden="true" /> {project.name}
          </h1>
          <p className="hub-meta-line">
            <span>{project.root}</span>
            {projectStats?.gitBranch && (
              <span className="pill">
                <GitBranch size={11} aria-hidden="true" /> {projectStats.gitBranch}
              </span>
            )}
          </p>
        </div>

        <div className="sub-tabs" role="tablist" aria-label="Workspace sections">
          <button
            type="button"
            role="tab"
            aria-selected={filesTab === "review"}
            className={filesTab === "review" ? "sub-tab on" : "sub-tab"}
            onClick={() => setFilesTab("review")}
          >
            <GitCompare size={13} aria-hidden="true" />
            <span>Change Review</span>
            {gitChanges.length > 0 && <span className="tab-count">{gitChanges.length}</span>}
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={filesTab === "intelligence"}
            className={filesTab === "intelligence" ? "sub-tab on" : "sub-tab"}
            onClick={() => setFilesTab("intelligence")}
          >
            <BookOpen size={13} aria-hidden="true" />
            <span>Intelligence</span>
            {projectKnowledge.length > 0 && <span className="tab-count">{projectKnowledge.length}</span>}
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={filesTab === "graph"}
            className={filesTab === "graph" ? "sub-tab on" : "sub-tab"}
            onClick={() => setFilesTab("graph")}
          >
            <Waypoints size={13} aria-hidden="true" />
            <span>Code map</span>
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={filesTab === "files"}
            className={filesTab === "files" ? "sub-tab on" : "sub-tab"}
            onClick={() => setFilesTab("files")}
          >
            <FileCode2 size={13} aria-hidden="true" />
            <span>Files</span>
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={filesTab === "search"}
            className={filesTab === "search" ? "sub-tab on" : "sub-tab"}
            onClick={() => setFilesTab("search")}
          >
            <Search size={13} aria-hidden="true" />
            <span>Search</span>
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={filesTab === "checks"}
            className={filesTab === "checks" ? "sub-tab on" : "sub-tab"}
            onClick={() => setFilesTab("checks")}
          >
            <Play size={13} aria-hidden="true" />
            <span>Build &amp; test</span>
          </button>
        </div>
      </div>

      {/* TAB 1: CHANGE REVIEW (Diffs + Discard + Checkpoints + Commit) */}
      {filesTab === "review" && (
        <>
          {!project.isGit ? (
            <section className="surface-card empty-state">
              This folder is not a Git repository. Initialize Git to inspect diffs and create checkpoints.
            </section>
          ) : (
            <>
              <GitBar key={project.id} projectId={project.id} />
              <section className="surface-card">
                <div className="card-head">
                  <div>
                    <h2>Uncommitted Changes ({gitChanges.length})</h2>
                    <p className="card-sub">
                      Tick files to stage them. A commit takes the staged files, or everything when none are staged.
                    </p>
                  </div>
                  <div className="hub-actions">
                    <button type="button" className="btn-ghost" onClick={refreshGitStatus}>
                      <RefreshCw size={13} aria-hidden="true" />
                      <span>Refresh</span>
                    </button>
                    {gitChanges.length > 0 && (
                      <button
                        type="button"
                        className={reviewFile === null ? "btn-primary" : "btn-ghost"}
                        onClick={() => inspectDiff(null)}
                      >
                        All Diffs
                      </button>
                    )}
                  </div>
                </div>

                {gitChanges.length === 0 ? (
                  <div className="empty-state">Working tree is clean.</div>
                ) : (
                  <>
                    <div className="review-split">
                      <ul className="review-file-list">
                        {gitChanges.map((g) => (
                          <li key={g.relPath} className={reviewFile === g.relPath ? "review-file-item on" : "review-file-item"}>
                            <input
                              type="checkbox"
                              checked={g.staged}
                              onChange={(e) => void stage(g.relPath, e.target.checked)}
                              aria-label={`Stage ${g.relPath}`}
                            />
                            <button
                              type="button"
                              className="review-file-btn"
                              onClick={() => inspectDiff(g.relPath)}
                              title={g.relPath}
                            >
                              <span className={`action-tag ${g.status}`}>{g.status[0]?.toUpperCase()}</span>
                              <span className="mod-row-title">{g.relPath}</span>
                            </button>
                            <button
                              type="button"
                              className={confirmDiscard === g.relPath ? "chip-btn danger" : "mini-icon danger"}
                              onClick={() => {
                                if (confirmDiscard === g.relPath) {
                                  setConfirmDiscard(null);
                                  void discardGitFile(g.relPath);
                                } else {
                                  setConfirmDiscard(g.relPath);
                                }
                              }}
                              onBlur={() => setConfirmDiscard(null)}
                              title={confirmDiscard === g.relPath ? "Click again to discard file changes" : "Discard changes"}
                            >
                              <RotateCcw size={12} aria-hidden="true" />
                              {confirmDiscard === g.relPath && "Revert?"}
                            </button>
                          </li>
                        ))}
                      </ul>

                      <div className="diff-viewer review-diff-pane">
                        <div className="diff-viewer-head">
                          <span>{reviewFile ?? "All uncommitted changes"}</span>
                          {reviewFile && (
                            <button
                              type="button"
                              className="chip-btn"
                              onClick={() => openFilePreview(reviewFile)}
                            >
                              Open file
                            </button>
                          )}
                        </div>
                        {loadingDiff ? (
                          <div className="empty-state">Loading diff...</div>
                        ) : (
                          <DiffLines diff={diffText || "No textual diff available."} />
                        )}
                      </div>
                    </div>

                    <div className="commit-bar">
                      <input
                        type="text"
                        value={commitMsg}
                        onChange={(e) => {
                          setCommitMsg(e.target.value);
                          setConfirmCommit(false);
                        }}
                        placeholder={staged > 0 ? "Commit message for the staged files..." : "Commit message for all changes..."}
                        aria-label="Commit message"
                        disabled={committing}
                      />
                      {confirmCommit ? (
                        <div className="commit-confirm">
                          <button type="button" className="btn-ghost" onClick={() => setConfirmCommit(false)}>
                            Cancel
                          </button>
                          <button
                            type="button"
                            className="btn-primary"
                            disabled={committing || !commitMsg.trim()}
                            onClick={handleCommit}
                          >
                            <Check size={14} aria-hidden="true" />
                            <span>{committing ? "Committing..." : "Confirm Commit"}</span>
                          </button>
                        </div>
                      ) : (
                        <button
                          type="button"
                          className="btn-primary"
                          disabled={committing || !commitMsg.trim()}
                          onClick={() => setConfirmCommit(true)}
                        >
                          <GitCommitHorizontal size={14} aria-hidden="true" />
                          <span>{staged > 0 ? `Commit ${staged} staged` : "Stage all & Commit"}</span>
                        </button>
                      )}
                    </div>
                  </>
                )}
              </section>

              <section className="surface-card">
                <div className="card-head">
                  <div>
                    <h2>
                      <History size={14} aria-hidden="true" /> Checkpoints ({gitCheckpoints.length})
                    </h2>
                    <p className="card-sub">
                      Save non-destructive snapshots before risky agent edits, and restore tracked files anytime.
                    </p>
                  </div>
                  <button type="button" className="btn-ghost" onClick={refreshCheckpoints}>
                    <RefreshCw size={13} aria-hidden="true" />
                    <span>Refresh</span>
                  </button>
                </div>

                <form className="commit-bar" onSubmit={handleCreateCheckpoint} style={{ marginTop: 0 }}>
                  <input
                    type="text"
                    value={cpLabel}
                    onChange={(e) => setCpLabel(e.target.value)}
                    placeholder="Checkpoint label (e.g. before auth refactor)..."
                  />
                  <button type="submit" className="btn-primary">
                    <Bookmark size={14} aria-hidden="true" />
                    <span>Save Checkpoint</span>
                  </button>
                </form>

                {gitCheckpoints.length > 0 && (
                  <div className="unified-list">
                    {gitCheckpoints.map((cp) => (
                      <div key={cp.refName} className="unified-item">
                        <div className="unified-main">
                          <div className="unified-title">
                            <strong>{cp.label}</strong>
                            <span className="tiny-tag">{cp.commit}</span>
                          </div>
                          <div className="mono-sub">{cp.createdAt}</div>
                        </div>
                        <button
                          type="button"
                          className={confirmRestore === cp.refName ? "btn-primary" : "btn-ghost"}
                          onClick={() => {
                            if (confirmRestore === cp.refName) {
                              setConfirmRestore(null);
                              void restoreCheckpoint(cp.refName);
                            } else {
                              setConfirmRestore(cp.refName);
                            }
                          }}
                          onBlur={() => setConfirmRestore(null)}
                        >
                          <RotateCcw size={13} aria-hidden="true" />
                          <span>{confirmRestore === cp.refName ? "Confirm Restore?" : "Restore"}</span>
                        </button>
                      </div>
                    ))}
                  </div>
                )}
              </section>
            </>
          )}
        </>
      )}

      {/* TAB 2: PROJECT INTELLIGENCE (Instructions + Durable Knowledge Notes) */}
      {filesTab === "intelligence" && (
        <>
          <section className="surface-card">
            <div className="card-head">
              <div>
                <h2>
                  <label htmlFor="project-instructions-box">Project Instructions</label>
                </h2>
                <p className="card-sub">
                  Automatically included in every conversation and CLI run inside {project.name}.
                </p>
              </div>
            </div>
            <textarea
              id="project-instructions-box"
              className="instructions-box compact"
              value={instructions}
              placeholder="Write project-wide rules, build/test commands, or coding conventions every agent should follow..."
              onChange={(e) => setInstructions(e.target.value)}
              onBlur={() =>
                instructions !== project.instructions &&
                updateProject(project.id, { instructions })
              }
            />
          </section>

          <section className="surface-card">
            <div className="card-head">
              <div>
                <h2>Knowledge Notes ({projectKnowledge.length})</h2>
                <p className="card-sub">
                  Persistent architecture notes, technical decisions, and conventions. Pinned notes are shared with every agent.
                </p>
              </div>
              <button
                type="button"
                className="btn-primary"
                onClick={() => (showNoteForm ? setShowNoteForm(false) : openNewNote())}
              >
                <Plus size={14} aria-hidden="true" />
                <span>Add Note</span>
              </button>
            </div>

            {showNoteForm && (
              <form className="mcp-form knowledge-form" onSubmit={saveNote}>
                <div className="form-grid two">
                  <div className="field">
                    <label htmlFor="kn-title">Title</label>
                    <input
                      id="kn-title"
                      value={noteTitle}
                      onChange={(e) => setNoteTitle(e.target.value)}
                      placeholder="e.g. Auth session storage decision"
                      required
                    />
                  </div>
                  <div className="field">
                    <label htmlFor="kn-kind">Kind</label>
                    <select id="kn-kind" value={noteKind} onChange={(e) => setNoteKind(e.target.value)}>
                      {KNOWLEDGE_KINDS.map((k) => (
                        <option key={k.id} value={k.id}>
                          {k.label}
                        </option>
                      ))}
                    </select>
                  </div>
                </div>
                <div className="field">
                  <label htmlFor="kn-body">Details</label>
                  <textarea
                    id="kn-body"
                    rows={4}
                    className="instructions-box compact"
                    value={noteContent}
                    onChange={(e) => setNoteContent(e.target.value)}
                    placeholder="Key architecture context, invariants, or decisions..."
                    required
                  />
                </div>
                <div className="form-footer">
                  <label className="check-inline">
                    <input
                      type="checkbox"
                      checked={notePinned}
                      onChange={(e) => setNotePinned(e.target.checked)}
                    />
                    <span>Pin to agent context</span>
                  </label>
                  <button type="button" className="btn-ghost" onClick={() => setShowNoteForm(false)}>
                    Cancel
                  </button>
                  <button type="submit" className="btn-primary">
                    <Check size={14} aria-hidden="true" />
                    <span>{editingNoteId ? "Update" : "Save Note"}</span>
                  </button>
                </div>
              </form>
            )}

            {projectKnowledge.length === 0 ? (
              <div className="empty-state">
                No project knowledge notes yet. Save architecture notes or decisions so switching agents never loses context.
              </div>
            ) : (
              <div className="unified-list">
                {projectKnowledge.map((k) => (
                  <div key={k.id} className="unified-item">
                    <div className="unified-main">
                      <div className="unified-title">
                        <strong>{k.title}</strong>
                        <span className="tiny-tag">{k.kind}</span>
                        {k.pinned && <span className="tiny-tag accent">pinned to context</span>}
                      </div>
                      <div className="desc-sub">{k.content}</div>
                    </div>
                    <div className="unified-controls">
                      <button
                        type="button"
                        className={k.pinned ? "mini-icon pinned" : "mini-icon"}
                        onClick={() =>
                          upsertKnowledge({
                            id: k.id,
                            projectId: k.projectId,
                            kind: k.kind,
                            title: k.title,
                            content: k.content,
                            pinned: !k.pinned,
                          })
                        }
                        title={k.pinned ? "Unpin from context" : "Pin to context"}
                      >
                        <Pin size={13} aria-hidden="true" />
                      </button>
                      <button type="button" className="chip-btn" onClick={() => openEditNote(k)}>
                        Edit
                      </button>
                      <button
                        type="button"
                        className={confirmDelNote === k.id ? "chip-btn danger" : "mini-icon danger"}
                        onClick={() =>
                          confirmDelNote === k.id ? removeKnowledge(k.id) : setConfirmDelNote(k.id)
                        }
                        onBlur={() => setConfirmDelNote(null)}
                      >
                        <Trash2 size={13} aria-hidden="true" />
                        {confirmDelNote === k.id && "Delete?"}
                      </button>
                    </div>
                  </div>
                ))}
              </div>
            )}
          </section>
        </>
      )}

      {/* TAB 3: PROJECT FILES */}
      {filesTab === "graph" && <GraphView />}
      {filesTab === "search" && <SearchPanel key={project.id} projectId={project.id} />}
      {filesTab === "checks" && <ChecksPanel key={project.id} projectId={project.id} />}

      {filesTab === "files" && (
        <section className="surface-card">
          <div className="card-head">
            <div>
              <h2>Project Files ({projectStats?.fileCount ?? 0})</h2>
              <p className="card-sub">Click any file to preview it. Sensitive and generated folders are hidden.</p>
            </div>
          </div>
          <FileTree key={project.id} projectId={project.id} onSelectFile={openFilePreview} />
        </section>
      )}
    </div>
  );
}
