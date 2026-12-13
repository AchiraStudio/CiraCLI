import { useEffect, useState } from "react";
import { FileCode2, FolderOpen } from "lucide-react";
import { useStore } from "../store";
import FileTree from "./FileTree";

export default function FilesView() {
  const { projects, selectedProjectId, updateProject, openFilePreview, openFolder } = useStore();
  const project = projects.find((p) => p.id === selectedProjectId);
  const [instructions, setInstructions] = useState(project?.instructions ?? "");

  useEffect(() => {
    setInstructions(project?.instructions ?? "");
  }, [project?.id, project?.instructions]);

  if (!project) {
    return (
      <div className="hub-page empty-state">
        <FolderOpen size={24} aria-hidden="true" />
        <h1>General chat has no files</h1>
        <p>Open a folder to browse its files and write instructions every agent follows there.</p>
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
          <p>{project.root}</p>
        </div>
      </div>

      <div className="files-grid">
        <section className="surface-card">
          <div className="card-head">
            <h2>Project Files</h2>
          </div>
          <FileTree key={project.id} projectId={project.id} onSelectFile={openFilePreview} />
        </section>

        <section className="surface-card">
          <div className="card-head">
            <div>
              <h2>
                <label htmlFor="project-instructions-box">Project Instructions</label>
              </h2>
              <p className="card-sub">
                Shared across every agent CLI you run inside this project.
              </p>
            </div>
          </div>
          <textarea
            id="project-instructions-box"
            className="instructions-box"
            value={instructions}
            placeholder="Guidance every AI agent should follow in this project..."
            onChange={(e) => setInstructions(e.target.value)}
            onBlur={() =>
              instructions !== project.instructions &&
              updateProject(project.id, { instructions })
            }
          />
        </section>
      </div>
    </div>
  );
}
