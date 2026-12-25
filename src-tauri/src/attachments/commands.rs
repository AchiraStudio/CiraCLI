use super::service::{self, Attachment};
use crate::app::errors::{AppError, AppResult};
use base64::Engine;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager};
use tauri_plugin_opener::OpenerExt;

pub fn root(app: &AppHandle) -> AppResult<PathBuf> {
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|e| AppError::Internal(e.to_string()))?
        .join("attachments");
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

async fn blocking<T: Send + 'static>(work: impl FnOnce() -> AppResult<T> + Send + 'static) -> AppResult<T> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
}

#[tauri::command]
pub async fn attachment_add_path(app: AppHandle, path: String) -> AppResult<Attachment> {
    let root = root(&app)?;
    blocking(move || service::store_file(&root, Path::new(&path))).await
}

/// Pasted files arrive as bytes because the webview never sees their path.
#[tauri::command]
pub async fn attachment_add_data(app: AppHandle, name: String, data: String) -> AppResult<Attachment> {
    let root = root(&app)?;
    blocking(move || {
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(data)
            .map_err(|_| AppError::Invalid("Could not read the pasted file.".into()))?;
        service::store_bytes(&root, &name, &bytes)
    })
    .await
}

#[tauri::command]
pub async fn attachment_add_url(app: AppHandle, url: String) -> AppResult<Attachment> {
    let root = root(&app)?;
    blocking(move || service::download(&root, &url)).await
}

#[tauri::command]
pub async fn attachment_capture(app: AppHandle) -> AppResult<Option<Attachment>> {
    let root = root(&app)?;
    blocking(move || service::capture_region(&root)).await
}

#[tauri::command]
pub async fn attachment_preview(app: AppHandle, path: String) -> AppResult<String> {
    let root = root(&app)?;
    blocking(move || service::data_url(&service::inside(&root, &path)?)).await
}

/// Media opens in its default app. Anything else is only shown in Explorer,
/// so a file written by an agent is never executed by a click.
#[tauri::command]
pub async fn attachment_open(app: AppHandle, path: String) -> AppResult<()> {
    service::inside(&root(&app)?, &path)?;
    let opener = app.opener();
    let result = if service::is_media(service::kind_of(&path)) {
        opener.open_path(path, None::<&str>)
    } else {
        opener.reveal_item_in_dir(path)
    };
    result.map_err(|e| AppError::Internal(e.to_string()))
}

/// Puts the file itself on the clipboard, so it can be pasted into Explorer,
/// a mail or another chat.
#[tauri::command]
pub async fn attachment_copy(app: AppHandle, path: String) -> AppResult<()> {
    let root = root(&app)?;
    blocking(move || {
        service::inside(&root, &path)?;
        service::copy_to_clipboard(Path::new(&path))
    })
    .await
}
