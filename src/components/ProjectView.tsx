import { useEffect, useState } from "react";
import { Project } from "../api";
import { useStore } from "../store";
import FileTree from "./FileTree";
import TerminalPanel from "./TerminalPanel";

type Tab = "overview" | "terminal";

export default function ProjectView({ project }: { project: Project }) {
  const update = useStore((s) => s.update);
  const [tab, setTab] = useState<Tab>("overview");
  const [instructions, setInstructions] = useState(project.instructions);

  useEffect(() => setInstructions(project.instructions), [project.id, project.instructions]);

  return (
    <div className="project-view">
      <div className="project-head">
        <h1>{project.name}</h1>
        <div className="project-meta">
          {project.root}
          {project.isGit && <span className="badge">git</span>}
        </div>
        <div className="view-tabs">
          <button className={tab === "overview" ? "on" : ""} onClick={() => setTab("overview")}>
            Overview
          </button>
          <button className={tab === "terminal" ? "on" : ""} onClick={() => setTab("terminal")}>
            Terminal
          </button>
        </div>
      </div>
      {/* Both stay mounted so terminals keep their state when switching tabs. */}
      <div className="pane" style={{ display: tab === "overview" ? "grid" : "none" }}>
        <section>
          <h2>Files</h2>
          <FileTree key={project.id} projectId={project.id} />
        </section>
        <section>
          <h2>Project instructions</h2>
          <textarea
            value={instructions}
            placeholder="Guidance every agent should follow in this project..."
            onChange={(e) => setInstructions(e.target.value)}
            onBlur={() => instructions !== project.instructions && update(project.id, { instructions })}
          />
        </section>
      </div>
      <div className="pane" style={{ display: tab === "terminal" ? "flex" : "none" }}>
        <TerminalPanel key={project.id} projectId={project.id} />
      </div>
    </div>
  );
}
