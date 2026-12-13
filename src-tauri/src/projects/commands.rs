use super::service::{self, FileEntry, FilePreview, GitChangeItem, Project, ProjectPatch, ProjectStats};
use crate::app::errors::AppResult;
use crate::database::Db;
use std::path::Path;
use tauri::State;

#[tauri::command]
pub async fn project_list(db: State<'_, Db>) -> AppResult<Vec<Project>> {
    service::list(&db.0.lock().unwrap())
}

#[tauri::command]
pub async fn project_register(db: State<'_, Db>, path: String) -> AppResult<Project> {
    service::register(&db.0.lock().unwrap(), &path)
}

#[tauri::command]
pub async fn project_open(db: State<'_, Db>, id: String) -> AppResult<Project> {
    service::open(&db.0.lock().unwrap(), &id)
}

#[tauri::command]
pub async fn project_update(db: State<'_, Db>, id: String, patch: ProjectPatch) -> AppResult<Project> {
    service::update(&db.0.lock().unwrap(), &id, patch)
}

#[tauri::command]
pub async fn project_remove(db: State<'_, Db>, id: String) -> AppResult<()> {
    service::remove(&db.0.lock().unwrap(), &id)
}

#[tauri::command]
pub async fn project_list_dir(db: State<'_, Db>, id: String, rel: String) -> AppResult<Vec<FileEntry>> {
    let project = service::get(&db.0.lock().unwrap(), &id)?;
    service::list_dir(Path::new(&project.root), &rel)
}

#[tauri::command]
pub async fn project_read_file(db: State<'_, Db>, id: String, rel: String) -> AppResult<FilePreview> {
    let project = service::get(&db.0.lock().unwrap(), &id)?;
    service::read_file_preview(Path::new(&project.root), &rel)
}

#[tauri::command]
pub async fn project_stats(db: State<'_, Db>, id: String) -> AppResult<ProjectStats> {
    let project = service::get(&db.0.lock().unwrap(), &id)?;
    service::project_stats(Path::new(&project.root))
}

#[tauri::command]
pub async fn project_git_status(db: State<'_, Db>, id: String) -> AppResult<Vec<GitChangeItem>> {
    let project = service::get(&db.0.lock().unwrap(), &id)?;
    service::git_status(Path::new(&project.root))
}
