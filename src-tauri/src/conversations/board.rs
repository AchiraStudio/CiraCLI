//! The task board: what is to be done, in what order, and how far each piece is.

use crate::app::errors::{AppError, AppResult};
use crate::database::Db;
use rusqlite::{Connection, Row, params};
use serde::{Deserialize, Serialize};
use tauri::State;

pub const STATES: &[&str] = &["draft", "ready", "running", "review", "accepted", "rejected", "failed"];

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Task {
    pub id: String,
    pub project_id: String,
    pub conversation_id: Option<String>,
    pub title: String,
    pub description: String,
    /// What has to be true for the task to count as done.
    pub acceptance: String,
    pub role: String,
    /// 1 is highest, 3 lowest.
    pub priority: i64,
    pub depends_on: Vec<String>,
    pub state: String,
    pub isolated: bool,
    pub created_at: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskInput {
    pub id: Option<String>,
    pub project_id: String,
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub acceptance: String,
    pub role: String,
    pub priority: i64,
    #[serde(default)]
    pub depends_on: Vec<String>,
    pub isolated: bool,
}

const COLS: &str =
    "id, project_id, conversation_id, title, description, acceptance, role, priority, depends_on, state, isolated, created_at";

fn map(r: &Row) -> rusqlite::Result<Task> {
    Ok(Task {
        id: r.get(0)?,
        project_id: r.get(1)?,
        conversation_id: r.get(2)?,
        title: r.get(3)?,
        description: r.get(4)?,
        acceptance: r.get(5)?,
        role: r.get(6)?,
        priority: r.get(7)?,
        depends_on: serde_json::from_str(&r.get::<_, String>(8)?).unwrap_or_default(),
        state: r.get(9)?,
        isolated: r.get(10)?,
        created_at: r.get(11)?,
    })
}

pub fn list(conn: &Connection, project_id: &str) -> AppResult<Vec<Task>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {COLS} FROM tasks WHERE project_id = ?1 ORDER BY priority, created_at, rowid"
    ))?;
    let rows = stmt.query_map([project_id], map)?.collect::<Result<_, _>>()?;
    Ok(rows)
}

fn get(conn: &Connection, id: &str) -> AppResult<Task> {
    conn.query_row(&format!("SELECT {COLS} FROM tasks WHERE id = ?1"), [id], map)
        .map_err(Into::into)
}

pub fn save(conn: &Connection, input: TaskInput) -> AppResult<Task> {
    let title = input.title.trim();
    if title.is_empty() {
        return Err(AppError::Invalid("give the task a title".into()));
    }
    let id = input.id.unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let depends: Vec<&String> = input.depends_on.iter().filter(|d| **d != id).collect();
    conn.execute(
        "INSERT INTO tasks (id, project_id, title, description, acceptance, role, priority, depends_on, isolated)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
         ON CONFLICT(id) DO UPDATE SET title = ?3, description = ?4, acceptance = ?5, role = ?6, priority = ?7,
             depends_on = ?8, isolated = ?9, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ','now')",
        params![
            id,
            input.project_id,
            title,
            input.description.trim(),
            input.acceptance.trim(),
            input.role,
            input.priority.clamp(1, 3),
            serde_json::to_string(&depends).unwrap_or_else(|_| "[]".into()),
            input.isolated,
        ],
    )?;
    get(conn, &id)
}

pub fn set_state(conn: &Connection, id: &str, state: &str, conversation_id: Option<&str>) -> AppResult<Task> {
    if !STATES.contains(&state) {
        return Err(AppError::Invalid("unknown task state".into()));
    }
    conn.execute(
        "UPDATE tasks SET state = ?2, conversation_id = COALESCE(?3, conversation_id),
             updated_at = strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id = ?1",
        params![id, state, conversation_id],
    )?;
    get(conn, id)
}

/// Tasks that were running when the app closed are not running any more.
pub fn mark_stopped_on_boot(conn: &Connection) -> AppResult<()> {
    conn.execute("UPDATE tasks SET state = 'failed' WHERE state = 'running'", [])?;
    Ok(())
}

#[tauri::command]
pub async fn task_list(db: State<'_, Db>, project_id: String) -> AppResult<Vec<Task>> {
    list(&db.0.lock().unwrap(), &project_id)
}

#[tauri::command]
pub async fn task_save(db: State<'_, Db>, input: TaskInput) -> AppResult<Task> {
    save(&db.0.lock().unwrap(), input)
}

#[tauri::command]
pub async fn task_set_state(
    db: State<'_, Db>,
    id: String,
    state: String,
    conversation_id: Option<String>,
) -> AppResult<Task> {
    set_state(&db.0.lock().unwrap(), &id, &state, conversation_id.as_deref())
}

#[tauri::command]
pub async fn task_remove(db: State<'_, Db>, id: String) -> AppResult<()> {
    db.0.lock().unwrap().execute("DELETE FROM tasks WHERE id = ?1", [id])?;
    Ok(())
}
