import { useMemo, useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import { open } from "@tauri-apps/plugin-dialog";
import {
  Check,
  Download,
  Eye,
  FilePlus2,
  FolderOpen,
  FolderPlus,
  FolderSync,
  Globe,
  Pencil,
  Plus,
  RefreshCw,
  Search,
  Sparkles,
  Trash2,
  X,
} from "lucide-react";
import { api, errorMessage, Skill, SkillSyncPreviewItem } from "../api";
import SkillFilesPanel from "./SkillFilesPanel";
import SkillTools from "./SkillTools";
import CustomSelect from "./CustomSelect";
import { usePick } from "../store";
import { listItem, rise } from "../ui/motion";

export default function SkillsHubView() {
  const { providers, skills, skillDirs, discoveredSkills, selectedProjectId, upsertSkill, toggleSkill, setSkillTargets, removeSkill, importDiscoveredSkills, importSkillFromPath, addSkillDir, removeSkillDir, syncSkillsToClis, refreshSkills, replaceSkill, showError } = usePick("providers", "skills", "skillDirs", "discoveredSkills", "selectedProjectId", "upsertSkill", "toggleSkill", "setSkillTargets", "removeSkill", "importDiscoveredSkills", "importSkillFromPath", "addSkillDir", "removeSkillDir", "syncSkillsToClis", "refreshSkills", "replaceSkill", "showError");

  const clis = providers.map((p) => ({ id: p.id, label: p.name }));

  const [query, setQuery] = useState("");
  const [showForm, setShowForm] = useState(false);
  const [editingId, setEditingId] = useState<string | undefined>(undefined);
  const [name, setName] = useState("");
  const [description, setDescription] = useState("");
  const [category, setCategory] = useState("general");
  const [tagsText, setTagsText] = useState("");
  const [scope, setScope] = useState<"global" | "project">("global");
  const [instructions, setInstructions] = useState("");
  const [confirmId, setConfirmId] = useState<string | null>(null);
  const [scanning, setScanning] = useState(false);
  const [expandedId, setExpandedId] = useState<string | null>(null);
  const [syncPreview, setSyncPreview] = useState<{
    scope: "project" | "global";
    items: SkillSyncPreviewItem[];
  } | null>(null);

  const unimported = useMemo(
    () => discoveredSkills.filter((d) => !skills.some((s) => s.name.toLowerCase() === d.name.toLowerCase())),
    [discoveredSkills, skills],
  );

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return skills;
    return skills.filter(
      (s) =>
        s.name.toLowerCase().includes(q) ||
        s.description.toLowerCase().includes(q) ||
        s.category.toLowerCase().includes(q) ||
        s.sourceCli.toLowerCase().includes(q) ||
        s.tags.some((t) => t.toLowerCase().includes(q)),
    );
  }, [skills, query]);

  function openNew() {
    setEditingId(undefined);
    setName("");
    setDescription("");
    setCategory("general");
    setTagsText("");
    setScope("global");
    setInstructions("");
    setShowForm(true);
  }

  function openEdit(s: Skill) {
    setEditingId(s.id);
    setName(s.name);
    setDescription(s.description);
    setCategory(s.category);
    setTagsText(s.tags.join(", "));
    setScope(s.scope === "project" ? "project" : "global");
    setInstructions(s.instructions);
    setShowForm(true);
  }

  async function handleSave(e: React.FormEvent) {
    e.preventDefault();
    if (!name.trim()) return;
    await upsertSkill({
      id: editingId,
      name: name.trim(),
      description: description.trim(),
      category: category.trim() || "general",
      tags: tagsText
        .split(",")
        .map((t) => t.trim())
        .filter(Boolean),
      scope: scope === "project" && selectedProjectId ? "project" : "global",
      projectId: scope === "project" ? selectedProjectId : null,
      instructions,
      targets: clis.map((c) => c.id),
      enabled: true,
    });
    setShowForm(false);
    setEditingId(undefined);
  }

  function toggleTarget(skillId: string, targets: string[], cliId: string) {
    const next = targets.includes(cliId) ? targets.filter((t) => t !== cliId) : [...targets, cliId];
    void setSkillTargets(skillId, next);
  }

  async function handleScan() {
    setScanning(true);
    try {
      await refreshSkills();
    } finally {
      setScanning(false);
    }
  }

  async function handleAddCustomDir() {
    try {
      const chosen = await open({
        directory: true,
        multiple: false,
        title: "Add custom installed skills folder",
      });
      if (typeof chosen === "string") {
        await addSkillDir(chosen, undefined, "global");
      }
    } catch (e) {
      showError(errorMessage(e));
    }
  }

  async function handleImportSkillFolder() {
    try {
      const chosen = await open({
        directory: true,
        multiple: false,
        title: "Import skill folder (SKILL.md + references, scripts, and subfolders)",
      });
      if (typeof chosen === "string") {
        await importSkillFromPath(chosen, "global");
      }
    } catch (e) {
      showError(errorMessage(e));
    }
  }

  async function handleImportSkillFile() {
    try {
      const chosen = await open({
        directory: false,
        multiple: false,
        filters: [{ name: "Skill Markdown", extensions: ["md"] }],
        title: "Import SKILL.md or markdown skill file",
      });
      if (typeof chosen === "string") {
        await importSkillFromPath(chosen, "global");
      }
    } catch (e) {
      showError(errorMessage(e));
    }
  }

  async function openSyncPreview(targetScope: "project" | "global") {
    try {
      const items = await api.skillSyncPreview(
        targetScope,
        selectedProjectId,
        clis.map((c) => c.id),
      );
      setSyncPreview({ scope: targetScope, items });
    } catch (e) {
      showError(errorMessage(e));
    }
  }

  async function confirmSync() {
    if (!syncPreview) return;
    await syncSkillsToClis(
      syncPreview.scope,
      clis.map((c) => c.id),
    );
    setSyncPreview(null);
  }

  return (
    <div className="hub-page">
      <div className="hub-header">
        <div>
          <h1>
            <Sparkles size={20} aria-hidden="true" /> Skills
          </h1>
          <p>
            Manage built-in and custom installed skills once. Invoke any custom skill with <code>/skill-name</code> or
            enable it across every CLI.
          </p>
        </div>
        <div className="hub-actions">
          <button type="button" className="btn-ghost" onClick={handleAddCustomDir} title="Register a folder of custom skills">
            <FolderPlus size={14} aria-hidden="true" />
            <span>Add Folder</span>
          </button>
          <button type="button" className="btn-ghost" onClick={handleImportSkillFolder} title="Import a skill folder with SKILL.md and supporting subfolders">
            <FolderOpen size={14} aria-hidden="true" />
            <span>Import Folder</span>
          </button>
          <button type="button" className="btn-ghost" onClick={handleImportSkillFile} title="Import a SKILL.md file">
            <FilePlus2 size={14} aria-hidden="true" />
            <span>Import File</span>
          </button>
          <button type="button" className="btn-ghost" onClick={handleScan} disabled={scanning}>
            <RefreshCw size={14} aria-hidden="true" className={scanning ? "spin" : ""} />
            <span>Scan</span>
          </button>
          <button
            type="button"
            className="btn-primary"
            onClick={() => (showForm ? setShowForm(false) : openNew())}
          >
            <Plus size={14} aria-hidden="true" />
            <span>New Skill</span>
          </button>
        </div>
      </div>

      {/* Sync Preview Panel */}
      <AnimatePresence>
        {syncPreview && (
          <motion.section className="surface-card preview-banner" {...rise}>
            <div className="card-head">
              <div>
                <h2>Preview Export to {syncPreview.scope === "project" ? "Project" : "Global"} CLI Skill Folders</h2>
                <p className="card-sub">
                  Review the exact folders and SKILL.md files that will be written before applying changes.
                </p>
              </div>
              <button type="button" className="mini-icon" onClick={() => setSyncPreview(null)} aria-label="Close preview">
                <X size={14} aria-hidden="true" />
              </button>
            </div>
            <div className="discovered-list">
              {syncPreview.items.map((item) => (
                <div key={item.target} className="discovered-row">
                  <div className="unified-main">
                    <div className="unified-title">
                      <strong>{item.target}</strong>
                      <span className="tiny-tag">{item.skillNames.length} skills</span>
                      {item.supportingFileCount > 0 && (
                        <span className="tiny-tag">+{item.supportingFileCount} files</span>
                      )}
                      {item.existingCount > 0 && (
                        <span className="tiny-tag">{item.existingCount} will update</span>
                      )}
                    </div>
                    <div className="mono-sub">{item.path}</div>
                  </div>
                </div>
              ))}
            </div>
            <div className="form-footer">
              <button type="button" className="btn-ghost" onClick={() => setSyncPreview(null)}>
                Cancel
              </button>
              <button type="button" className="btn-primary" onClick={confirmSync}>
                <Check size={14} aria-hidden="true" />
                <span>Apply Export</span>
              </button>
            </div>
          </motion.section>
        )}
      </AnimatePresence>

      {/* Create / Edit Skill Form */}
      <AnimatePresence>
        {showForm && (
          <motion.form className="surface-card mcp-form" onSubmit={handleSave} {...rise}>
            <div className="form-grid">
              <div className="field">
                <label>Skill Name</label>
                <input value={name} onChange={(e) => setName(e.target.value)} placeholder="e.g. rust-review" required />
              </div>
              <div className="field">
                <label>Category</label>
                <input value={category} onChange={(e) => setCategory(e.target.value)} placeholder="general, review, ui" />
              </div>
              <div className="field">
                <label>Scope</label>
                <CustomSelect
                  value={scope}
                  onChange={(v) => setScope(v as "global" | "project")}
                  options={[
                    { value: "global", label: "Global (all projects)" },
                    ...(selectedProjectId ? [{ value: "project", label: "Current project only" }] : []),
                  ]}
                />
              </div>
            </div>
            <div className="form-grid two">
              <div className="field">
                <label>Tags (comma-separated)</label>
                <input value={tagsText} onChange={(e) => setTagsText(e.target.value)} placeholder="rust, testing, docs" />
              </div>
              <div className="field">
                <label>Description</label>
                <input
                  value={description}
                  onChange={(e) => setDescription(e.target.value)}
                  placeholder="Short summary of when the agent should use this skill"
                />
              </div>
            </div>
            <div className="field">
              <label>Instructions (Markdown)</label>
              <textarea
                rows={6}
                className="instructions-box compact"
                value={instructions}
                onChange={(e) => setInstructions(e.target.value)}
                placeholder="Write the exact guidance, checklist, or workflow steps the agent should follow..."
                required
              />
            </div>
            <div className="form-footer">
              <button type="button" className="btn-ghost" onClick={() => setShowForm(false)}>
                Cancel
              </button>
              <button type="submit" className="btn-primary">
                <Check size={14} aria-hidden="true" />
                <span>{editingId ? "Update Skill" : "Save Skill"}</span>
              </button>
            </div>
          </motion.form>
        )}
      </AnimatePresence>

      {/* Custom Installed Skill Folders */}
      {skillDirs.length > 0 && (
        <section className="surface-card">
          <div className="card-head">
            <div>
              <h2>Custom Skill Folders ({skillDirs.length})</h2>
              <p className="card-sub">
                CiraCLI scans these folders for custom installed <code>SKILL.md</code> and markdown skills automatically.
              </p>
            </div>
          </div>
          <div className="discovered-list">
            {skillDirs.map((d) => (
              <div key={d.id} className="discovered-row">
                <div className="unified-main">
                  <div className="unified-title">
                    <strong>{d.label}</strong>
                    <span className="tiny-tag">{d.scope}</span>
                  </div>
                  <div className="mono-sub">{d.path}</div>
                </div>
                <button
                  type="button"
                  className="mini-icon danger"
                  onClick={() => removeSkillDir(d.id)}
                  title="Remove custom skill folder"
                  aria-label={`Remove ${d.label}`}
                >
                  <Trash2 size={14} aria-hidden="true" />
                </button>
              </div>
            ))}
          </div>
        </section>
      )}

      {/* Discovered Custom & CLI Skills */}
      {unimported.length > 0 && (
        <section className="surface-card">
          <div className="card-head">
            <div>
              <h2>Discovered Skills ({unimported.length})</h2>
              <p className="card-sub">
                Found in local CLI and custom skill folders. You can invoke them directly with <code>/name</code> or
                import them to enable across all CLIs.
              </p>
            </div>
            <button
              type="button"
              className="btn-primary"
              onClick={() => importDiscoveredSkills(unimported, "global")}
            >
              <Download size={14} aria-hidden="true" />
              <span>Import All ({unimported.length})</span>
            </button>
          </div>
          <div className="discovered-list">
            {unimported.map((d) => (
              <div key={`${d.sourceCli}:${d.name}`} className="discovered-row">
                <div className="unified-main">
                  <div className="unified-title">
                    <strong>{d.name}</strong>
                    <span className="tiny-tag">{d.sourceCli}</span>
                    {d.supportingFiles && d.supportingFiles.length > 0 && (
                      <span className="tiny-tag">+{d.supportingFiles.length} files</span>
                    )}
                  </div>
                  <div className="mono-sub">{d.description || d.sourcePath}</div>
                </div>
                <button
                  type="button"
                  className="btn-ghost"
                  onClick={() => importDiscoveredSkills([d], "global")}
                >
                  Import
                </button>
              </div>
            ))}
          </div>
        </section>
      )}

      {/* Main Skills Library */}
      <section className="surface-card">
        <div className="card-head">
          <div>
            <h2>Library ({skills.length})</h2>
            <p className="card-sub">
              Enabled skills are delivered automatically into runs for the selected CLIs.
            </p>
          </div>
          <div className="hub-actions">
            {selectedProjectId && (
              <button
                type="button"
                className="btn-ghost"
                onClick={() => openSyncPreview("project")}
                title="Preview exporting skills to this project"
              >
                <FolderSync size={14} aria-hidden="true" />
                <span>Sync Project</span>
              </button>
            )}
            <button
              type="button"
              className="btn-ghost"
              onClick={() => openSyncPreview("global")}
              title="Preview exporting skills to global CLI folders"
            >
              <Globe size={14} aria-hidden="true" />
              <span>Sync Global</span>
            </button>
          </div>
        </div>

        {skills.length > 0 && (
          <div className="search-field">
            <Search size={13} aria-hidden="true" />
            <input
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder="Search skills by name, source, tag, or category..."
            />
          </div>
        )}

        {filtered.length === 0 ? (
          <div className="empty-state">
            {skills.length === 0
              ? 'No skills saved yet. Add a custom skills folder, import a SKILL.md file, or create a new skill.'
              : "No skills match your search."}
          </div>
        ) : (
          <div className="unified-list">
            <AnimatePresence initial={false}>
              {filtered.map((s) => {
                const isOpen = expandedId === s.id;
                return (
                  <motion.div key={s.id} className={`unified-item-col ${s.enabled ? "" : "disabled"}`} layout {...listItem}>
                    <div className="unified-item-top">
                      <div className="unified-main">
                        <div className="unified-title">
                          <strong>{s.name}</strong>
                          <span className="tiny-tag">{s.scope}</span>
                          {s.sourceCli !== "ciracli" && <span className="tiny-tag">{s.sourceCli}</span>}
                          {s.supportingFiles && s.supportingFiles.length > 0 && (
                            <span className="tiny-tag">+{s.supportingFiles.length} files</span>
                          )}
                        </div>
                        <div className="desc-sub">
                          {s.description || s.instructions.slice(0, 120)}
                        </div>
                      </div>

                      <div className="unified-controls">
                        <button
                          type="button"
                          className="mini-icon"
                          onClick={() => setExpandedId(isOpen ? null : s.id)}
                          aria-expanded={isOpen}
                          title="Inspect instructions & CLI targets"
                        >
                          <Eye size={13} aria-hidden="true" />
                        </button>
                        <button
                          type="button"
                          className="mini-icon"
                          onClick={() => openEdit(s)}
                          aria-label={`Edit ${s.name}`}
                          title="Edit skill"
                        >
                          <Pencil size={13} aria-hidden="true" />
                        </button>
                        <button
                          type="button"
                          role="switch"
                          aria-checked={s.enabled}
                          className={`switch-btn ${s.enabled ? "on" : ""}`}
                          onClick={() => toggleSkill(s.id, !s.enabled)}
                          aria-label={`Enable ${s.name}`}
                        >
                          <span />
                        </button>
                        <button
                          type="button"
                          className={confirmId === s.id ? "chip-btn danger" : "mini-icon danger"}
                          onClick={() => (confirmId === s.id ? removeSkill(s.id) : setConfirmId(s.id))}
                          onBlur={() => setConfirmId(null)}
                          aria-label={confirmId === s.id ? `Confirm removing ${s.name}` : `Remove ${s.name}`}
                        >
                          <Trash2 size={14} aria-hidden="true" />
                          {confirmId === s.id && "Remove?"}
                        </button>
                      </div>
                    </div>

                    {isOpen && (
                      <div className="unified-expand">
                        <div className="unified-targets">
                          <span className="muted-note">Deliver to:</span>
                          {clis.map((cli) => {
                            const active = s.targets.includes(cli.id);
                            return (
                              <button
                                key={cli.id}
                                type="button"
                                className={`cli-chip ${active ? "on" : ""}`}
                                aria-pressed={active}
                                onClick={() => toggleTarget(s.id, s.targets, cli.id)}
                              >
                                {cli.label.split(" ")[0]}
                              </button>
                            );
                          })}
                        </div>
                        {s.sourcePath && <div className="mono-sub">Source: {s.sourcePath}</div>}
                        <SkillFilesPanel skill={s} onSkillUpdated={replaceSkill} />
                        <SkillTools skill={s} />
                      </div>
                    )}
                  </motion.div>
                );
              })}
            </AnimatePresence>
          </div>
        )}
      </section>
    </div>
  );
}
