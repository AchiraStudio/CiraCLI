/** Shows what one agent would receive for a skill, and saves the skill to a file. */
import { useState } from "react";
import { save } from "@tauri-apps/plugin-dialog";
import { Download } from "lucide-react";
import { errorMessage, Skill } from "../api";
import { providerLabel } from "../labels";
import { usePick } from "../store";
import { tools } from "../tools-api";
import CustomSelect from "./CustomSelect";

export default function SkillTools({ skill }: { skill: Skill }) {
  const { providers, selectedProjectId, showError } = usePick("providers", "selectedProjectId", "showError");
  const [preview, setPreview] = useState<{ delivery: string; text: string } | null>(null);
  const [provider, setProvider] = useState("");
  const [saved, setSaved] = useState("");

  async function show(id: string) {
    setProvider(id);
    if (!id) return setPreview(null);
    try {
      setPreview(await tools.skillPreview(skill.id, id, selectedProjectId));
    } catch (e) {
      showError(errorMessage(e));
    }
  }

  async function exportSkill() {
    try {
      const path = await save({ defaultPath: "SKILL.md", filters: [{ name: "Skill Markdown", extensions: ["md"] }] });
      if (!path) return;
      await tools.skillExport(skill.id, path);
      setSaved(`Saved to ${path}`);
    } catch (e) {
      showError(errorMessage(e));
    }
  }

  return (
    <div className="skill-tools">
      <div className="settings-actions">
        <span className="tiny-tag">version {skill.version}</span>
        <CustomSelect
          compact
          value={provider}
          onChange={(v) => void show(v)}
          aria-label="Preview for agent"
          options={[
            { value: "", label: "Preview for an agent..." },
            ...providers
              .filter((p) => p.installed)
              .map((p) => ({ value: p.id, label: providerLabel(p.id) })),
          ]}
        />
        <button type="button" className="chip-btn" onClick={() => void exportSkill()}>
          <Download size={12} aria-hidden="true" />
          Export
        </button>
      </div>
      {saved && <p className="muted-note">{saved}</p>}
      {preview && (
        <>
          <p className="muted-note">{preview.delivery}</p>
          {preview.text && <pre className="skill-preview-pre">{preview.text}</pre>}
        </>
      )}
    </div>
  );
}
