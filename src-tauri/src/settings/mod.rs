//! App settings, per-project context controls, the activity log, and backups.

use crate::app::errors::{AppError, AppResult};
use crate::app::redact::redact;
use crate::database::{self, Db};
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager, State};

pub const DB_FILE: &str = "ciracli.db";
const IMPORT_FILE: &str = "ciracli.db.import";
const ACTIVITY_KEPT: i64 = 2_000;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppSettings {
    /// Agents running at once; the rest wait their turn. 0 means no limit.
    pub max_parallel_runs: u32,
    /// A run is stopped after this long. 0 means never.
    pub run_timeout_minutes: u32,
    /// Save a git checkpoint before a run that may change files.
    pub checkpoint_before_run: bool,
    /// Claude Code permission rules that are always refused, e.g. `Bash(rm:*)`.
    pub denied_rules: Vec<String>,
    /// How often the agent CLIs are checked for updates. 0 turns checks off.
    pub cli_check_minutes: u32,
    /// Install CLI updates by themselves, but only while no agent is running.
    pub cli_auto_update: bool,
    /// Download CiraCode updates in the background; they apply while it is closed.
    pub ciracode_auto_update: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            max_parallel_runs: 3,
            run_timeout_minutes: 0,
            checkpoint_before_run: false,
            denied_rules: Vec::new(),
            cli_check_minutes: 5,
            cli_auto_update: true,
            ciracode_auto_update: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Layers {
    pub instructions: bool,
    pub knowledge: bool,
    pub code_map: bool,
    pub skills: bool,
}

impl Default for Layers {
    fn default() -> Self {
        Self { instructions: true, knowledge: true, code_map: true, skills: true }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct CheckCommand {
    pub label: String,
    pub command: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ProjectContext {
    /// Files whose text goes with every request, relative to the project.
    pub pinned: Vec<String>,
    /// Paths left out of the index and code map, and that agents are told to avoid.
    pub excluded: Vec<String>,
    pub layers: Layers,
    /// MCP server names switched off for this project.
    pub mcp_off: Vec<String>,
    /// Build and test commands the user added.
    pub commands: Vec<CheckCommand>,
}

impl ProjectContext {
    pub fn is_excluded(&self, rel: &str) -> bool {
        let rel = rel.replace('\\', "/");
        self.excluded.iter().any(|entry| {
            let entry = entry.trim().replace('\\', "/");
            let entry = entry.trim_end_matches('/');
            if entry.is_empty() {
                false
            } else if let Some(suffix) = entry.strip_prefix('*') {
                rel.ends_with(suffix)
            } else {
                rel == entry || rel.starts_with(&format!("{entry}/"))
            }
        })
    }
}

pub fn load(conn: &Connection) -> AppSettings {
    conn.query_row("SELECT json FROM app_settings WHERE id = 1", [], |r| r.get::<_, String>(0))
        .optional()
        .ok()
        .flatten()
        .and_then(|json| serde_json::from_str(&json).ok())
        .unwrap_or_default()
}

fn store(conn: &Connection, settings: &AppSettings) -> AppResult<()> {
    let json = serde_json::to_string(settings).map_err(|e| AppError::Internal(e.to_string()))?;
    conn.execute(
        "INSERT INTO app_settings (id, json) VALUES (1, ?1) ON CONFLICT(id) DO UPDATE SET json = ?1",
        [json],
    )?;
    Ok(())
}

pub fn project_context(conn: &Connection, project_id: &str) -> ProjectContext {
    conn.query_row("SELECT context_json FROM projects WHERE id = ?1", [project_id], |r| r.get::<_, String>(0))
        .ok()
        .and_then(|json| serde_json::from_str(&json).ok())
        .unwrap_or_default()
}

/// Records something worth auditing. Failing to record never stops the action.
pub fn log(conn: &Connection, project_id: Option<&str>, conversation_id: Option<&str>, kind: &str, summary: &str) {
    let summary: String = redact(summary).chars().take(400).collect();
    let _ = conn.execute(
        "INSERT INTO activity_events (project_id, conversation_id, kind, summary) VALUES (?1, ?2, ?3, ?4)",
        params![project_id, conversation_id, kind, summary],
    );
    let _ = conn.execute(
        "DELETE FROM activity_events WHERE id <= (SELECT MAX(id) FROM activity_events) - ?1",
        [ACTIVITY_KEPT],
    );
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivityEvent {
    pub id: i64,
    pub at: String,
    pub project_id: Option<String>,
    pub conversation_id: Option<String>,
    pub kind: String,
    pub summary: String,
}

#[tauri::command]
pub async fn settings_get(db: State<'_, Db>) -> AppResult<AppSettings> {
    Ok(load(&db.0.lock().unwrap()))
}

#[tauri::command]
pub async fn settings_set(db: State<'_, Db>, settings: AppSettings) -> AppResult<AppSettings> {
    let mut settings = settings;
    settings.denied_rules = settings
        .denied_rules
        .iter()
        .map(|r| r.trim().to_string())
        .filter(|r| !r.is_empty())
        .collect();
    let conn = db.0.lock().unwrap();
    store(&conn, &settings)?;
    log(&conn, None, None, "settings", "App settings changed");
    Ok(settings)
}

#[tauri::command]
pub async fn project_context_get(db: State<'_, Db>, project_id: String) -> AppResult<ProjectContext> {
    Ok(project_context(&db.0.lock().unwrap(), &project_id))
}

#[tauri::command]
pub async fn project_context_set(
    db: State<'_, Db>,
    project_id: String,
    context: ProjectContext,
) -> AppResult<ProjectContext> {
    let json = serde_json::to_string(&context).map_err(|e| AppError::Internal(e.to_string()))?;
    let conn = db.0.lock().unwrap();
    conn.execute("UPDATE projects SET context_json = ?2 WHERE id = ?1", params![project_id, json])?;
    // Excluded files must leave the search index too.
    conn.execute("DELETE FROM file_search WHERE project_id = ?1", [&project_id])?;
    conn.execute("DELETE FROM file_search_meta WHERE project_id = ?1", [&project_id])?;
    log(&conn, Some(&project_id), None, "context", "Project context controls changed");
    Ok(context)
}

#[tauri::command]
pub async fn activity_list(db: State<'_, Db>, project_id: Option<String>) -> AppResult<Vec<ActivityEvent>> {
    let conn = db.0.lock().unwrap();
    let mut stmt = conn.prepare(
        "SELECT id, at, project_id, conversation_id, kind, summary FROM activity_events
         WHERE ?1 IS NULL OR project_id = ?1 ORDER BY id DESC LIMIT 300",
    )?;
    let rows = stmt
        .query_map([project_id], |r| {
            Ok(ActivityEvent {
                id: r.get(0)?,
                at: r.get(1)?,
                project_id: r.get(2)?,
                conversation_id: r.get(3)?,
                kind: r.get(4)?,
                summary: r.get(5)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(rows)
}

#[tauri::command]
pub async fn activity_clear(db: State<'_, Db>) -> AppResult<()> {
    db.0.lock().unwrap().execute("DELETE FROM activity_events", [])?;
    Ok(())
}

/// Chats, projects, notes, tasks and settings in one file. API keys stay in the
/// system's credential store and attached files stay where they are.
#[tauri::command]
pub async fn backup_export(db: State<'_, Db>, path: String) -> AppResult<()> {
    let target = PathBuf::from(&path);
    if target.exists() {
        std::fs::remove_file(&target)?;
    }
    let conn = db.0.lock().unwrap();
    conn.execute("VACUUM INTO ?1", [path.as_str()])?;
    log(&conn, None, None, "backup", "Backup exported");
    Ok(())
}

fn check_backup(path: &Path) -> AppResult<()> {
    let bad = || AppError::Invalid("That file is not a CiraCLI backup.".into());
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(|_| bad())?;
    let version: i64 = conn
        .pragma_query_value(None, "user_version", |r| r.get(0))
        .map_err(|_| bad())?;
    if version > database::version() {
        return Err(AppError::Invalid("That backup was made by a newer CiraCLI. Update first.".into()));
    }
    conn.query_row("SELECT COUNT(*) FROM conversations", [], |r| r.get::<_, i64>(0))
        .map_err(|_| bad())?;
    Ok(())
}

/// Sets a backup aside to replace the database the next time the app starts.
#[tauri::command]
pub async fn backup_import(app: AppHandle, path: String) -> AppResult<()> {
    let source = PathBuf::from(&path);
    check_backup(&source)?;
    let dir = app.path().app_data_dir().map_err(|e| AppError::Internal(e.to_string()))?;
    std::fs::copy(source, dir.join(IMPORT_FILE))?;
    Ok(())
}

/// Called before the database is opened. The replaced one is kept beside it.
pub fn apply_pending_import(dir: &Path) {
    let pending = dir.join(IMPORT_FILE);
    if !pending.is_file() {
        return;
    }
    let db = dir.join(DB_FILE);
    if db.is_file() && std::fs::rename(&db, dir.join("ciracli.db.before-import")).is_err() {
        tracing::error!("could not set the old database aside; import skipped");
        return;
    }
    for side in ["ciracli.db-wal", "ciracli.db-shm"] {
        let _ = std::fs::remove_file(dir.join(side));
    }
    if let Err(error) = std::fs::rename(&pending, &db) {
        tracing::error!(%error, "could not apply the imported backup");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn excludes_folders_files_and_suffixes() {
        let ctx = ProjectContext {
            excluded: vec!["secrets/".into(), "*.bin".into(), "a/b.txt".into()],
            ..Default::default()
        };
        assert!(ctx.is_excluded("secrets/key.json"));
        assert!(ctx.is_excluded("data\\blob.bin"));
        assert!(ctx.is_excluded("a/b.txt"));
        assert!(!ctx.is_excluded("secretsauce.md"));
    }

    #[test]
    fn keeps_settings_between_reads() {
        let conn = database::open_memory();
        assert_eq!(load(&conn).max_parallel_runs, 3);
        store(&conn, &AppSettings { max_parallel_runs: 1, ..Default::default() }).unwrap();
        assert_eq!(load(&conn).max_parallel_runs, 1);
    }
}
