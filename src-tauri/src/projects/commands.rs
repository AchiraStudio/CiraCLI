use super::service::{
    self, FileEntry, FilePreview, GitChangeItem, GitCheckpoint, Project, ProjectKnowledge, ProjectKnowledgeInput,
    ProjectPatch, ProjectStats,
};
use crate::app::errors::{AppError, AppResult};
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
    tauri::async_runtime::spawn_blocking(move || service::project_stats(Path::new(&project.root)))
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
}

#[tauri::command]
pub async fn project_git_status(db: State<'_, Db>, id: String) -> AppResult<Vec<GitChangeItem>> {
    let project = service::get(&db.0.lock().unwrap(), &id)?;
    tauri::async_runtime::spawn_blocking(move || service::git_status(Path::new(&project.root)))
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
}

#[tauri::command]
pub async fn project_git_diff(db: State<'_, Db>, id: String, rel: Option<String>) -> AppResult<String> {
    let project = service::get(&db.0.lock().unwrap(), &id)?;
    tauri::async_runtime::spawn_blocking(move || service::git_diff(Path::new(&project.root), rel.as_deref()))
        .await
        .map_err(|e| crate::app::errors::AppError::Internal(e.to_string()))?
}

fn audit(db: &State<'_, Db>, project_id: &str, kind: &str, summary: &str) {
    crate::settings::log(&db.0.lock().unwrap(), Some(project_id), None, kind, summary);
}

#[tauri::command]
pub async fn project_git_commit(db: State<'_, Db>, id: String, message: String) -> AppResult<String> {
    let project = service::get(&db.0.lock().unwrap(), &id)?;
    audit(&db, &id, "git", &format!("Commit: {message}"));
    tauri::async_runtime::spawn_blocking(move || service::git_commit(Path::new(&project.root), &message))
        .await
        .map_err(|e| crate::app::errors::AppError::Internal(e.to_string()))?
}

#[tauri::command]
pub async fn project_git_checkpoint_list(db: State<'_, Db>, id: String) -> AppResult<Vec<GitCheckpoint>> {
    let project = service::get(&db.0.lock().unwrap(), &id)?;
    tauri::async_runtime::spawn_blocking(move || service::git_checkpoint_list(Path::new(&project.root)))
        .await
        .map_err(|e| crate::app::errors::AppError::Internal(e.to_string()))?
}

#[tauri::command]
pub async fn project_git_checkpoint_create(db: State<'_, Db>, id: String, label: String) -> AppResult<GitCheckpoint> {
    let project = service::get(&db.0.lock().unwrap(), &id)?;
    tauri::async_runtime::spawn_blocking(move || service::git_checkpoint_create(Path::new(&project.root), &label))
        .await
        .map_err(|e| crate::app::errors::AppError::Internal(e.to_string()))?
}

#[tauri::command]
pub async fn project_git_checkpoint_restore(db: State<'_, Db>, id: String, ref_name: String) -> AppResult<String> {
    let project = service::get(&db.0.lock().unwrap(), &id)?;
    audit(&db, &id, "git", &format!("Checkpoint restore: {ref_name}"));
    tauri::async_runtime::spawn_blocking(move || service::git_checkpoint_restore(Path::new(&project.root), &ref_name))
        .await
        .map_err(|e| crate::app::errors::AppError::Internal(e.to_string()))?
}

#[tauri::command]
pub async fn project_git_discard_file(db: State<'_, Db>, id: String, rel: String) -> AppResult<()> {
    let project = service::get(&db.0.lock().unwrap(), &id)?;
    audit(&db, &id, "git", &format!("Discarded changes to {rel}"));
    tauri::async_runtime::spawn_blocking(move || service::git_discard_file(Path::new(&project.root), &rel))
        .await
        .map_err(|e| crate::app::errors::AppError::Internal(e.to_string()))?
}

#[tauri::command]
pub async fn project_knowledge_list(db: State<'_, Db>, project_id: String) -> AppResult<Vec<ProjectKnowledge>> {
    service::knowledge_list(&db.0.lock().unwrap(), &project_id)
}

#[tauri::command]
pub async fn project_knowledge_upsert(db: State<'_, Db>, input: ProjectKnowledgeInput) -> AppResult<ProjectKnowledge> {
    service::knowledge_upsert(&db.0.lock().unwrap(), input)
}

#[tauri::command]
pub async fn project_knowledge_remove(db: State<'_, Db>, id: String) -> AppResult<()> {
    service::knowledge_remove(&db.0.lock().unwrap(), &id)
}
