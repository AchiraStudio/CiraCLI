import { useEffect } from "react";
import TitleBar from "./components/TitleBar";
import Sidebar from "./components/Sidebar";
import ProjectView from "./components/ProjectView";
import { useStore } from "./store";
import "./App.css";

export default function App() {
  const { projects, selectedId, error, load, clearError } = useStore();
  useEffect(() => {
    load();
  }, [load]);

  const project = projects.find((p) => p.id === selectedId);

  return (
    <div className="shell">
      <TitleBar />
      <div className="body">
        <Sidebar />
        <main className="main">
          {error && (
            <div className="banner error" onClick={clearError}>
              {error}
            </div>
          )}
          {project ? (
            <ProjectView key={project.id} project={project} />
          ) : (
            <div className="empty">
              <h1>CiraCLI</h1>
              <p>Open a project folder to get started.</p>
            </div>
          )}
        </main>
      </div>
    </div>
  );
}
