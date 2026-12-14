use super::timeline::Part;
use crate::app::errors::AppResult;
use crate::conversations::service as conversations;
use rusqlite::{params, Connection, Row};
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentRun {
    pub id: String,
    pub conversation_id: String,
    pub project_id: Option<String>,
    pub provider: String,
    pub model: String,
    pub mode: String,
    pub prompt_preview: String,
    pub status: String,
    pub started_at: String,
    pub finished_at: Option<String>,
    pub input_tokens: i64,
    pub output_tokens: i64,
    pub cost_usd: f64,
    pub files_changed: Vec<String>,
    pub error_message: String,
}

fn map_run(r: &Row<'_>) -> rusqlite::Result<AgentRun> {
    let files_json: String = r.get(13)?;
    Ok(AgentRun {
        id: r.get(0)?,
        conversation_id: r.get(1)?,
        project_id: r.get(2)?,
        provider: r.get(3)?,
        model: r.get(4)?,
        mode: r.get(5)?,
        prompt_preview: r.get(6)?,
        status: r.get(7)?,
        started_at: r.get(8)?,
        finished_at: r.get(9)?,
        input_tokens: r.get(10)?,
        output_tokens: r.get(11)?,
        cost_usd: r.get(12)?,
        files_changed: serde_json::from_str(&files_json).unwrap_or_default(),
        error_message: r.get(14)?,
    })
}

const COLS: &str = "id, conversation_id, project_id, provider, model, mode, prompt_preview, status, started_at, finished_at, input_tokens, output_tokens, cost_usd, files_changed, error_message";

/// Runs that were going when the app last closed. Whatever they had produced is
/// put back into their chat.
pub fn mark_interrupted_on_boot(conn: &Connection) -> AppResult<()> {
    let unfinished: Vec<(String, String, String, String)> = {
        let mut stmt = conn.prepare(
            "SELECT conversation_id, provider, model, partial FROM agent_runs
             WHERE status IN ('running', 'queued') AND partial != ''",
        )?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?;
        rows.collect::<Result<_, _>>()?
    };
    for (conversation_id, provider, model, partial) in unfinished {
        let mut parts: Vec<Part> = serde_json::from_str(&partial).unwrap_or_default();
        let note = "[Interrupted: CiraCLI closed during this run]";
        let said: String = parts
            .iter()
            .filter_map(|p| match p {
                Part::Text { text } => Some(text.as_str()),
                Part::Step(_) => None,
            })
            .collect();
        let content = format!("{said}\n\n{note}").trim().to_string();
        let Ok(message) = conversations::add_message(conn, &conversation_id, "assistant", &content, &provider, &model, 0, 0, 0.0)
        else {
            continue;
        };
        if parts.iter().any(|p| matches!(p, Part::Step(_))) {
            parts.push(Part::Text { text: note.to_string() });
            for part in &mut parts {
                if let Part::Step(step) = part {
                    step.done = true;
                }
            }
            conversations::set_parts(conn, &message.id, &parts)?;
        }
    }
    conn.execute(
        "UPDATE agent_runs SET status = 'interrupted', partial = '', finished_at = strftime('%Y-%m-%dT%H:%M:%fZ','now')
         WHERE status IN ('running', 'queued')",
        [],
    )?;
    Ok(())
}

pub fn set_status(conn: &Connection, id: &str, status: &str) -> AppResult<AgentRun> {
    conn.execute("UPDATE agent_runs SET status = ?2 WHERE id = ?1", params![id, status])?;
    get(conn, id)
}

pub fn set_partial(conn: &Connection, id: &str, parts: &[Part]) {
    let json = serde_json::to_string(parts).unwrap_or_default();
    let _ = conn.execute("UPDATE agent_runs SET partial = ?2 WHERE id = ?1", params![id, json]);
}

pub fn create(
    conn: &Connection,
    conversation_id: &str,
    project_id: Option<&str>,
    provider: &str,
    model: &str,
    mode: &str,
    prompt_preview: &str,
) -> AppResult<AgentRun> {
    let id = uuid::Uuid::new_v4().to_string();
    let preview: String = prompt_preview
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(96)
        .collect();
    conn.execute(
        "INSERT INTO agent_runs (id, conversation_id, project_id, provider, model, mode, prompt_preview, status)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'running')",
        params![id, conversation_id, project_id, provider, model, mode, preview],
    )?;
    get(conn, &id)
}

pub fn finish(
    conn: &Connection,
    id: &str,
    status: &str,
    input_tokens: i64,
    output_tokens: i64,
    cost_usd: f64,
    files_changed: &[String],
    error_message: &str,
) -> AppResult<AgentRun> {
    let files_json = serde_json::to_string(files_changed).unwrap_or_else(|_| "[]".into());
    conn.execute(
        "UPDATE agent_runs
         SET status = ?2, partial = '', finished_at = strftime('%Y-%m-%dT%H:%M:%fZ','now'),
             input_tokens = ?3, output_tokens = ?4, cost_usd = ?5,
             files_changed = ?6, error_message = ?7
         WHERE id = ?1",
        params![id, status, input_tokens, output_tokens, cost_usd, files_json, error_message],
    )?;
    get(conn, id)
}

pub fn get(conn: &Connection, id: &str) -> AppResult<AgentRun> {
    conn.query_row(&format!("SELECT {COLS} FROM agent_runs WHERE id = ?1"), [id], map_run)
        .map_err(Into::into)
}

pub fn list(conn: &Connection, project_id: Option<&str>, limit: usize) -> AppResult<Vec<AgentRun>> {
    let lim = limit.clamp(1, 100) as i64;
    let mut stmt = conn.prepare(&format!(
        "SELECT {COLS} FROM agent_runs
         WHERE status IN ('running', 'queued') OR project_id IS ?1 OR ?1 IS NULL
         ORDER BY CASE WHEN status IN ('running', 'queued') THEN 0 ELSE 1 END, started_at DESC
         LIMIT ?2"
    ))?;
    let rows = stmt.query_map(params![project_id, lim], map_run)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::conversations::service as conv;
    use crate::database::open_memory;

    #[test]
    fn run_lifecycle_and_recovery() {
        let conn = open_memory();
        let c = conv::create(&conn, None, None, "agy", "m", "chat", 1_000_000).unwrap();
        let r = create(&conn, &c.id, None, "agy", "m", "chat", "Fix login bug").unwrap();
        assert_eq!(r.status, "running");

        mark_interrupted_on_boot(&conn).unwrap();
        assert_eq!(get(&conn, &r.id).unwrap().status, "interrupted");

        let r2 = create(&conn, &c.id, None, "claude_code", "sonnet", "plan", "Audit").unwrap();
        let done = finish(&conn, &r2.id, "completed", 120, 45, 0.002, &["src/a.rs".into()], "").unwrap();
        assert_eq!(done.status, "completed");
        assert_eq!(done.files_changed, vec!["src/a.rs"]);
        assert_eq!(list(&conn, None, 20).unwrap().len(), 2);
    }
}
