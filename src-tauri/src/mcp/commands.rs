use super::probe;
use super::secrets;
use super::service::{self, McpServer, McpUpsertInput};
use super::sync::{self, DiscoveredMcp, McpSyncPreviewItem, SyncReportItem};
use crate::app::errors::AppResult;
use crate::database::Db;
use crate::projects::service as project_service;
use std::path::PathBuf;
use tauri::{AppHandle, Manager, State};

fn regenerate_launch_configs(app: &AppHandle, db: &Db) -> AppResult<Vec<SyncReportItem>> {
    let dir = app.path().app_data_dir().map_err(|e| crate::app::errors::AppError::Internal(e.to_string()))?;
    let servers = service::list(&db.0.lock().unwrap())?;
    sync::write_launch_configs(&dir, &servers, None)
}

fn audit(db: &Db, summary: &str) {
    crate::settings::log(&db.0.lock().unwrap(), None, None, "mcp", summary);
}

#[tauri::command]
pub async fn mcp_list(db: State<'_, Db>) -> AppResult<Vec<McpServer>> {
    service::list(&db.0.lock().unwrap())
}

#[tauri::command]
pub async fn mcp_upsert(app: AppHandle, db: State<'_, Db>, input: McpUpsertInput) -> AppResult<McpServer> {
    let server = service::upsert(&db.0.lock().unwrap(), input)?;
    audit(&db, &format!("MCP server saved: {}", server.name));
    let _ = regenerate_launch_configs(&app, &db);
    Ok(server)
}

#[tauri::command]
pub async fn mcp_set_enabled(app: AppHandle, db: State<'_, Db>, id: String, enabled: bool) -> AppResult<McpServer> {
    let server = service::set_enabled(&db.0.lock().unwrap(), &id, enabled)?;
    let _ = regenerate_launch_configs(&app, &db);
    Ok(server)
}

#[tauri::command]
pub async fn mcp_set_targets(
    app: AppHandle,
    db: State<'_, Db>,
    id: String,
    targets: Vec<String>,
) -> AppResult<McpServer> {
    let server = service::set_targets(&db.0.lock().unwrap(), &id, targets)?;
    let _ = regenerate_launch_configs(&app, &db);
    Ok(server)
}

#[tauri::command]
pub async fn mcp_remove(app: AppHandle, db: State<'_, Db>, id: String) -> AppResult<()> {
    service::remove(&db.0.lock().unwrap(), &id)?;
    audit(&db, "MCP server removed");
    let _ = regenerate_launch_configs(&app, &db);
    Ok(())
}

#[tauri::command]
pub async fn mcp_set_blocked_tools(db: State<'_, Db>, id: String, tools: Vec<String>) -> AppResult<McpServer> {
    service::set_blocked_tools(&db.0.lock().unwrap(), &id, tools)
}

/// Starts or contacts the server and records what it answered.
#[tauri::command]
pub async fn mcp_check(db: State<'_, Db>, id: String, project_id: Option<String>) -> AppResult<McpServer> {
    let (server, root) = {
        let conn = db.0.lock().unwrap();
        let root = match project_id {
            Some(pid) => Some(PathBuf::from(project_service::get(&conn, &pid)?.root)),
            None => None,
        };
        (service::get(&conn, &id)?, root)
    };
    let report = tauri::async_runtime::spawn_blocking(move || {
        probe::check(&secrets::resolve(&server), &sync::source_env_values(root.as_deref()), root.as_deref())
    })
    .await
    .map_err(|e| crate::app::errors::AppError::Internal(e.to_string()))?;
    service::record_check(&db.0.lock().unwrap(), &id, report)
}

#[tauri::command]
pub async fn mcp_discover(
    db: State<'_, Db>,
    project_id: Option<String>,
    ask_clis: Option<bool>,
) -> AppResult<Vec<DiscoveredMcp>> {
    let ask_clis = ask_clis.unwrap_or(false);
    let root = match project_id {
        Some(pid) => {
            let p = project_service::get(&db.0.lock().unwrap(), &pid)?;
            Some(PathBuf::from(p.root))
        }
        None => None,
    };
    tauri::async_runtime::spawn_blocking(move || sync::discover_from_clis(root.as_deref(), ask_clis))
        .await
        .map_err(|e| crate::app::errors::AppError::Internal(e.to_string()))
}

#[tauri::command]
pub async fn mcp_import(
    app: AppHandle,
    db: State<'_, Db>,
    items: Vec<DiscoveredMcp>,
) -> AppResult<Vec<McpServer>> {
    let mut imported = Vec::new();
    {
        let conn = db.0.lock().unwrap();
        for item in items {
            imported.push(service::upsert(&conn, sync::to_upsert(item))?);
        }
    }
    let _ = regenerate_launch_configs(&app, &db);
    Ok(imported)
}

#[tauri::command]
pub async fn mcp_sync_preview(
    db: State<'_, Db>,
    scope: String,
    project_id: Option<String>,
    targets: Vec<String>,
) -> AppResult<Vec<McpSyncPreviewItem>> {
    let (servers, root) = {
        let conn = db.0.lock().unwrap();
        let servers = service::list(&conn)?;
        let root = match project_id {
            Some(pid) => Some(PathBuf::from(project_service::get(&conn, &pid)?.root)),
            None => None,
        };
        (servers, root)
    };
    sync::preview_sync_to_clis(&servers, &scope, root.as_deref(), &targets)
}

#[tauri::command]
pub async fn mcp_sync_to_clis(
    app: AppHandle,
    db: State<'_, Db>,
    scope: String,
    project_id: Option<String>,
    targets: Vec<String>,
) -> AppResult<Vec<SyncReportItem>> {
    audit(&db, &format!("MCP servers written to the {scope} config of: {}", targets.join(", ")));
    let (servers, root) = {
        let conn = db.0.lock().unwrap();
        let servers = service::list(&conn)?.iter().map(secrets::resolve).collect::<Vec<_>>();
        let root = match project_id {
            Some(pid) => Some(PathBuf::from(project_service::get(&conn, &pid)?.root)),
            None => None,
        };
        (servers, root)
    };
    let _ = regenerate_launch_configs(&app, &db);
    sync::sync_to_clis(&servers, &scope, root.as_deref(), &targets)
}

#[tauri::command]
pub async fn mcp_launch_configs(app: AppHandle, db: State<'_, Db>) -> AppResult<Vec<SyncReportItem>> {
    regenerate_launch_configs(&app, &db)
}
