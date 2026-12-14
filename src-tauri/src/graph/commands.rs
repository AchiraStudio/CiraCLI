//! Keeps the open project's graph current: on file changes, and every 15 seconds
//! in case a change was missed.
use super::{Cache, ProjectGraph, brief, report};
use crate::app::errors::{AppError, AppResult};
use crate::database::Db;
use crate::projects::service as project_service;
use notify::{RecursiveMode, Watcher};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};

const INTERVAL: Duration = Duration::from_secs(15);

struct Active {
    project_id: String,
    /// Dropping or signalling this stops the watcher thread.
    stop: Sender<Signal>,
}

enum Signal {
    Changed,
    Rebuild,
    Stop,
}

#[derive(Default)]
pub struct Graphs {
    active: Mutex<Option<Active>>,
    current: Arc<Mutex<Option<(String, Arc<ProjectGraph>)>>>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct GraphUpdated {
    project_id: String,
    files: usize,
    links: usize,
}

fn folder(app: &AppHandle, project_id: &str) -> Option<PathBuf> {
    app.path().app_data_dir().ok().map(|d| d.join("graphs").join(project_id))
}

/// The map to send with a run, plus the folder holding the full report.
pub fn for_run(app: &AppHandle, project_id: &str) -> Option<(String, PathBuf)> {
    let dir = folder(app, project_id)?;
    let raw = std::fs::read_to_string(dir.join("graph.json")).ok()?;
    let graph: ProjectGraph = serde_json::from_str(&raw).ok()?;
    let text = brief(&graph, &dir.join("GRAPH_REPORT.md").to_string_lossy());
    (!text.is_empty()).then_some((text, dir))
}

fn publish(app: &AppHandle, project_id: &str, name: &str, mut graph: ProjectGraph) {
    let graphs = app.state::<Graphs>();
    graph.built_at = app
        .state::<Db>()
        .0
        .lock()
        .ok()
        .and_then(|c| c.query_row("SELECT strftime('%Y-%m-%dT%H:%M:%fZ','now')", [], |r| r.get(0)).ok())
        .unwrap_or_default();
    if let Some(dir) = folder(app, project_id)
        && std::fs::create_dir_all(&dir).is_ok()
    {
        let _ = std::fs::write(dir.join("graph.json"), serde_json::to_string(&graph).unwrap_or_default());
        let _ = std::fs::write(dir.join("GRAPH_REPORT.md"), report(&graph, name));
    }
    let update = GraphUpdated { project_id: project_id.into(), files: graph.files.len(), links: graph.edges.len() };
    *graphs.current.lock().unwrap() = Some((project_id.into(), Arc::new(graph)));
    let _ = app.emit("graph:updated", update);
}

/// Starts keeping `project_id`'s graph current, replacing any earlier watch.
#[tauri::command]
pub async fn graph_watch(
    app: AppHandle,
    db: State<'_, Db>,
    graphs: State<'_, Graphs>,
    project_id: Option<String>,
) -> AppResult<()> {
    let project = match &project_id {
        Some(id) => Some(project_service::get(&db.0.lock().unwrap(), id)?),
        None => None,
    };
    let mut active = graphs.active.lock().unwrap();
    if active.as_ref().map(|a| &a.project_id) == project_id.as_ref() {
        return Ok(());
    }
    if let Some(old) = active.take() {
        let _ = old.stop.send(Signal::Stop);
    }
    let Some(project) = project else { return Ok(()) };

    let (tx, rx) = mpsc::channel();
    *active = Some(Active { project_id: project.id.clone(), stop: tx.clone() });
    let root = PathBuf::from(&project.root);
    std::thread::spawn(move || {
        let watched = root.clone();
        let mut watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
            if let Ok(event) = event
                && !event.kind.is_access()
                && event.paths.iter().any(|p| super::is_relevant(&watched, p))
            {
                let _ = tx.send(Signal::Changed);
            }
        })
        .ok();
        if let Some(w) = watcher.as_mut() {
            let _ = w.watch(&root, RecursiveMode::Recursive);
        }
        let mut cache = Cache::default();
        let mut force = true;
        loop {
            if let Some(graph) = cache.refresh(&root, force) {
                publish(&app, &project.id, &project.name, graph);
            }
            force = false;
            match rx.recv_timeout(INTERVAL) {
                Ok(Signal::Stop) | Err(RecvTimeoutError::Disconnected) => return,
                Ok(Signal::Rebuild) => force = true,
                // Let a burst of writes settle before reading.
                Ok(Signal::Changed) => {
                    let mut stop = false;
                    while let Ok(next) = rx.recv_timeout(Duration::from_millis(900)) {
                        stop |= matches!(next, Signal::Stop);
                        force |= matches!(next, Signal::Rebuild);
                    }
                    if stop {
                        return;
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
            }
        }
    });
    Ok(())
}

#[tauri::command]
pub async fn graph_get(
    app: AppHandle,
    graphs: State<'_, Graphs>,
    project_id: String,
) -> AppResult<Option<ProjectGraph>> {
    if let Some((id, graph)) = graphs.current.lock().unwrap().as_ref()
        && *id == project_id
    {
        return Ok(Some((**graph).clone()));
    }
    let Some(dir) = folder(&app, &project_id) else { return Ok(None) };
    Ok(std::fs::read_to_string(dir.join("graph.json"))
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok()))
}

#[tauri::command]
pub async fn graph_rebuild(graphs: State<'_, Graphs>) -> AppResult<()> {
    match graphs.active.lock().unwrap().as_ref() {
        Some(a) => a.stop.send(Signal::Rebuild).map_err(|e| AppError::Internal(e.to_string())),
        None => Err(AppError::Invalid("open a project first".into())),
    }
}

#[tauri::command]
pub async fn graph_report(app: AppHandle, project_id: String) -> AppResult<String> {
    let dir = folder(&app, &project_id).ok_or_else(|| AppError::Internal("no app data folder".into()))?;
    std::fs::read_to_string(dir.join("GRAPH_REPORT.md"))
        .map_err(|_| AppError::NotFound("the graph has not been built yet".into()))
}
