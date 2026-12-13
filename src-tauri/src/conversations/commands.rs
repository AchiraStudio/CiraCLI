use super::service::{
    self, ChatMessage, Conversation, ConversationDetail, ConversationPatch, TrackedFile, WorkspaceStats,
};
use crate::app::errors::AppResult;
use crate::database::Db;
use tauri::State;

#[tauri::command]
pub async fn conversation_list(db: State<'_, Db>, project_id: Option<String>) -> AppResult<Vec<Conversation>> {
    service::list(&db.0.lock().unwrap(), project_id.as_deref())
}

#[tauri::command]
pub async fn conversation_create(
    db: State<'_, Db>,
    project_id: Option<String>,
    title: Option<String>,
    provider: String,
    model: String,
    mode: String,
    context_limit: Option<i64>,
) -> AppResult<Conversation> {
    service::create(
        &db.0.lock().unwrap(),
        project_id.as_deref(),
        title.as_deref(),
        &provider,
        &model,
        &mode,
        context_limit.unwrap_or(200_000),
    )
}

#[tauri::command]
pub async fn conversation_get(db: State<'_, Db>, id: String) -> AppResult<ConversationDetail> {
    service::get_detail(&db.0.lock().unwrap(), &id)
}

#[tauri::command]
pub async fn conversation_update(
    db: State<'_, Db>,
    id: String,
    patch: ConversationPatch,
) -> AppResult<Conversation> {
    service::update(&db.0.lock().unwrap(), &id, patch)
}

#[tauri::command]
pub async fn conversation_delete(db: State<'_, Db>, id: String) -> AppResult<()> {
    service::delete(&db.0.lock().unwrap(), &id)
}

#[tauri::command]
pub async fn conversation_add_message(
    db: State<'_, Db>,
    conversation_id: String,
    role: String,
    content: String,
    provider: String,
    model: String,
    input_tokens: Option<i64>,
    output_tokens: Option<i64>,
    cost_usd: Option<f64>,
) -> AppResult<ChatMessage> {
    service::add_message(
        &db.0.lock().unwrap(),
        &conversation_id,
        &role,
        &content,
        &provider,
        &model,
        input_tokens.unwrap_or_else(|| service::estimate_tokens(&content)),
        output_tokens.unwrap_or(0),
        cost_usd.unwrap_or(0.0),
    )
}

#[tauri::command]
pub async fn conversation_track_file(
    db: State<'_, Db>,
    conversation_id: String,
    project_id: Option<String>,
    rel_path: String,
    action: String,
    size_bytes: Option<i64>,
) -> AppResult<TrackedFile> {
    service::track_file(
        &db.0.lock().unwrap(),
        &conversation_id,
        project_id.as_deref(),
        &rel_path,
        &action,
        size_bytes.unwrap_or(0),
    )
}

#[tauri::command]
pub async fn conversation_list_files(
    db: State<'_, Db>,
    project_id: Option<String>,
    conversation_id: Option<String>,
) -> AppResult<Vec<TrackedFile>> {
    service::list_tracked_files(&db.0.lock().unwrap(), project_id.as_deref(), conversation_id.as_deref())
}

#[tauri::command]
pub async fn workspace_stats(
    db: State<'_, Db>,
    project_id: Option<String>,
    conversation_id: Option<String>,
) -> AppResult<WorkspaceStats> {
    service::workspace_stats(&db.0.lock().unwrap(), project_id.as_deref(), conversation_id.as_deref())
}
