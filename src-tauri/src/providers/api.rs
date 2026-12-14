//! Direct API endpoints (bring your own key). Chat only: no tools, no file edits.
//! Keys live in the OS credential store, never in the database or the frontend.
use super::discovery::{ModelOption, ProviderStatus};
use crate::app::errors::{AppError, AppResult};
use crate::app::redact::redact;
use crate::attachments::service::Attachment;
use crate::database::Db;
use base64::Engine;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tauri::State;

const SERVICE: &str = "CiraCLI";
pub const PREFIX: &str = "api:";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Endpoint {
    pub id: String,
    pub name: String,
    /// `openai` (any compatible server) or `anthropic`.
    pub kind: String,
    pub base_url: String,
    pub models: Vec<String>,
    pub has_key: bool,
    pub options: Options,
    /// Names of the extra headers; their values stay in the credential store.
    pub header_names: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Options {
    pub max_tokens: Option<u32>,
    pub temperature: Option<f32>,
    /// `low`, `medium` or `high`, for servers that take it.
    pub effort: Option<String>,
    pub timeout_secs: Option<u32>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EndpointInput {
    pub id: Option<String>,
    pub name: String,
    pub kind: String,
    pub base_url: String,
    pub models: Vec<String>,
    /// Blank keeps the stored key.
    pub api_key: Option<String>,
    #[serde(default)]
    pub options: Options,
    /// `None` keeps the stored headers; an empty map removes them.
    pub headers: Option<BTreeMap<String, String>>,
}

fn entry(id: &str) -> AppResult<keyring::Entry> {
    keyring::Entry::new(SERVICE, id).map_err(|e| AppError::Internal(format!("credential store: {e}")))
}

fn key_of(id: &str) -> Option<String> {
    entry(id).ok()?.get_password().ok()
}

fn headers_of(id: &str) -> BTreeMap<String, String> {
    key_of(&format!("headers:{id}"))
        .and_then(|json| serde_json::from_str(&json).ok())
        .unwrap_or_default()
}

fn forget_headers(id: &str) {
    if let Ok(e) = entry(&format!("headers:{id}")) {
        let _ = e.delete_credential();
    }
}

pub fn list(conn: &Connection) -> AppResult<Vec<Endpoint>> {
    let mut stmt =
        conn.prepare("SELECT id, name, kind, base_url, models_json, options_json FROM api_endpoints ORDER BY name")?;
    let rows = stmt
        .query_map([], |r| {
            let id: String = r.get(0)?;
            Ok(Endpoint {
                has_key: key_of(&id).is_some(),
                header_names: headers_of(&id).into_keys().collect(),
                options: serde_json::from_str(&r.get::<_, String>(5)?).unwrap_or_default(),
                id,
                name: r.get(1)?,
                kind: r.get(2)?,
                base_url: r.get(3)?,
                models: serde_json::from_str(&r.get::<_, String>(4)?).unwrap_or_default(),
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(rows)
}

fn find(conn: &Connection, id: &str) -> AppResult<Endpoint> {
    list(conn)?
        .into_iter()
        .find(|e| e.id == id)
        .ok_or_else(|| AppError::NotFound("that API endpoint no longer exists".into()))
}

/// A key must not travel unencrypted, except to this machine.
fn check_url(url: &str) -> AppResult<String> {
    let url = url.trim().trim_end_matches('/');
    let local = ["http://localhost", "http://127.0.0.1", "http://[::1]"]
        .iter()
        .any(|p| url.strip_prefix(p).is_some_and(|rest| rest.is_empty() || rest.starts_with([':', '/'])));
    if url.starts_with("https://") || local {
        Ok(url.to_string())
    } else {
        Err(AppError::Invalid("use an https:// address (http:// is allowed for localhost only)".into()))
    }
}

/// Endpoints shown next to the CLIs in the model picker.
pub fn statuses(conn: &Connection) -> Vec<ProviderStatus> {
    list(conn)
        .unwrap_or_default()
        .into_iter()
        .filter(|e| !e.models.is_empty())
        .map(|e| {
            let models: Vec<ModelOption> = e
                .models
                .iter()
                .map(|m| ModelOption {
                    id: m.clone(),
                    label: m.clone(),
                    family: "API".into(),
                    effort: None,
                    context_limit: 1_000_000,
                })
                .collect();
            ProviderStatus {
                id: format!("{PREFIX}{}", e.id),
                name: e.name,
                binary: String::new(),
                installed: true,
                path: None,
                default_model: e.models[0].clone(),
                models,
                context_limit: 1_000_000,
                mcp_format: "none (chat only)".into(),
                supports_effort: false,
            }
        })
        .collect()
}

fn agent(timeout: Option<u32>) -> ureq::Agent {
    let body = Duration::from_secs(timeout.map_or(1_800, u64::from).max(10));
    ureq::Agent::config_builder()
        // A redirect could carry the key to another host.
        .max_redirects(0)
        .http_status_as_error(false)
        .timeout_connect(Some(Duration::from_secs(20)))
        .timeout_recv_response(Some(Duration::from_secs(120).min(body)))
        .timeout_recv_body(Some(body))
        .build()
        .into()
}

fn authorized<B>(req: ureq::RequestBuilder<B>, endpoint: &Endpoint, key: &str) -> ureq::RequestBuilder<B> {
    let mut req = req;
    for (name, value) in headers_of(&endpoint.id) {
        req = req.header(name.as_str(), value.as_str());
    }
    if endpoint.kind == "anthropic" {
        req.header("x-api-key", key).header("anthropic-version", "2023-06-01")
    } else if key.is_empty() {
        req
    } else {
        req.header("authorization", &format!("Bearer {key}"))
    }
}

fn http_failure(status: u16, body: &str) -> String {
    let message = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| v["error"]["message"].as_str().map(String::from))
        .unwrap_or_else(|| body.chars().take(300).collect());
    format!("HTTP {status}: {message}")
}

fn api_url(endpoint: &Endpoint, path: &str) -> String {
    if endpoint.kind == "anthropic" && !endpoint.base_url.ends_with("/v1") {
        format!("{}/v1/{path}", endpoint.base_url)
    } else {
        format!("{}/{path}", endpoint.base_url)
    }
}

fn user_content(endpoint: &Endpoint, prompt: &str, attachments: &[Attachment]) -> Value {
    let mut text = prompt.to_string();
    let mut images = Vec::new();
    for a in attachments {
        let Ok(bytes) = std::fs::read(&a.path) else { continue };
        if a.kind == "image" {
            let mime = crate::attachments::service::mime_of(&a.path);
            let data = base64::engine::general_purpose::STANDARD.encode(&bytes);
            images.push(if endpoint.kind == "anthropic" {
                json!({ "type": "image", "source": { "type": "base64", "media_type": mime, "data": data } })
            } else {
                json!({ "type": "image_url", "image_url": { "url": format!("data:{mime};base64,{data}") } })
            });
        } else if bytes.len() <= 200_000
            && let Ok(content) = String::from_utf8(bytes)
        {
            text.push_str(&format!("\n\nContents of {}:\n{content}", a.name));
        }
    }
    if images.is_empty() {
        return Value::String(text);
    }
    images.insert(0, json!({ "type": "text", "text": text }));
    Value::Array(images)
}

#[derive(Debug, Default)]
pub struct Reply {
    pub text: String,
    pub input_tokens: i64,
    pub output_tokens: i64,
    pub error: Option<String>,
}

/// Applies one server-sent event to the reply, returning any new text.
fn feed(reply: &mut Reply, data: &Value) -> Option<String> {
    if let Some(message) = data["error"]["message"].as_str() {
        reply.error = Some(message.to_string());
        return None;
    }
    let usage = if data["usage"].is_object() { &data["usage"] } else { &data["message"]["usage"] };
    if let Some(n) = usage["input_tokens"].as_i64().or_else(|| usage["prompt_tokens"].as_i64()) {
        reply.input_tokens = n;
    }
    if let Some(n) = usage["output_tokens"].as_i64().or_else(|| usage["completion_tokens"].as_i64()) {
        reply.output_tokens = n;
    }
    let chunk = data["delta"]["text"].as_str().or_else(|| data["choices"][0]["delta"]["content"].as_str())?;
    reply.text.push_str(chunk);
    Some(chunk.to_string())
}

/// Sends one turn and streams the answer through `on_chunk`.
pub fn send(
    conn_endpoint: &Endpoint,
    model: &str,
    prompt: &str,
    attachments: &[Attachment],
    cancelled: &AtomicBool,
    mut on_chunk: impl FnMut(&str),
) -> Reply {
    let mut reply = Reply::default();
    let key = key_of(&conn_endpoint.id).unwrap_or_default();
    let anthropic = conn_endpoint.kind == "anthropic";
    let mut body = json!({
        "model": model,
        "stream": true,
        "messages": [{ "role": "user", "content": user_content(conn_endpoint, prompt, attachments) }],
    });
    let options = &conn_endpoint.options;
    if anthropic {
        body["max_tokens"] = json!(options.max_tokens.unwrap_or(16_000));
    } else if let Some(max) = options.max_tokens {
        body["max_tokens"] = json!(max);
    }
    if let Some(temperature) = options.temperature {
        body["temperature"] = json!(temperature);
    }
    if !anthropic && let Some(effort) = &options.effort {
        body["reasoning_effort"] = json!(effort);
    }
    let url = api_url(conn_endpoint, if anthropic { "messages" } else { "chat/completions" });
    let request = authorized(agent(options.timeout_secs).post(&url).header("content-type", "application/json"), conn_endpoint, &key);
    let response = match request.send(body.to_string()) {
        Ok(r) => r,
        Err(e) => {
            reply.error = Some(format!("Could not reach {}: {e}", conn_endpoint.base_url));
            return reply;
        }
    };
    let status = response.status().as_u16();
    let mut response = response;
    if status >= 300 {
        let text = response.body_mut().read_to_string().unwrap_or_default();
        reply.error = Some(redact(&http_failure(status, &text)));
        return reply;
    }
    let reader = BufReader::new(response.body_mut().as_reader());
    for line in reader.lines() {
        if cancelled.load(Ordering::SeqCst) {
            break;
        }
        let Ok(line) = line else {
            reply.error = Some("The connection dropped before the reply finished.".into());
            break;
        };
        let Some(data) = line.strip_prefix("data:").map(str::trim) else { continue };
        if data == "[DONE]" {
            break;
        }
        if let Ok(value) = serde_json::from_str::<Value>(data)
            && let Some(chunk) = feed(&mut reply, &value)
        {
            on_chunk(&chunk);
        }
    }
    reply
}

pub fn endpoint_for(conn: &Connection, provider: &str) -> AppResult<Endpoint> {
    find(conn, provider.strip_prefix(PREFIX).unwrap_or(provider))
}

#[tauri::command]
pub async fn api_endpoint_list(db: State<'_, Db>) -> AppResult<Vec<Endpoint>> {
    list(&db.0.lock().unwrap())
}

#[tauri::command]
pub async fn api_endpoint_save(db: State<'_, Db>, input: EndpointInput) -> AppResult<Vec<Endpoint>> {
    let name = input.name.trim().to_string();
    if name.is_empty() {
        return Err(AppError::Invalid("give the endpoint a name".into()));
    }
    if !matches!(input.kind.as_str(), "openai" | "anthropic") {
        return Err(AppError::Invalid("type must be openai or anthropic".into()));
    }
    let base_url = check_url(&input.base_url)?;
    let models: Vec<String> = input.models.iter().map(|m| m.trim().to_string()).filter(|m| !m.is_empty()).collect();
    let id = input.id.clone().unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let conn = db.0.lock().unwrap();
    // A stored key belongs to the address it was entered for.
    let moved: Option<String> = conn
        .query_row("SELECT base_url FROM api_endpoints WHERE id = ?1", [&id], |r| r.get(0))
        .optional()?;
    let new_key = input.api_key.as_deref().map(str::trim).filter(|k| !k.is_empty());
    let changed_address = moved.is_some_and(|old| old != base_url);
    if changed_address && new_key.is_none() {
        let _ = entry(&id)?.delete_credential();
    }
    if changed_address {
        forget_headers(&id);
    }
    match &input.headers {
        Some(headers) if headers.is_empty() => forget_headers(&id),
        Some(headers) => {
            let json = serde_json::to_string(headers).map_err(|e| AppError::Internal(e.to_string()))?;
            entry(&format!("headers:{id}"))?
                .set_password(&json)
                .map_err(|e| AppError::Internal(format!("could not store the headers: {e}")))?;
        }
        None => {}
    }
    if let Some(key) = new_key {
        entry(&id)?.set_password(key).map_err(|e| AppError::Internal(format!("could not store the key: {e}")))?;
    }
    conn.execute(
        "INSERT INTO api_endpoints (id, name, kind, base_url, models_json, options_json) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT(id) DO UPDATE SET name = ?2, kind = ?3, base_url = ?4, models_json = ?5, options_json = ?6",
        params![
            id,
            name,
            input.kind,
            base_url,
            serde_json::to_string(&models).unwrap_or_default(),
            serde_json::to_string(&input.options).unwrap_or_default(),
        ],
    )?;
    list(&conn)
}

#[tauri::command]
pub async fn api_endpoint_remove(db: State<'_, Db>, id: String) -> AppResult<Vec<Endpoint>> {
    let conn = db.0.lock().unwrap();
    conn.execute("DELETE FROM api_endpoints WHERE id = ?1", [&id])?;
    if let Ok(e) = entry(&id) {
        let _ = e.delete_credential();
    }
    forget_headers(&id);
    list(&conn)
}

/// Asks the endpoint which models it serves.
#[tauri::command]
pub async fn api_endpoint_models(db: State<'_, Db>, id: String) -> AppResult<Vec<String>> {
    let endpoint = find(&db.0.lock().unwrap(), &id)?;
    tauri::async_runtime::spawn_blocking(move || {
        let key = key_of(&endpoint.id).unwrap_or_default();
        let request = authorized(agent(Some(60)).get(&api_url(&endpoint, "models")), &endpoint, &key);
        let mut response = request.call().map_err(|e| AppError::Invalid(format!("Could not connect: {e}")))?;
        let status = response.status().as_u16();
        let body = response.body_mut().read_to_string().unwrap_or_default();
        if status >= 300 {
            return Err(AppError::Invalid(redact(&http_failure(status, &body))));
        }
        let value: Value = serde_json::from_str(&body).map_err(|_| AppError::Invalid("unexpected reply".into()))?;
        Ok(value["data"]
            .as_array()
            .map(|list| list.iter().filter_map(|m| m["id"].as_str().map(String::from)).collect())
            .unwrap_or_default())
    })
    .await
    .map_err(|e| AppError::Internal(e.to_string()))?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_only_travel_encrypted_or_locally() {
        assert_eq!(check_url("https://api.example.com/v1/").unwrap(), "https://api.example.com/v1");
        assert!(check_url("http://localhost:11434/v1").is_ok());
        assert!(check_url("http://localhost.evil.com/v1").is_err());
        assert!(check_url("http://api.example.com").is_err());
    }

    #[test]
    fn reads_both_streaming_formats() {
        let mut reply = Reply::default();
        let openai = json!({ "choices": [{ "delta": { "content": "Hel" } }] });
        assert_eq!(feed(&mut reply, &openai).as_deref(), Some("Hel"));
        let anthropic = json!({ "type": "content_block_delta", "delta": { "text": "lo" } });
        assert_eq!(feed(&mut reply, &anthropic).as_deref(), Some("lo"));
        feed(&mut reply, &json!({ "message": { "usage": { "input_tokens": 12 } } }));
        feed(&mut reply, &json!({ "usage": { "output_tokens": 3 } }));
        assert_eq!((reply.text.as_str(), reply.input_tokens, reply.output_tokens), ("Hello", 12, 3));
        feed(&mut reply, &json!({ "error": { "message": "bad key" } }));
        assert_eq!(reply.error.as_deref(), Some("bad key"));
    }
}
