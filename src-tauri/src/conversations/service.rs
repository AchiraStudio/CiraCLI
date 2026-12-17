use crate::app::errors::{AppError, AppResult};
use crate::providers::timeline::Part;
use crate::attachments::service::Attachment;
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
    /// Running summary of compacted turns, and the last message it covers.
    pub summary: String,
    pub summary_upto: String,
    /// Task role (`research`, `implement`, `review`), empty for ordinary chats.
    pub role: String,
    /// The task's git worktree, empty when it works in the project folder.
    pub workdir: String,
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
    /// The part of the input the provider read from its cache.
    pub cached_tokens: i64,
    /// The counts were worked out here because the provider did not report them.
    pub usage_estimated: bool,
    pub cost_usd: f64,
    pub created_at: String,
    pub attachments: Vec<Attachment>,
    /// Text and tool steps of a reply, in order. Empty for plain messages.
    pub parts: Vec<Part>,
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
pub struct ContextSourceItem {
    pub label: String,
    pub kind: String,
    pub tokens: i64,
    pub detail: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextBreakdown {
    pub used_tokens: i64,
    pub limit_tokens: i64,
    pub system_tokens: i64,
    pub knowledge_tokens: i64,
    pub skills_tokens: i64,
    pub history_tokens: i64,
    pub mcp_tokens: i64,
    pub files_tokens: i64,
    pub reported_input_tokens: i64,
    pub is_estimated: bool,
    pub sources: Vec<ContextSourceItem>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderUsageStat {
    pub provider: String,
    pub messages: i64,
    pub input_tokens: i64,
    pub output_tokens: i64,
    pub cost_usd: f64,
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
    pub by_provider: Vec<ProviderUsageStat>,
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
        summary: r.get(12)?,
        summary_upto: r.get(13)?,
        role: r.get(14)?,
        workdir: r.get(15)?,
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
        attachments: serde_json::from_str(&r.get::<_, String>(10)?).unwrap_or_default(),
        parts: serde_json::from_str(&r.get::<_, String>(11)?).unwrap_or_default(),
        cached_tokens: r.get(12)?,
        usage_estimated: r.get(13)?,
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
       c.archived, c.summary, c.summary_upto, c.role, c.workdir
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
        "SELECT id, conversation_id, role, content, provider, model, input_tokens, output_tokens, cost_usd, created_at, attachments, parts, cached_tokens, usage_estimated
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
    let before = get(conn, id)?;
    // Another agent or model cannot continue the session, nor has its window.
    if patch.provider.as_ref().is_some_and(|p| *p != before.provider) {
        clear_session(conn, id)?;
    } else if patch.model.as_ref().is_some_and(|m| *m != before.model) {
        conn.execute("UPDATE conversations SET context_window = 0 WHERE id = ?1", [id])?;
    }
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

pub fn set_summary(conn: &Connection, id: &str, summary: &str, upto: &str) -> AppResult<()> {
    conn.execute(
        "UPDATE conversations SET summary = ?2, summary_upto = ?3 WHERE id = ?1",
        params![id, summary, upto],
    )?;
    clear_session(conn, id)
}

#[derive(Debug, Default)]
pub struct Session {
    pub id: String,
    pub provider: String,
    pub upto: String,
    pub sig: String,
    pub context_tokens: i64,
}

pub fn session(conn: &Connection, id: &str) -> Session {
    conn.query_row(
        "SELECT session_id, session_provider, session_upto, session_sig, context_tokens FROM conversations WHERE id = ?1",
        [id],
        |r| Ok(Session { id: r.get(0)?, provider: r.get(1)?, upto: r.get(2)?, sig: r.get(3)?, context_tokens: r.get(4)? }),
    )
    .unwrap_or_default()
}

pub fn set_session(conn: &Connection, id: &str, s: &Session, context_window: i64) -> AppResult<()> {
    conn.execute(
        "UPDATE conversations SET session_id = ?2, session_provider = ?3, session_upto = ?4, session_sig = ?5,
         context_tokens = ?6, context_window = ?7 WHERE id = ?1",
        params![id, s.id, s.provider, s.upto, s.sig, s.context_tokens, context_window],
    )?;
    Ok(())
}

/// Saves the session after a run. A run stopped before the CLI reported any
/// usage says nothing about the size, so the last measurement stands.
pub fn save_run_session(conn: &Connection, id: &str, mut s: Session, context_window: i64) -> AppResult<()> {
    if s.context_tokens == 0 {
        s.context_tokens = session(conn, id).context_tokens;
    }
    set_session(conn, id, &s, context_window)
}

/// Forgets the CLI session once it no longer matches the chat, so the next
/// message starts fresh and the measured size is dropped with it.
pub fn clear_session(conn: &Connection, id: &str) -> AppResult<()> {
    set_session(conn, id, &Session::default(), 0)
}

/// A summary that covers a message being removed would keep what the user deleted.
fn drop_summary_covering(conn: &Connection, message_id: &str) -> AppResult<()> {
    conn.execute(
        "UPDATE conversations SET summary = '', summary_upto = ''
         WHERE id = (SELECT conversation_id FROM messages WHERE id = ?1)
           AND (SELECT rowid FROM messages WHERE id = ?1)
               <= (SELECT rowid FROM messages WHERE id = conversations.summary_upto)",
        [message_id],
    )?;
    Ok(())
}

pub fn delete(conn: &Connection, id: &str) -> AppResult<()> {
    conn.execute("DELETE FROM conversations WHERE id = ?1", [id])?;
    Ok(())
}

/// The files no remaining message points at, so deleting them loses nothing.
pub fn unreferenced(conn: &Connection, files: Vec<Attachment>) -> AppResult<Vec<Attachment>> {
    let mut used = conn.prepare("SELECT 1 FROM messages WHERE instr(attachments, ?1) > 0 LIMIT 1")?;
    let mut free = Vec::new();
    for file in files {
        // Match the path as it is written in the stored JSON.
        let quoted = serde_json::to_string(&file.path).map_err(|e| AppError::Internal(e.to_string()))?;
        if !used.exists([quoted])? {
            free.push(file);
        }
    }
    Ok(free)
}

/// A new chat holding this one's messages, up to and including `message_id`
/// (all of them when there is none). The original is left as it was.
pub fn fork(conn: &Connection, conversation_id: &str, message_id: Option<&str>) -> AppResult<Conversation> {
    let source = get(conn, conversation_id)?;
    let last: i64 = match message_id {
        Some(id) => conn.query_row(
            "SELECT rowid FROM messages WHERE id = ?1 AND conversation_id = ?2",
            params![id, conversation_id],
            |r| r.get(0),
        )?,
        None => i64::MAX,
    };
    let copy = create(
        conn,
        source.project_id.as_deref(),
        Some(&format!("{} (copy)", source.title)),
        &source.provider,
        &source.model,
        &source.mode,
        source.context_limit,
    )?;
    conn.execute(
        "INSERT INTO messages (id, conversation_id, role, content, provider, model, input_tokens, output_tokens,
                               cost_usd, created_at, attachments, parts, cached_tokens, usage_estimated)
         SELECT lower(hex(randomblob(16))), ?1, role, content, provider, model, input_tokens, output_tokens,
                cost_usd, created_at, attachments, parts, cached_tokens, usage_estimated
         FROM messages WHERE conversation_id = ?2 AND rowid <= ?3 ORDER BY rowid",
        params![copy.id, conversation_id, last],
    )?;
    get(conn, &copy.id)
}

pub fn estimate_tokens(text: &str) -> i64 {
    ((text.chars().count() as f64) / 3.8).ceil() as i64
}

pub fn set_usage(conn: &Connection, message_id: &str, cached: i64, estimated: bool) -> AppResult<()> {
    conn.execute(
        "UPDATE messages SET cached_tokens = ?2, usage_estimated = ?3 WHERE id = ?1",
        params![message_id, cached, estimated],
    )?;
    Ok(())
}

pub fn set_parts(conn: &Connection, message_id: &str, parts: &[Part]) -> AppResult<()> {
    conn.execute(
        "UPDATE messages SET parts = ?2 WHERE id = ?1",
        params![message_id, serde_json::to_string(parts).unwrap_or_default()],
    )?;
    Ok(())
}

/// A short name from the first message. Made here, so naming costs no tokens.
pub fn title_from(message: &str) -> String {
    const OPENERS: &[&str] = &[
        "hey", "hi", "hello", "alright", "okay", "ok", "so", "and", "also", "now", "well", "please", "pls",
        "can you", "could you", "would you", "i want you to", "i need you to", "i want to", "i need to",
        "help me", "let's", "lets",
    ];
    let line = message.lines().map(str::trim).find(|l| !l.is_empty() && !l.starts_with("```")).unwrap_or_default();
    let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut text = line.trim_start_matches(['#', '>', '-', '*', ' ']);
    while let Some(rest) = OPENERS.iter().find_map(|opener| {
        let head = text.get(..opener.len())?;
        let rest = &text[opener.len()..];
        (head.eq_ignore_ascii_case(opener) && rest.starts_with([' ', ',', '!', '.', ':']))
            .then(|| rest.trim_start_matches([' ', ',', '!', '.', ':']))
    }) {
        text = rest;
    }
    // Only a greeting: better that than nothing.
    if text.chars().count() < 3 {
        text = &line;
    }
    let sentence = [". ", "? ", "! "].iter().filter_map(|end| text.find(end)).filter(|at| *at >= 8).min();
    let text = text[..sentence.unwrap_or(text.len())].trim_end_matches(['.', '?', '!', ',', ':', ';']);
    let mut title: String = text.chars().take(48).collect();
    if title.len() < text.len() {
        if let Some(space) = title.rfind(' ').filter(|at| *at > 20) {
            title.truncate(space);
        }
        title.push('…');
    }
    let mut chars = title.chars();
    chars.next().map(|first| first.to_uppercase().chain(chars).collect()).unwrap_or_default()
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
        let auto_title = title_from(content);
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
        "SELECT id, conversation_id, role, content, provider, model, input_tokens, output_tokens, cost_usd, created_at, attachments, parts, cached_tokens, usage_estimated
         FROM messages WHERE id = ?1",
        [&id],
        map_msg,
    )
    .map_err(Into::into)
}

/// Only a runaway single message is clipped; long chats are handled by compaction.
const HISTORY_PER_MESSAGE: usize = 60_000;

/// Builds the text handed to a CLI. Each CLI run is a fresh process, so project
/// instructions and the newest earlier messages (up to `history_budget` chars)
/// travel with the request. That also carries a chat across a provider switch.
pub fn compose_prompt(
    instructions: &str,
    summary: &str,
    history: &[ChatMessage],
    prompt: &str,
    history_budget: usize,
) -> String {
    let mut used = 0;
    let mut turns = Vec::new();
    for m in history.iter().rev() {
        let mut body: String = m.content.trim().chars().take(HISTORY_PER_MESSAGE).collect();
        if !m.attachments.is_empty() {
            let paths: Vec<&str> = m.attachments.iter().map(|a| a.path.as_str()).collect();
            body.push_str(&format!("\n[Files: {}]", paths.join(", ")));
        }
        body.push_str(&super::compact::actions(m));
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
    if !summary.trim().is_empty() {
        let clipped: String = summary.trim().chars().take(history_budget.max(1_000)).collect();
        parts.push(format!("Summary of the earlier conversation:\n{clipped}"));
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

pub fn set_attachments(conn: &Connection, message_id: &str, attachments: &[Attachment]) -> AppResult<()> {
    let json = serde_json::to_string(attachments).map_err(|e| AppError::Internal(e.to_string()))?;
    conn.execute("UPDATE messages SET attachments = ?2 WHERE id = ?1", params![message_id, json])?;
    Ok(())
}

/// Every file attached to any message of a conversation.
pub fn attachments_of(conn: &Connection, conversation_id: &str) -> AppResult<Vec<Attachment>> {
    let mut s = conn.prepare("SELECT attachments FROM messages WHERE conversation_id = ?1")?;
    let rows = s.query_map([conversation_id], |r| r.get::<_, String>(0))?;
    let mut all = Vec::new();
    for json in rows {
        all.extend(serde_json::from_str::<Vec<Attachment>>(&json?).unwrap_or_default());
    }
    Ok(all)
}

pub fn delete_message(conn: &Connection, message_id: &str) -> AppResult<Vec<Attachment>> {
    let json: Option<String> = conn
        .query_row("SELECT attachments FROM messages WHERE id = ?1", [message_id], |r| r.get(0))
        .optional()?;
    let atts = json
        .and_then(|j| serde_json::from_str::<Vec<Attachment>>(&j).ok())
        .unwrap_or_default();
    drop_summary_covering(conn, message_id)?;
    let chat: Option<String> = conn
        .query_row("SELECT conversation_id FROM messages WHERE id = ?1", [message_id], |r| r.get(0))
        .optional()?;
    if let Some(chat) = chat {
        clear_session(conn, &chat)?;
    }
    conn.execute("DELETE FROM messages WHERE id = ?1", [message_id])?;
    Ok(atts)
}

/// Deletes `message_id` and every subsequent message in the same conversation.
pub fn truncate_from(conn: &Connection, conversation_id: &str, message_id: &str) -> AppResult<Vec<Attachment>> {
    let target_rowid: Option<i64> = conn
        .query_row(
            "SELECT rowid FROM messages WHERE id = ?1 AND conversation_id = ?2",
            params![message_id, conversation_id],
            |r| r.get(0),
        )
        .optional()?;
    let Some(rid) = target_rowid else {
        return Ok(Vec::new());
    };
    clear_session(conn, conversation_id)?;
    let mut s = conn.prepare(
        "SELECT attachments FROM messages WHERE conversation_id = ?1 AND rowid >= ?2",
    )?;
    let rows = s.query_map(params![conversation_id, rid], |r| r.get::<_, String>(0))?;
    let mut all = Vec::new();
    for json in rows {
        all.extend(serde_json::from_str::<Vec<Attachment>>(&json?).unwrap_or_default());
    }
    drop_summary_covering(conn, message_id)?;
    conn.execute(
        "DELETE FROM messages WHERE conversation_id = ?1 AND rowid >= ?2",
        params![conversation_id, rid],
    )?;
    Ok(all)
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
    let (knowledge_count, knowledge_chars): (i64, i64) = match project_id {
        Some(pid) => conn.query_row(
            "SELECT COUNT(*), COALESCE(SUM(LENGTH(title) + LENGTH(content)), 0)
             FROM project_knowledge WHERE project_id = ?1 AND pinned = 1",
            [pid],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?,
        None => (0, 0),
    };
    let active_skills_count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM skills WHERE enabled = 1 AND (scope = 'global' OR (?1 IS NOT NULL AND project_id = ?1))",
        [project_id],
        |r| r.get(0),
    )?;

    let system_tokens = 1400 + (instructions_chars / 4);
    let knowledge_tokens = knowledge_chars / 4;
    // Only names and descriptions are loaded up front; bodies and MCP tool
    // schemas are read when an agent uses them.
    let skills_tokens = (active_skills_count * 30).min(3_000);
    let mcp_tokens = active_mcp_count * 80;

    let measured = conversation_id.map(|cid| session(conn, cid).context_tokens).unwrap_or(0);

    let (limit_tokens, history_tokens, files_tokens, conv_msg_count, reported_input_tokens): (i64, i64, i64, i64, i64) =
        match conversation_id {
            Some(cid) => {
                // The window the CLI reported, else the model's listed one.
                let limit: i64 = conn
                    .query_row(
                        "SELECT CASE WHEN context_window > 0 THEN context_window ELSE context_limit END
                         FROM conversations WHERE id = ?1",
                        [cid],
                        |r| r.get(0),
                    )
                    .optional()?
                    .unwrap_or(1_000_000);
                let (m_count, hist_chars): (i64, i64) = conn.query_row(
                    "SELECT COUNT(*), COALESCE(SUM(LENGTH(m.content)), 0) + LENGTH(c.summary)
                     FROM conversations c
                     LEFT JOIN messages m ON m.conversation_id = c.id AND m.rowid >
                          COALESCE((SELECT rowid FROM messages WHERE id = c.summary_upto), 0)
                     WHERE c.id = ?1",
                    [cid],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )?;
                let f_bytes: i64 = conn.query_row(
                    "SELECT COALESCE(SUM(MIN(size_bytes, 16000)), 0) FROM conversation_files WHERE conversation_id = ?1",
                    [cid],
                    |r| r.get(0),
                )?;
                let last_reported: i64 = conn
                    .query_row(
                        "SELECT input_tokens FROM messages
                         WHERE conversation_id = ?1 AND role = 'assistant' AND input_tokens > 0
                         ORDER BY created_at DESC, rowid DESC LIMIT 1",
                        [cid],
                        |r| r.get(0),
                    )
                    .optional()?
                    .unwrap_or(0);
                (limit, (hist_chars / 4).max(0), (f_bytes / 4).max(0), m_count, last_reported)
            }
            None => (1_000_000, 0, 0, 0, 0),
        };

    let is_estimated = measured == 0;
    let mut sources = Vec::new();
    // Measured: the CLI's own count of what its last request held.
    let (used_tokens, system_tokens, knowledge_tokens, skills_tokens, history_tokens, mcp_tokens, files_tokens) =
        if is_estimated {
            let total = system_tokens + knowledge_tokens + skills_tokens + mcp_tokens + history_tokens + files_tokens;
            (total.min(limit_tokens), system_tokens, knowledge_tokens, skills_tokens, history_tokens, mcp_tokens, files_tokens)
        } else {
            let history = history_tokens.min(measured);
            (measured, measured - history, 0, 0, history, 0, 0)
        };
    if !is_estimated {
        sources.push(ContextSourceItem {
            label: "System, tools & tool results".into(),
            kind: "sys".into(),
            tokens: system_tokens,
            detail: "System prompt, tool and skill definitions, files read and command output".into(),
        });
        if history_tokens > 0 {
            sources.push(ContextSourceItem {
                label: "Conversation".into(),
                kind: "hist".into(),
                tokens: history_tokens,
                detail: format!("{conv_msg_count} message{}", if conv_msg_count == 1 { "" } else { "s" }),
            });
        }
    } else {
        sources.push(ContextSourceItem {
            label: "System & instructions".into(),
            kind: "sys".into(),
            tokens: system_tokens,
            detail: if instructions_chars > 0 {
                format!("Base prompt + {} chars project instructions", instructions_chars)
            } else {
                "Base CLI system prompt (est.)".into()
            },
        });
        if knowledge_tokens > 0 {
            sources.push(ContextSourceItem {
                label: "Project intelligence".into(),
                kind: "sys".into(),
                tokens: knowledge_tokens,
                detail: format!("{knowledge_count} pinned note{}", if knowledge_count == 1 { "" } else { "s" }),
            });
    }
        if skills_tokens > 0 {
            sources.push(ContextSourceItem {
                label: "Active skills".into(),
                kind: "mcp".into(),
                tokens: skills_tokens,
                detail: format!("{active_skills_count} enabled, listed by name; read when used"),
            });
    }
        if mcp_tokens > 0 {
            sources.push(ContextSourceItem {
                label: "MCP schemas".into(),
                kind: "mcp".into(),
                tokens: mcp_tokens,
                detail: format!("{active_mcp_count} active server{}, tools loaded when used", if active_mcp_count == 1 { "" } else { "s" }),
            });
    }
        if history_tokens > 0 {
            sources.push(ContextSourceItem {
                label: "Conversation".into(),
                kind: "hist".into(),
                tokens: history_tokens,
                detail: format!("{conv_msg_count} message{}", if conv_msg_count == 1 { "" } else { "s" }),
            });
    }
        if files_tokens > 0 {
            sources.push(ContextSourceItem {
                label: "Tracked files".into(),
                kind: "files".into(),
                tokens: files_tokens,
                detail: format!("{tracked_files_count} file{}", if tracked_files_count == 1 { "" } else { "s" }),
            });
    }
    }

    let mut prov_stmt = conn.prepare(
        "SELECT m.provider, COUNT(*), COALESCE(SUM(m.input_tokens),0), COALESCE(SUM(m.output_tokens),0), COALESCE(SUM(m.cost_usd),0.0)
         FROM messages m JOIN conversations c ON c.id = m.conversation_id
         WHERE c.project_id IS ?1 AND m.provider != ''
         GROUP BY m.provider
         ORDER BY SUM(m.input_tokens + m.output_tokens) DESC",
    )?;
    let by_provider = prov_stmt
        .query_map([project_id], |r| {
            Ok(ProviderUsageStat {
                provider: r.get(0)?,
                messages: r.get(1)?,
                input_tokens: r.get(2)?,
                output_tokens: r.get(3)?,
                cost_usd: r.get(4)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;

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
            knowledge_tokens,
            skills_tokens,
            history_tokens,
            mcp_tokens,
            files_tokens,
            reported_input_tokens,
            is_estimated,
            sources,
        },
        by_provider,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::open_memory;

    #[test]
    fn conversation_auto_titles_and_tracks_stats() {
        let conn = open_memory();
        let c = create(&conn, None, None, "claude_code", "sonnet", "chat", 1_000_000).unwrap();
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
    fn a_run_stopped_early_keeps_the_measured_context() {
        let conn = open_memory();
        let c = create(&conn, None, None, "claude_code", "sonnet", "chat", 1_000_000).unwrap();
        let run = |tokens| Session { id: "s".into(), context_tokens: tokens, ..Default::default() };
        save_run_session(&conn, &c.id, run(62_000), 1_000_000).unwrap();
        save_run_session(&conn, &c.id, run(0), 0).unwrap();
        assert_eq!(session(&conn, &c.id).context_tokens, 62_000);
        clear_session(&conn, &c.id).unwrap();
        assert_eq!(session(&conn, &c.id).context_tokens, 0);
    }

    #[test]
    fn names_a_chat_from_its_first_message() {
        assert_eq!(title_from("Alright, can you fix the login page? It breaks on submit."), "Fix the login page");
        assert_eq!(title_from("hi"), "Hi");
        assert_eq!(title_from("Highlight main.rs errors"), "Highlight main.rs errors");
        let long = title_from("refactor the whole settings screen so that every option is grouped by topic");
        assert_eq!(long, "Refactor the whole settings screen so that…");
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

        assert_eq!(compose_prompt("", "", &[], "hi", 1_000), "hi");
        let full = compose_prompt("Use tabs.", "Chose SQLite.", &history, "and now?", 1_000);
        assert!(full.contains("Summary of the earlier conversation:\nChose SQLite."));
        assert!(full.starts_with("Project instructions:\nUse tabs."));
        assert!(full.contains("User: oldest question"));
        assert!(full.ends_with("User request:\nand now?"));

        let tight = compose_prompt("", "", &history, "and now?", 45);
        assert!(tight.contains("latest question"));
        assert!(!tight.contains("oldest question"));
    }
}
