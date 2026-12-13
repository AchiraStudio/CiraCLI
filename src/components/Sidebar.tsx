import { open } from "@tauri-apps/plugin-dialog";
import { useStore } from "../store";

export default function Sidebar() {
  const { projects, selectedId, select, register, update, remove } = useStore();

  async function addProject() {
    const path = await open({ directory: true, multiple: false, title: "Open project folder" });
    if (typeof path === "string") await register(path);
  }

  const row = (p: (typeof projects)[number]) => (
    <li key={p.id} className={p.id === selectedId ? "project active" : "project"}>
      <button className="project-main" onClick={() => select(p.id)} title={p.root}>
        <span className="project-name">{p.name}</span>
        <span className="project-path">{p.root}</span>
      </button>
      <button
        className="icon-btn"
        aria-label={p.pinned ? "Unpin" : "Pin"}
        onClick={() => update(p.id, { pinned: !p.pinned })}
      >
        {p.pinned ? "\u2605" : "\u2606"}
      </button>
      <button className="icon-btn" aria-label="Remove from list" onClick={() => remove(p.id)}>
        &times;
      </button>
    </li>
  );

  const pinned = projects.filter((p) => p.pinned);
  const recent = projects.filter((p) => !p.pinned);

  return (
    <aside className="sidebar">
      <button className="primary" onClick={addProject}>
        Open folder...
      </button>
      {projects.length === 0 && <div className="sidebar-empty">No projects yet</div>}
      {pinned.length > 0 && <div className="sidebar-label">Pinned</div>}
      <ul>{pinned.map(row)}</ul>
      {recent.length > 0 && <div className="sidebar-label">Recent</div>}
      <ul>{recent.map(row)}</ul>
    </aside>
  );
}
