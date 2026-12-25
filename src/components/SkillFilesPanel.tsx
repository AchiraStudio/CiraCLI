import { useEffect, useMemo, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import {
  Check,
  ChevronDown,
  ChevronRight,
  ExternalLink,
  FilePlus2,
  FileText,
  Folder,
  FolderOpen,
  FolderPlus,
  Pencil,
  RefreshCw,
  Trash2,
  Upload,
  X,
} from "lucide-react";
import { api, errorMessage, Skill, SkillFileContent } from "../api";
import { usePick } from "../store";

interface TreeNode {
  name: string;
  path: string;
  kind: "dir" | "file";
  children: TreeNode[];
  fileCount: number;
}

function buildTree(paths: string[]): TreeNode[] {
  const root: TreeNode = { name: "", path: "", kind: "dir", children: [], fileCount: 0 };
  for (const rel of paths) {
    const parts = rel.split("/").filter(Boolean);
    let cur = root;
    let acc = "";
    for (let i = 0; i < parts.length; i++) {
      const part = parts[i];
      acc = acc ? `${acc}/${part}` : part;
      const isFile = i === parts.length - 1;
      let child = cur.children.find((c) => c.name === part && c.kind === (isFile ? "file" : "dir"));
      if (!child) {
        child = { name: part, path: acc, kind: isFile ? "file" : "dir", children: [], fileCount: 0 };
        cur.children.push(child);
      }
      if (!isFile) child.fileCount += 1;
      cur = child;
    }
  }
  const sortNodes = (nodes: TreeNode[]) => {
    nodes.sort((a, b) => {
      if (a.kind !== b.kind) return a.kind === "dir" ? -1 : 1;
      return a.name.localeCompare(b.name, undefined, { sensitivity: "base" });
    });
    for (const n of nodes) {
      if (n.kind === "dir") sortNodes(n.children);
    }
  };
  sortNodes(root.children);
  return root.children;
}

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

function dirOf(relPath: string): string {
  const idx = relPath.lastIndexOf("/");
  return idx > 0 ? relPath.slice(0, idx) : "";
}

export default function SkillFilesPanel({
  skill,
  onSkillUpdated,
}: {
  skill: Skill;
  onSkillUpdated: (skill: Skill, notice?: string) => void;
}) {
  const { showError } = usePick("showError");
  const files = skill.supportingFiles ?? [];
  const tree = useMemo(() => buildTree(files), [files]);

  const [selected, setSelected] = useState<string>("SKILL.md");
  const [openDirs, setOpenDirs] = useState<Record<string, boolean>>(() => {
    const init: Record<string, boolean> = {};
    for (const n of tree) {
      if (n.kind === "dir" && (files.length <= 16 || n.name === "references")) {
        init[n.path] = true;
      }
    }
    return init;
  });
  const [fileData, setFileData] = useState<SkillFileContent | null>(null);
  const [loadingFile, setLoadingFile] = useState(false);
  const [editing, setEditing] = useState(false);
  const [draft, setDraft] = useState("");
  const [saving, setSaving] = useState(false);
  const [confirmDelete, setConfirmDelete] = useState<string | null>(null);
  const [creating, setCreating] = useState(false);
  const [newPath, setNewPath] = useState("");
  const [newContent, setNewContent] = useState("");
  const [syncingSource, setSyncingSource] = useState(false);

  useEffect(() => {
    if (selected === "SKILL.md") {
      setFileData(null);
      setEditing(false);
      return;
    }
    if (!files.includes(selected)) {
      setSelected("SKILL.md");
      setFileData(null);
      setEditing(false);
      return;
    }
    let active = true;
    setLoadingFile(true);
    setEditing(false);
    api
      .skillFileRead(skill.id, selected)
      .then((res) => {
        if (!active) return;
        setFileData(res);
        setDraft(res.content);
      })
      .catch((e) => {
        if (active) showError(errorMessage(e));
      })
      .finally(() => {
        if (active) setLoadingFile(false);
      });
    return () => {
      active = false;
    };
  }, [skill.id, selected, files, showError]);

  function toggleDir(path: string) {
    setOpenDirs((prev) => ({ ...prev, [path]: !prev[path] }));
  }

  function startNewFile() {
    const prefix = selected !== "SKILL.md" ? dirOf(selected) : "";
    setNewPath(prefix ? `${prefix}/` : "references/");
    setNewContent("");
    setCreating(true);
    setEditing(false);
  }

  async function handleCreateFile(e: React.FormEvent) {
    e.preventDefault();
    const cleaned = newPath.trim().replace(/\\/g, "/").replace(/^\/+/, "");
    if (!cleaned || cleaned.endsWith("/")) return;
    setSaving(true);
    try {
      const updated = await api.skillFileWrite(skill.id, cleaned, newContent);
      onSkillUpdated(updated, `Added ${cleaned} to ${skill.name}.`);
      const parts = cleaned.split("/");
      if (parts.length > 1) {
        const nextOpen: Record<string, boolean> = {};
        let acc = "";
        for (let i = 0; i < parts.length - 1; i++) {
          acc = acc ? `${acc}/${parts[i]}` : parts[i];
          nextOpen[acc] = true;
        }
        setOpenDirs((prev) => ({ ...prev, ...nextOpen }));
      }
      setCreating(false);
      setSelected(cleaned);
    } catch (err) {
      showError(errorMessage(err));
    } finally {
      setSaving(false);
    }
  }

  async function handleSaveEdit() {
    if (selected === "SKILL.md") return;
    setSaving(true);
    try {
      const updated = await api.skillFileWrite(skill.id, selected, draft);
      onSkillUpdated(updated, `Saved ${selected}.`);
      setFileData((prev) => (prev ? { ...prev, content: draft, sizeBytes: new Blob([draft]).size } : prev));
      setEditing(false);
    } catch (err) {
      showError(errorMessage(err));
    } finally {
      setSaving(false);
    }
  }

  async function handleDeleteFile(relPath: string) {
    try {
      const updated = await api.skillFileDelete(skill.id, relPath);
      onSkillUpdated(updated, `Removed ${relPath} from ${skill.name}.`);
      setConfirmDelete(null);
      if (selected === relPath) setSelected("SKILL.md");
    } catch (err) {
      showError(errorMessage(err));
    }
  }

  async function handleAddFiles() {
    try {
      const chosen = await open({
        directory: false,
        multiple: true,
        title: `Add files to ${skill.name}`,
      });
      if (!chosen) return;
      const paths = Array.isArray(chosen) ? chosen : [chosen];
      if (paths.length === 0) return;
      const targetDir = selected !== "SKILL.md" ? dirOf(selected) : "";
      const updated = await api.skillFilesImport(skill.id, paths, targetDir || null);
      onSkillUpdated(updated, `Added ${paths.length} file(s) to ${skill.name}.`);
      if (targetDir) setOpenDirs((prev) => ({ ...prev, [targetDir]: true }));
    } catch (err) {
      showError(errorMessage(err));
    }
  }

  async function handleAddFolder() {
    try {
      const chosen = await open({
        directory: true,
        multiple: false,
        title: `Add subfolder (e.g. references or scripts) to ${skill.name}`,
      });
      if (typeof chosen !== "string") return;
      const updated = await api.skillFilesImport(skill.id, [chosen], null);
      onSkillUpdated(updated, `Imported folder into ${skill.name}.`);
    } catch (err) {
      showError(errorMessage(err));
    }
  }

  async function handleRefreshSource() {
    setSyncingSource(true);
    try {
      const updated = await api.skillRefreshSource(skill.id);
      onSkillUpdated(
        updated,
        `Re-synced ${skill.name} from disk (${updated.supportingFiles.length} supporting file(s)).`,
      );
    } catch (err) {
      showError(errorMessage(err));
    } finally {
      setSyncingSource(false);
    }
  }

  async function handleOpenFolder() {
    try {
      await api.skillOpenFolder(skill.id);
    } catch (err) {
      showError(errorMessage(err));
    }
  }

  function renderNodes(nodes: TreeNode[], depth: number) {
    return nodes.map((node) => {
      if (node.kind === "dir") {
        const isOpen = !!openDirs[node.path];
        return (
          <div key={node.path}>
            <button
              type="button"
              className="skill-tree-row dir"
              style={{ paddingLeft: `${8 + depth * 12}px` }}
              onClick={() => toggleDir(node.path)}
            >
              {isOpen ? <ChevronDown size={12} aria-hidden="true" /> : <ChevronRight size={12} aria-hidden="true" />}
              {isOpen ? <FolderOpen size={12} aria-hidden="true" /> : <Folder size={12} aria-hidden="true" />}
              <span className="skill-tree-name">{node.name}</span>
              <span className="skill-tree-count">{node.fileCount}</span>
            </button>
            {isOpen && renderNodes(node.children, depth + 1)}
          </div>
        );
      }
      const active = !creating && selected === node.path;
      return (
        <button
          key={node.path}
          type="button"
          className={`skill-tree-row file ${active ? "active" : ""}`}
          style={{ paddingLeft: `${22 + depth * 12}px` }}
          onClick={() => {
            setCreating(false);
            setSelected(node.path);
          }}
          title={node.path}
        >
          <FileText size={12} aria-hidden="true" />
          <span className="skill-tree-name">{node.name}</span>
        </button>
      );
    });
  }

  const showSplit = files.length > 0 || creating;

  return (
    <div className="skill-files-panel">
      <div className="skill-files-bar">
        <span className="muted-note">
          {files.length > 0 ? `Skill folder · SKILL.md + ${files.length} supporting file${files.length === 1 ? "" : "s"}` : "SKILL.md (single file)"}
        </span>
        <div className="skill-files-actions">
          <button type="button" className="chip-btn" onClick={startNewFile} title="Create a new file in this skill folder (e.g. references/guide.md)">
            <FilePlus2 size={12} aria-hidden="true" />
            New File
          </button>
          <button type="button" className="chip-btn" onClick={() => void handleAddFiles()} title="Import files into this skill folder">
            <Upload size={12} aria-hidden="true" />
            Add Files
          </button>
          <button type="button" className="chip-btn" onClick={() => void handleAddFolder()} title="Import a subfolder (e.g. references/, scripts/) into this skill">
            <FolderPlus size={12} aria-hidden="true" />
            Add Folder
          </button>
          {files.length > 0 && (
            <button type="button" className="chip-btn" onClick={() => void handleOpenFolder()} title="Open this skill's folder on disk">
              <ExternalLink size={12} aria-hidden="true" />
              Open Folder
            </button>
          )}
          {skill.sourcePath && (
            <button
              type="button"
              className="chip-btn"
              onClick={() => void handleRefreshSource()}
              disabled={syncingSource}
              title="Re-read SKILL.md and all supporting files from the original source folder"
            >
              <RefreshCw size={12} aria-hidden="true" className={syncingSource ? "spin" : ""} />
              Re-sync Source
            </button>
          )}
        </div>
      </div>

      {!showSplit ? (
        <pre className="skill-preview-pre">{skill.instructions}</pre>
      ) : (
        <div className="skill-files-split">
          <div className="skill-tree" role="tree" aria-label="Skill folder files">
            <button
              type="button"
              className={`skill-tree-row file ${!creating && selected === "SKILL.md" ? "active" : ""}`}
              style={{ paddingLeft: "8px" }}
              onClick={() => {
                setCreating(false);
                setSelected("SKILL.md");
              }}
            >
              <FileText size={12} aria-hidden="true" />
              <span className="skill-tree-name">SKILL.md</span>
            </button>
            {renderNodes(tree, 0)}
          </div>

          <div className="skill-file-pane">
            {creating ? (
              <form className="skill-new-file" onSubmit={handleCreateFile}>
                <div className="skill-file-head">
                  <input
                    className="skill-path-input"
                    value={newPath}
                    onChange={(e) => setNewPath(e.target.value)}
                    placeholder="references/guide.md or scripts/helper.py"
                    autoFocus
                    required
                  />
                  <div className="skill-file-head-actions">
                    <button type="submit" className="chip-btn" disabled={saving}>
                      <Check size={12} aria-hidden="true" />
                      Save
                    </button>
                    <button type="button" className="mini-icon" onClick={() => setCreating(false)} aria-label="Cancel">
                      <X size={13} aria-hidden="true" />
                    </button>
                  </div>
                </div>
                <textarea
                  className="skill-file-editor"
                  rows={10}
                  value={newContent}
                  onChange={(e) => setNewContent(e.target.value)}
                  placeholder="Write markdown reference notes, scripts, templates, or config..."
                />
              </form>
            ) : selected === "SKILL.md" ? (
              <>
                <div className="skill-file-head">
                  <span className="mono-sub">SKILL.md</span>
                  <span className="muted-note">Main instructions</span>
                </div>
                <pre className="skill-preview-pre">{skill.instructions}</pre>
              </>
            ) : (
              <>
                <div className="skill-file-head">
                  <span className="mono-sub">{selected}</span>
                  <div className="skill-file-head-actions">
                    {fileData && <span className="muted-note">{formatBytes(fileData.sizeBytes)}</span>}
                    {fileData && !fileData.isBinary && !editing && (
                      <button type="button" className="chip-btn" onClick={() => setEditing(true)}>
                        <Pencil size={12} aria-hidden="true" />
                        Edit
                      </button>
                    )}
                    {editing && (
                      <>
                        <button type="button" className="chip-btn" onClick={() => void handleSaveEdit()} disabled={saving}>
                          <Check size={12} aria-hidden="true" />
                          Save
                        </button>
                        <button
                          type="button"
                          className="chip-btn"
                          onClick={() => {
                            setEditing(false);
                            setDraft(fileData?.content ?? "");
                          }}
                        >
                          Cancel
                        </button>
                      </>
                    )}
                    <button
                      type="button"
                      className={confirmDelete === selected ? "chip-btn danger" : "mini-icon danger"}
                      onClick={() =>
                        confirmDelete === selected ? void handleDeleteFile(selected) : setConfirmDelete(selected)
                      }
                      onBlur={() => setConfirmDelete(null)}
                      title={`Delete ${selected}`}
                      aria-label={confirmDelete === selected ? `Confirm deleting ${selected}` : `Delete ${selected}`}
                    >
                      <Trash2 size={12} aria-hidden="true" />
                      {confirmDelete === selected && "Delete?"}
                    </button>
                  </div>
                </div>
                {loadingFile ? (
                  <div className="muted-note">Loading file...</div>
                ) : fileData?.isBinary ? (
                  <div className="skill-binary-note">
                    Binary or large file ({formatBytes(fileData.sizeBytes)}). Included automatically when delivered to
                    agents, synced to CLIs, or exported as a folder.
                  </div>
                ) : editing ? (
                  <textarea
                    className="skill-file-editor"
                    rows={11}
                    value={draft}
                    onChange={(e) => setDraft(e.target.value)}
                  />
                ) : (
                  <pre className="skill-preview-pre">{fileData?.content ?? ""}</pre>
                )}
              </>
            )}
          </div>
        </div>
      )}
    </div>
  );
}
