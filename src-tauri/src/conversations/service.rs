use crate::app::errors::{AppError, AppResult};
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Conversation {
    pub id: String,
    pub project_id: Option<String>,
    pub title: String,
    pub provider: String,
    pub model: String,
    pub mode: String,
    pub context_limit: i64,
    pub created_at: String,
    pub updated_at: String,
    pub message_count: i64,
    pub total_tokens: i64,
    pub archived: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatMessage {
    pub id: String,
    pub conversation_id: String,
    pub role: String,
    pub content: String,
    pub provider: String,
    pub model: String,
    pub input_tokens: i64,
    pub output_tokens: i64,
    pub cost_usd: f64,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackedFile {
    pub id: String,
    pub conversation_id: String,
    pub project_id: Option<String>,
    pub rel_path: String,
    pub action: String,
    pub size_bytes: i64,
    pub created_at: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConversationDetail {
    pub conversation: Conversation,
    pub messages: Vec<ChatMessage>,
    pub files: Vec<TrackedFile>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConversationPatch {
    pub title: Option<String>,
    pub provider: Option<String>,
    pub model: Option<String>,
    pub mode: Option<String>,
    pub context_limit: Option<i64>,
    pub archived: Option<bool>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextBreakdown {
    pub used_tokens: i64,
    pub limit_tokens: i64,
    pub system_tokens: i64,
    pub history_tokens: i64,
    pub mcp_tokens: i64,
    pub files_tokens: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceStats {
    pub total_conversations: i64,
    pub total_messages: i64,
    pub total_input_tokens: i64,
    pub total_output_tokens: i64,
    pub total_cost_usd: f64,
    pub tracked_files_count: i64,
    pub active_mcp_count: i64,
    pub context: ContextBreakdown,
}

fn map_conv(r: &Row) -> rusqlite::Result<Conversation> {
    Ok(Conversation {
        id: r.get(0)?,
        project_id: r.get(1)?,
        title: r.get(2)?,
        provider: r.get(3)?,
        model: r.get(4)?,
        mode: r.get(5)?,
        context_limit: r.get(6)?,
        created_at: r.get(7)?,
        updated_at: r.get(8)?,
        message_count: r.get(9)?,
        total_tokens: r.get(10)?,
        archived: r.get(11)?,
    })
}

fn map_msg(r: &Row) -> rusqlite::Result<ChatMessage> {
    Ok(ChatMessage {
        id: r.get(0)?,
        conversation_id: r.get(1)?,
        role: r.get(2)?,
        content: r.get(3)?,
        provider: r.get(4)?,
        model: r.get(5)?,
        input_tokens: r.get(6)?,
        output_tokens: r.get(7)?,
        cost_usd: r.get(8)?,
        created_at: r.get(9)?,
    })
}

fn map_file(r: &Row) -> rusqlite::Result<TrackedFile> {
    Ok(TrackedFile {
        id: r.get(0)?,
        conversation_id: r.get(1)?,
        project_id: r.get(2)?,
        rel_path: r.get(3)?,
        action: r.get(4)?,
        size_bytes: r.get(5)?,
        created_at: r.get(6)?,
    })
}

const CONV_SELECT: &str = "
SELECT c.id, c.project_id, c.title, c.provider, c.model, c.mode, c.context_limit,
       c.created_at, c.updated_at,
       COALESCE((SELECT COUNT(*) FROM messages m WHERE m.conversation_id = c.id), 0),
       COALESCE((SELECT SUM(m.input_tokens + m.output_tokens) FROM messages m WHERE m.conversation_id = c.id), 0),
       c.archived
FROM conversations c";

/// `None` lists general chats (the ones with no project), not every chat.
pub fn list(conn: &Connection, project_id: Option<&str>) -> AppResult<Vec<Conversation>> {
    let mut stmt = conn.prepare(&format!("{CONV_SELECT} WHERE c.project_id IS ?1 ORDER BY c.updated_at DESC"))?;
    let rows = stmt.query_map([project_id], map_conv)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn get(conn: &Connection, id: &str) -> AppResult<Conversation> {
    conn.query_row(&format!("{CONV_SELECT} WHERE c.id = ?1"), [id], map_conv)
        .optional()?
        .ok_or_else(|| AppError::NotFound(format!("conversation {id}")))
}

pub fn create(
    conn: &Connection,
    project_id: Option<&str>,
    title: Option<&str>,
    provider: &str,
    model: &str,
    mode: &str,
    context_limit: i64,
) -> AppResult<Conversation> {
    let id = uuid::Uuid::new_v4().to_string();
    let title = title.map(str::trim).filter(|t| !t.is_empty()).unwrap_or("New chat");
    conn.execute(
        "INSERT INTO conversations (id, project_id, title, provider, model, mode, context_limit)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![id, project_id, title, provider, model, mode, context_limit.max(8192)],
    )?;
    get(conn, &id)
}

pub fn get_detail(conn: &Connection, id: &str) -> AppResult<ConversationDetail> {
    let conversation = get(conn, id)?;
    let mut msg_stmt = conn.prepare(
        "SELECT id, conversation_id, role, content, provider, model, input_tokens, output_tokens, cost_usd, created_at
         FROM messages WHERE conversation_id = ?1 ORDER BY created_at ASC, rowid ASC",
    )?;
    let messages = msg_stmt.query_map([id], map_msg)?.collect::<Result<Vec<_>, _>>()?;

    let mut file_stmt = conn.prepare(
        "SELECT id, conversation_id, project_id, rel_path, action, size_bytes, created_at
         FROM conversation_files WHERE conversation_id = ?1 ORDER BY created_at DESC",
    )?;
    let files = file_stmt.query_map([id], map_file)?.collect::<Result<Vec<_>, _>>()?;

    Ok(ConversationDetail { conversation, messages, files })
}

pub fn update(conn: &Connection, id: &str, patch: ConversationPatch) -> AppResult<Conversation> {
    get(conn, id)?;
    if let Some(title) = patch.title {
        let t = title.trim();
        if t.is_empty() {
            return Err(AppError::Invalid("title cannot be empty".into()));
        }
        conn.execute(
            "UPDATE conversations SET title = ?2, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id = ?1",
            params![id, t],
        )?;
    }
    if let Some(provider) = patch.provider {
        conn.execute("UPDATE conversations SET provider = ?2 WHERE id = ?1", params![id, provider])?;
    }
    if let Some(model) = patch.model {
        conn.execute("UPDATE conversations SET model = ?2 WHERE id = ?1", params![id, model])?;
    }
    if let Some(mode) = patch.mode {
        conn.execute("UPDATE conversations SET mode = ?2 WHERE id = ?1", params![id, mode])?;
    }
    if let Some(limit) = patch.context_limit {
        conn.execute("UPDATE conversations SET context_limit = ?2 WHERE id = ?1", params![id, limit.max(8192)])?;
    }
    if let Some(archived) = patch.archived {
        conn.execute("UPDATE conversations SET archived = ?2 WHERE id = ?1", params![id, archived])?;
    }
    get(conn, id)
}

pub fn delete(conn: &Connection, id: &str) -> AppResult<()> {
    conn.execute("DELETE FROM conversations WHERE id = ?1", [id])?;
    Ok(())
}

pub fn estimate_tokens(text: &str) -> i64 {
    ((text.chars().count() as f64) / 3.8).ceil() as i64
}

pub fn add_message(
    conn: &Connection,
    conversation_id: &str,
    role: &str,
    content: &str,
    provider: &str,
    model: &str,
    input_tokens: i64,
    output_tokens: i64,
    cost_usd: f64,
) -> AppResult<ChatMessage> {
    let conv = get(conn, conversation_id)?;
    let id = uuid::Uuid::new_v4().to_string();
    conn.execute(
        "INSERT INTO messages (id, conversation_id, role, content, provider, model, input_tokens, output_tokens, cost_usd)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![id, conversation_id, role, content, provider, model, input_tokens, output_tokens, cost_usd],
    )?;
    if role == "user" && conv.title == "New chat" {
        let auto_title: String = content.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(52).collect();
        if !auto_title.is_empty() {
            conn.execute(
                "UPDATE conversations SET title = ?2 WHERE id = ?1",
                params![conversation_id, auto_title],
            )?;
        }
    }
    conn.execute(
        "UPDATE conversations SET updated_at = strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id = ?1",
        [conversation_id],
    )?;
    conn.query_row(
        "SELECT id, conversation_id, role, content, provider, model, input_tokens, output_tokens, cost_usd, created_at
         FROM messages WHERE id = ?1",
        [&id],
        map_msg,
    )
    .map_err(Into::into)
}

const HISTORY_PER_MESSAGE: usize = 4_000;

/// Builds the text handed to a CLI. Each CLI run is a fresh process, so project
/// instructions and the newest earlier messages (up to `history_budget` chars)
/// travel with the request. That also carries a chat across a provider switch.
pub fn compose_prompt(instructions: &str, history: &[ChatMessage], prompt: &str, history_budget: usize) -> String {
    let mut used = 0;
    let mut turns = Vec::new();
    for m in history.iter().rev() {
        let body: String = m.content.trim().chars().take(HISTORY_PER_MESSAGE).collect();
        let who = if m.role == "user" { "User" } else { "Assistant" };
        let turn = format!("{who}: {body}");
        let len = turn.chars().count();
        if used + len > history_budget {
            break;
        }
        used += len;
        turns.push(turn);
    }
    turns.reverse();

    let mut parts = Vec::new();
    if !instructions.trim().is_empty() {
        parts.push(format!("Project instructions:\n{}", instructions.trim()));
    }
    if !turns.is_empty() {
        parts.push(format!("Earlier in this conversation:\n{}", turns.join("\n\n")));
    }
    if parts.is_empty() {
        return prompt.to_string();
    }
    parts.push(format!("User request:\n{prompt}"));
    parts.join("\n\n")
}

pub fn track_file(
    conn: &Connection,
    conversation_id: &str,
    project_id: Option<&str>,
    rel_path: &str,
    action: &str,
    size_bytes: i64,
) -> AppResult<TrackedFile> {
    let norm = rel_path.trim().replace('\\', "/");
    if norm.is_empty() {
        return Err(AppError::Invalid("rel_path cannot be empty".into()));
    }
    let id = uuid::Uuid::new_v4().to_string();
    conn.execute(
        "INSERT INTO conversation_files (id, conversation_id, project_id, rel_path, action, size_bytes)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT(conversation_id, rel_path) DO UPDATE SET action = excluded.action, size_bytes = excluded.size_bytes",
        params![id, conversation_id, project_id, norm, action, size_bytes],
    )?;
    conn.query_row(
        "SELECT id, conversation_id, project_id, rel_path, action, size_bytes, created_at
         FROM conversation_files WHERE conversation_id = ?1 AND rel_path = ?2",
        params![conversation_id, norm],
        map_file,
    )
    .map_err(Into::into)
}

pub fn list_tracked_files(conn: &Connection, project_id: Option<&str>, conversation_id: Option<&str>) -> AppResult<Vec<TrackedFile>> {
    if let Some(cid) = conversation_id {
        let mut s = conn.prepare(
            "SELECT id, conversation_id, project_id, rel_path, action, size_bytes, created_at
             FROM conversation_files WHERE conversation_id = ?1 ORDER BY created_at DESC",
        )?;
        return Ok(s.query_map([cid], map_file)?.collect::<Result<_, _>>()?);
    }
    let mut s = conn.prepare(
        "SELECT id, conversation_id, project_id, rel_path, action, size_bytes, created_at
         FROM conversation_files WHERE project_id IS ?1 ORDER BY created_at DESC LIMIT 100",
    )?;
    Ok(s.query_map([project_id], map_file)?.collect::<Result<_, _>>()?)
}

pub fn workspace_stats(conn: &Connection, project_id: Option<&str>, conversation_id: Option<&str>) -> AppResult<WorkspaceStats> {
    let total_conversations: i64 =
        conn.query_row("SELECT COUNT(*) FROM conversations WHERE project_id IS ?1", [project_id], |r| r.get(0))?;

    let (total_messages, total_input_tokens, total_output_tokens, total_cost_usd): (i64, i64, i64, f64) = conn.query_row(
        "SELECT COUNT(*), COALESCE(SUM(m.input_tokens),0), COALESCE(SUM(m.output_tokens),0), COALESCE(SUM(m.cost_usd),0.0)
         FROM messages m JOIN conversations c ON c.id = m.conversation_id WHERE c.project_id IS ?1",
        [project_id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
    )?;

    let tracked_files_count: i64 = match conversation_id {
        Some(cid) => conn.query_row("SELECT COUNT(*) FROM conversation_files WHERE conversation_id = ?1", [cid], |r| r.get(0))?,
        None => conn.query_row("SELECT COUNT(*) FROM conversation_files WHERE project_id IS ?1", [project_id], |r| r.get(0))?,
    };

    let active_mcp_count: i64 = conn.query_row("SELECT COUNT(*) FROM mcp_servers WHERE enabled = 1", [], |r| r.get(0))?;

    let instructions_chars: i64 = match project_id {
        Some(pid) => conn
            .query_row("SELECT LENGTH(instructions) FROM projects WHERE id = ?1", [pid], |r| r.get(0))
            .optional()?
            .unwrap_or(0),
        None => 0,
    };
    let system_tokens = 1400 + (instructions_chars / 4);
    let mcp_tokens = active_mcp_count * 680;

    let (limit_tokens, history_tokens, files_tokens): (i64, i64, i64) = match conversation_id {
        Some(cid) => {
            let limit: i64 = conn
                .query_row("SELECT context_limit FROM conversations WHERE id = ?1", [cid], |r| r.get(0))
                .optional()?
                .unwrap_or(200_000);
            let hist_chars: i64 = conn.query_row(
                "SELECT COALESCE(SUM(LENGTH(content)), 0) FROM messages WHERE conversation_id = ?1",
                [cid],
                |r| r.get(0),
            )?;
            let f_bytes: i64 = conn.query_row(
                "SELECT COALESCE(SUM(MIN(size_bytes, 16000)), 0) FROM conversation_files WHERE conversation_id = ?1",
                [cid],
                |r| r.get(0),
            )?;
            (limit, (hist_chars / 4).max(0), (f_bytes / 4).max(0))
        }
        None => (200_000, 0, 0),
    };

    let used_tokens = (system_tokens + mcp_tokens + history_tokens + files_tokens).min(limit_tokens);

    Ok(WorkspaceStats {
        total_conversations,
        total_messages,
        total_input_tokens,
        total_output_tokens,
        total_cost_usd,
        tracked_files_count,
        active_mcp_count,
        context: ContextBreakdown {
            used_tokens,
            limit_tokens,
            system_tokens,
            history_tokens,
            mcp_tokens,
            files_tokens,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::open_memory;

    #[test]
    fn conversation_auto_titles_and_tracks_stats() {
        let conn = open_memory();
        let c = create(&conn, None, None, "claude_code", "sonnet", "chat", 200_000).unwrap();
        assert_eq!(c.title, "New chat");

        add_message(&conn, &c.id, "user", "Build liquid glass sidebar UI", "claude_code", "sonnet", 42, 0, 0.0).unwrap();
        add_message(&conn, &c.id, "assistant", "Done!", "claude_code", "sonnet", 42, 180, 0.003).unwrap();
        track_file(&conn, &c.id, None, "src/App.tsx", "modified", 2400).unwrap();

        let detail = get_detail(&conn, &c.id).unwrap();
        assert_eq!(detail.conversation.title, "Build liquid glass sidebar UI");
        assert_eq!(detail.messages.len(), 2);
        assert_eq!(detail.files.len(), 1);

        let stats = workspace_stats(&conn, None, Some(&c.id)).unwrap();
        assert_eq!(stats.total_conversations, 1);
        assert_eq!(stats.total_messages, 2);
        assert_eq!(stats.tracked_files_count, 1);
        assert!(stats.context.used_tokens > 0);
    }

    #[test]
    fn general_chats_are_separate_and_archivable() {
        let conn = open_memory();
        conn.execute("INSERT INTO projects (id, name, root) VALUES ('p', 'P', '/p')", []).unwrap();
        let general = create(&conn, None, None, "agy", "m", "chat", 200_000).unwrap();
        create(&conn, Some("p"), None, "agy", "m", "chat", 200_000).unwrap();

        let listed = list(&conn, None).unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].id, general.id);
        assert_eq!(list(&conn, Some("p")).unwrap().len(), 1);
        assert_eq!(workspace_stats(&conn, None, None).unwrap().total_conversations, 1);

        let patch = ConversationPatch { archived: Some(true), ..Default::default() };
        assert!(update(&conn, &general.id, patch).unwrap().archived);
    }

    #[test]
    fn prompt_carries_newest_history_within_budget() {
        let conn = open_memory();
        let c = create(&conn, None, None, "agy", "m", "chat", 200_000).unwrap();
        for (role, text) in [("user", "oldest question"), ("assistant", "first answer"), ("user", "latest question")] {
            add_message(&conn, &c.id, role, text, "agy", "m", 1, 0, 0.0).unwrap();
        }
        let history = get_detail(&conn, &c.id).unwrap().messages;

        assert_eq!(compose_prompt("", &[], "hi", 1_000), "hi");
        let full = compose_prompt("Use tabs.", &history, "and now?", 1_000);
        assert!(full.starts_with("Project instructions:\nUse tabs."));
        assert!(full.contains("User: oldest question"));
        assert!(full.ends_with("User request:\nand now?"));

        let tight = compose_prompt("", &history, "and now?", 45);
        assert!(tight.contains("latest question"));
        assert!(!tight.contains("oldest question"));
    }
}
