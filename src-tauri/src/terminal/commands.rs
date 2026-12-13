use super::manager::{Attached, TerminalInfo, Terminals};
use crate::app::errors::{AppError, AppResult};
use crate::database::Db;
use crate::projects::service;
use std::path::PathBuf;
use tauri::{AppHandle, State};

fn home() -> Option<PathBuf> {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from)
}

/// Resolves the working directory. With a project it must stay inside the project root.
fn resolve_cwd(db: &Db, project_id: &Option<String>, cwd: Option<String>) -> AppResult<String> {
    let dir = match project_id {
        Some(pid) => {
            let project = service::get(&db.0.lock().unwrap(), pid)?;
            let root = service::canonical_dir(std::path::Path::new(&project.root))?;
            let dir = match cwd {
                Some(c) => service::canonical_dir(&root.join(c))?,
                None => root.clone(),
            };
            if !dir.starts_with(&root) {
                return Err(AppError::Invalid("terminal folder must be inside the project".into()));
            }
            dir
        }
        None => match cwd {
            Some(c) => service::canonical_dir(std::path::Path::new(&c))?,
            None => home().ok_or_else(|| AppError::Invalid("no home folder found".into()))?,
        },
    };
    Ok(dir.to_string_lossy().to_string())
}

#[tauri::command]
pub async fn terminal_open(
    app: AppHandle,
    db: State<'_, Db>,
    terms: State<'_, Terminals>,
    project_id: Option<String>,
    cwd: Option<String>,
    cols: u16,
    rows: u16,
) -> AppResult<TerminalInfo> {
    let cwd = resolve_cwd(&db, &project_id, cwd)?;
    terms.open(&app, project_id, cwd, cols, rows)
}

#[tauri::command]
pub async fn terminal_write(terms: State<'_, Terminals>, id: String, data: String) -> AppResult<()> {
    terms.write(&id, data.as_bytes())
}

#[tauri::command]
pub async fn terminal_resize(terms: State<'_, Terminals>, id: String, cols: u16, rows: u16) -> AppResult<()> {
    terms.resize(&id, cols, rows)
}

#[tauri::command]
pub async fn terminal_attach(terms: State<'_, Terminals>, id: String, after_seq: u64) -> AppResult<Attached> {
    terms.attach(&id, after_seq)
}

#[tauri::command]
pub async fn terminal_list(terms: State<'_, Terminals>) -> AppResult<Vec<TerminalInfo>> {
    Ok(terms.list())
}

#[tauri::command]
pub async fn terminal_close(terms: State<'_, Terminals>, id: String) -> AppResult<()> {
    terms.close(&id)
}
