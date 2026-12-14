use super::probe::McpCheck;
use crate::app::errors::{AppError, AppResult};
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const ALL_TARGETS: &[&str] = &["agy", "claude_code", "gemini_cli", "codex", "opencode"];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpServer {
    pub id: String,
    pub name: String,
    pub transport: String,
    pub command: String,
    pub args: Vec<String>,
    pub url: String,
    pub env: BTreeMap<String, String>,
    pub enabled: bool,
    pub targets: Vec<String>,
    pub source_cli: String,
    pub description: String,
    pub tools_count: i64,
    /// Tools the user switched off; enforced for Claude Code runs.
    pub blocked_tools: Vec<String>,
    pub last_check: Option<McpCheck>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpUpsertInput {
    pub id: Option<String>,
    pub name: String,
    pub transport: String,
    pub command: Option<String>,
    pub args: Option<Vec<String>>,
    pub url: Option<String>,
    pub env: Option<BTreeMap<String, String>>,
    pub enabled: Option<bool>,
    pub targets: Option<Vec<String>>,
    pub source_cli: Option<String>,
    pub description: Option<String>,
    pub tools_count: Option<i64>,
}

fn map(r: &Row) -> rusqlite::Result<McpServer> {
    let args_s: String = r.get(4)?;
    let env_s: String = r.get(6)?;
    let targets_s: String = r.get(8)?;
    Ok(McpServer {
        id: r.get(0)?,
        name: r.get(1)?,
        transport: r.get(2)?,
        command: r.get(3)?,
        args: serde_json::from_str(&args_s).unwrap_or_default(),
        url: r.get(5)?,
        env: serde_json::from_str(&env_s).unwrap_or_default(),
        enabled: r.get(7)?,
        targets: serde_json::from_str(&targets_s).unwrap_or_else(|_| ALL_TARGETS.iter().map(|s| s.to_string()).collect()),
        source_cli: r.get(9)?,
        description: r.get(10)?,
        tools_count: r.get(11)?,
        created_at: r.get(12)?,
        updated_at: r.get(13)?,
        blocked_tools: serde_json::from_str(&r.get::<_, String>(14)?).unwrap_or_default(),
        last_check: serde_json::from_str(&r.get::<_, String>(15)?).ok(),
    })
}

const COLS: &str = "id, name, transport, command, args_json, url, env_json, enabled, targets_json, source_cli, description, tools_count, created_at, updated_at, blocked_tools_json, last_check_json";

pub fn list(conn: &Connection) -> AppResult<Vec<McpServer>> {
    let mut stmt = conn.prepare(&format!("SELECT {COLS} FROM mcp_servers ORDER BY enabled DESC, name ASC"))?;
    let rows = stmt.query_map([], map)?.collect::<Result<_, _>>()?;
    Ok(rows)
}

pub fn get(conn: &Connection, id: &str) -> AppResult<McpServer> {
    conn.query_row(&format!("SELECT {COLS} FROM mcp_servers WHERE id = ?1"), [id], map)
        .optional()?
        .ok_or_else(|| AppError::NotFound(format!("mcp server {id}")))
}

pub fn upsert(conn: &Connection, input: McpUpsertInput) -> AppResult<McpServer> {
    let name = input.name.trim().to_string();
    if name.is_empty() {
        return Err(AppError::Invalid("MCP server name cannot be empty".into()));
    }
    let transport = match input.transport.as_str() {
        "stdio" | "http" | "sse" => input.transport.clone(),
        _ => return Err(AppError::Invalid("transport must be stdio, http, or sse".into())),
    };
    let command = input.command.unwrap_or_default().trim().to_string();
    let url = input.url.unwrap_or_default().trim().to_string();
    if transport == "stdio" && command.is_empty() {
        return Err(AppError::Invalid("stdio MCP server requires a command".into()));
    }
    if transport != "stdio" && url.is_empty() {
        return Err(AppError::Invalid("remote MCP server requires a URL".into()));
    }

    let args_json = serde_json::to_string(&input.args.unwrap_or_default()).unwrap_or_else(|_| "[]".into());
    let targets = input
        .targets
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| ALL_TARGETS.iter().map(|s| s.to_string()).collect());
    let targets_json = serde_json::to_string(&targets).unwrap_or_else(|_| "[]".into());
    let enabled = input.enabled.unwrap_or(true);
    let source_cli = input.source_cli.unwrap_or_else(|| "ciracli".into());
    let description = input.description.unwrap_or_default();
    let tools_count = input.tools_count.unwrap_or(0);

    let id = match input.id {
        Some(id) => id,
        None => conn
            .query_row("SELECT id FROM mcp_servers WHERE name = ?1", [&name], |r| r.get(0))
            .optional()?
            .unwrap_or_else(|| uuid::Uuid::new_v4().to_string()),
    };
    // Secrets go to the credential store before anything reaches the database.
    let mut env = input.env.unwrap_or_default();
    super::secrets::protect(&id, &mut env)?;
    let env_json = serde_json::to_string(&env).unwrap_or_else(|_| "{}".into());

    conn.execute(
        "INSERT INTO mcp_servers (id, name, transport, command, args_json, url, env_json, enabled, targets_json, source_cli, description, tools_count)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
         ON CONFLICT(id) DO UPDATE SET
           name = excluded.name,
           transport = excluded.transport,
           command = excluded.command,
           args_json = excluded.args_json,
           url = excluded.url,
           env_json = excluded.env_json,
           enabled = excluded.enabled,
           targets_json = excluded.targets_json,
           source_cli = excluded.source_cli,
           description = excluded.description,
           tools_count = excluded.tools_count,
           updated_at = strftime('%Y-%m-%dT%H:%M:%fZ','now')",
        params![
            id,
            name,
            transport,
            command,
            args_json,
            url,
            env_json,
            enabled,
            targets_json,
            source_cli,
            description,
            tools_count
        ],
    )?;

    get(conn, &id)
}

pub fn set_enabled(conn: &Connection, id: &str, enabled: bool) -> AppResult<McpServer> {
    get(conn, id)?;
    conn.execute(
        "UPDATE mcp_servers SET enabled = ?2, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id = ?1",
        params![id, enabled],
    )?;
    get(conn, id)
}

pub fn set_targets(conn: &Connection, id: &str, targets: Vec<String>) -> AppResult<McpServer> {
    get(conn, id)?;
    let targets_json = serde_json::to_string(&targets).unwrap_or_else(|_| "[]".into());
    conn.execute(
        "UPDATE mcp_servers SET targets_json = ?2, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id = ?1",
        params![id, targets_json],
    )?;
    get(conn, id)
}

pub fn set_blocked_tools(conn: &Connection, id: &str, tools: Vec<String>) -> AppResult<McpServer> {
    get(conn, id)?;
    conn.execute(
        "UPDATE mcp_servers SET blocked_tools_json = ?2 WHERE id = ?1",
        params![id, serde_json::to_string(&tools).unwrap_or_else(|_| "[]".into())],
    )?;
    get(conn, id)
}

/// Stores a connection check, carrying the last successful time forward.
pub fn record_check(conn: &Connection, id: &str, mut check: McpCheck) -> AppResult<McpServer> {
    let previous = get(conn, id)?.last_check;
    check.checked_at =
        conn.query_row("SELECT strftime('%Y-%m-%dT%H:%M:%fZ','now')", [], |r| r.get(0))?;
    check.last_ok_at = if check.ok {
        Some(check.checked_at.clone())
    } else {
        previous.and_then(|p| p.last_ok_at)
    };
    conn.execute(
        "UPDATE mcp_servers SET last_check_json = ?2,
             tools_count = CASE WHEN ?3 THEN ?4 ELSE tools_count END WHERE id = ?1",
        params![id, serde_json::to_string(&check).unwrap_or_default(), check.ok, check.tools.len() as i64],
    )?;
    get(conn, id)
}

pub fn remove(conn: &Connection, id: &str) -> AppResult<()> {
    if let Ok(server) = get(conn, id) {
        super::secrets::forget(&server);
    }
    conn.execute("DELETE FROM mcp_servers WHERE id = ?1", [id])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::open_memory;

    #[test]
    fn upsert_defaults_to_all_cli_targets() {
        let conn = open_memory();
        let s = upsert(
            &conn,
            McpUpsertInput {
                id: None,
                name: "filesystem".into(),
                transport: "stdio".into(),
                command: Some("npx".into()),
                args: Some(vec!["-y".into(), "@modelcontextprotocol/server-filesystem".into(), ".".into()]),
                url: None,
                env: None,
                enabled: None,
                targets: None,
                source_cli: Some("claude_code".into()),
                description: Some("Local files".into()),
                tools_count: Some(11),
            },
        )
        .unwrap();
        assert_eq!(s.targets.len(), ALL_TARGETS.len());
        assert!(s.targets.contains(&"agy".to_string()));
        assert!(s.targets.contains(&"gemini_cli".to_string()));
        assert!(s.targets.contains(&"codex".to_string()));
        assert!(s.enabled);
    }
}
