//! The Remote Control web server. It serves the app's own frontend and passes
//! its commands to the same handlers the desktop window uses, over one
//! WebSocket (quick tunnels carry neither server-sent events nor minutes-long
//! requests).
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use axum::{
    Router,
    extract::{
        State,
        ws::{CloseFrame, Message, WebSocket, WebSocketUpgrade},
    },
    http::{HeaderMap, StatusCode, Uri, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde_json::{Value, json};
use tauri::ipc::{CallbackFn, InvokeBody, InvokeError, InvokeResponse, InvokeResponseBody};
use tauri::webview::InvokeRequest;
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::{broadcast, mpsc, oneshot, watch};

/// What a remote browser may call. Terminals, app settings, backups, file paths
/// on this computer and anything that registers a new command to run stay on
/// the desktop.
const ALLOWED: &[&str] = &[
    "project_list",
    "project_open",
    "project_list_dir",
    "project_read_file",
    "project_stats",
    "project_git_status",
    "project_git_diff",
    "project_git_checkpoint_list",
    "project_git_branches",
    "project_knowledge_list",
    "project_search",
    "project_image",
    "project_context_get",
    "conversation_search",
    "conversation_list",
    "conversation_create",
    "conversation_get",
    "conversation_update",
    "conversation_delete",
    "conversation_delete_message",
    "conversation_truncate_from",
    "conversation_fork",
    "conversation_track_file",
    "conversation_list_files",
    "conversation_compact",
    "workspace_stats",
    "context_preview",
    "task_list",
    "task_create",
    "task_diff",
    "attachment_add_data",
    "attachment_preview",
    "mcp_list",
    "mcp_discover",
    "mcp_launch_configs",
    "skill_list",
    "skill_dir_list",
    "skill_discover",
    "provider_detect",
    "provider_usage",
    "graph_get",
    "settings_get",
    "activity_list",
    "agent_send_prompt",
    "agent_run_list",
    "agent_run_live",
    "agent_run_cancel",
];

/// What CiraCode's sidebar may also do: it runs on this computer, so it can
/// add the folder it has open as a project.
const ASSISTANT_ALSO: &[&str] = &["project_register"];

/// Commands after which the desktop window has to reload its chats.
fn changes_chats(cmd: &str) -> bool {
    (cmd.starts_with("conversation_") || cmd == "task_create")
        && !matches!(cmd, "conversation_list" | "conversation_get" | "conversation_search" | "conversation_list_files")
}

#[derive(Clone)]
struct ServerState {
    app: AppHandle,
    token: Arc<String>,
    events_tx: broadcast::Sender<String>,
    stopped: watch::Receiver<()>,
    /// This server is the one CiraCode's assistant sidebar talks to.
    assistant: bool,
}

async fn invoke(app: AppHandle, cmd: String, args: Value, assistant: bool) -> Result<Value, Value> {
    if !ALLOWED.contains(&cmd.as_str()) && !(assistant && ASSISTANT_ALSO.contains(&cmd.as_str())) {
        return Err(json!("This is only available in the desktop app."));
    }
    let window = app.get_webview_window("main").ok_or_else(|| json!("The CiraCLI window is closed."))?;
    let webview: tauri::Webview = window.as_ref().clone();
    let request = InvokeRequest {
        cmd,
        callback: CallbackFn(0),
        error: CallbackFn(1),
        url: webview.url().map_err(|e| json!(e.to_string()))?,
        body: InvokeBody::Json(args),
        headers: Default::default(),
        invoke_key: app.invoke_key().to_string(),
    };
    let (tx, rx) = oneshot::channel();
    tokio::task::spawn_blocking(move || {
        webview.on_message(
            request,
            Box::new(move |_, _, response, _, _| {
                let _ = tx.send(response);
            }),
        );
    });
    match rx.await {
        Ok(InvokeResponse::Ok(InvokeResponseBody::Json(body))) => {
            serde_json::from_str(&body).map_err(|e| json!(e.to_string()))
        }
        Ok(InvokeResponse::Ok(InvokeResponseBody::Raw(bytes))) => Ok(json!(bytes)),
        Ok(InvokeResponse::Err(InvokeError(error))) => Err(error),
        Err(_) => Err(json!("The command did not answer.")),
    }
}

async fn run_command(app: AppHandle, request: Value, replies: mpsc::Sender<String>, assistant: bool) {
    let id = request["id"].clone();
    let cmd = request["cmd"].as_str().unwrap_or_default().to_string();
    let args = request.get("args").cloned().unwrap_or_else(|| json!({}));
    let chat = args["conversationId"].as_str().or_else(|| args["id"].as_str()).map(String::from);
    let result = invoke(app.clone(), cmd.clone(), args, assistant).await;
    if result.is_ok() && changes_chats(&cmd) {
        let _ = app.emit("remote:conversations-changed", chat.unwrap_or_default());
    }
    let ok = result.is_ok();
    let value = result.unwrap_or_else(|e| e);
    let _ = replies.send(json!({ "type": "result", "id": id, "ok": ok, "value": value }).to_string()).await;
}

async fn socket(mut ws: WebSocket, st: ServerState) {
    // The token comes as the first message, so it is never part of a URL.
    let hello = tokio::time::timeout(Duration::from_secs(10), ws.recv()).await;
    let authorised = matches!(&hello, Ok(Some(Ok(Message::Text(text))))
        if serde_json::from_str::<Value>(text).is_ok_and(|v| v["token"].as_str() == Some(st.token.as_str())));
    if !authorised {
        let frame = CloseFrame { code: 4001, reason: "invalid token".into() };
        let _ = ws.send(Message::Close(Some(frame))).await;
        return;
    }
    let mut events = st.events_tx.subscribe();
    let mut stopped = st.stopped.clone();
    let (replies, mut outbox) = mpsc::channel::<String>(64);
    if ws.send(Message::text(r#"{"type":"ready"}"#)).await.is_err() {
        return;
    }
    let mut ping = tokio::time::interval(Duration::from_secs(25));
    loop {
        let out = tokio::select! {
            // Resolves once Remote Control is stopped or restarted.
            _ = stopped.changed() => break,
            incoming = ws.recv() => match incoming {
                Some(Ok(Message::Text(text))) => {
                    if let Ok(request) = serde_json::from_str::<Value>(&text) {
                        tokio::spawn(run_command(st.app.clone(), request, replies.clone(), st.assistant));
                    }
                    continue;
                }
                Some(Ok(Message::Close(_))) | Some(Err(_)) | None => break,
                Some(Ok(_)) => continue,
            },
            reply = outbox.recv() => match reply {
                Some(reply) => Message::text(reply),
                None => break,
            },
            event = events.recv() => match event {
                Ok(event) => Message::text(event),
                // Too slow to keep up: reconnecting makes the page reload its state.
                Err(_) => break,
            },
            _ = ping.tick() => Message::Ping(Default::default()),
        };
        if ws.send(out).await.is_err() {
            break;
        }
    }
}

async fn ws_handler(State(st): State<ServerState>, upgrade: WebSocketUpgrade) -> Response {
    upgrade.max_message_size(48 * 1024 * 1024).on_upgrade(move |ws| socket(ws, st))
}

/// CiraCode's buttons for switching back to CiraCLI.
async fn focus_handler(State(st): State<ServerState>, headers: HeaderMap, body: String) -> StatusCode {
    let expected = format!("Bearer {}", st.token);
    if headers.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()) != Some(expected.as_str()) {
        return StatusCode::UNAUTHORIZED;
    }
    let Ok(request) = serde_json::from_str::<Value>(&body) else { return StatusCode::BAD_REQUEST };
    let Some(window) = st.app.get_webview_window("main") else { return StatusCode::CONFLICT };
    let _ = window.unminimize();
    let _ = window.show();
    let _ = window.set_focus();
    let view = if request["view"] == "mcp" { "mcp" } else { "chat" };
    let _ = st.app.emit("ciracode:focus", json!({ "view": view, "folder": request["folder"].as_str() }));
    StatusCode::NO_CONTENT
}

/// The built frontend. It holds nothing private, so it needs no token.
async fn asset_handler(State(st): State<ServerState>, uri: Uri) -> Response {
    let path = match uri.path() {
        "/" => "index.html",
        other => other.trim_start_matches('/'),
    };
    match st.app.asset_resolver().get(path.to_string()) {
        Some(asset) => {
            // Only CiraCode's sidebar may frame the app, and only the local server it uses.
            // That sidebar sits inside CiraCLI's own window, so every page above it is local.
            let frames = if st.assistant {
                (header::CONTENT_SECURITY_POLICY, "frame-ancestors http://*.localhost:* http://localhost:*".to_string())
            } else {
                (header::X_FRAME_OPTIONS, "DENY".to_string())
            };
            (
                [(header::CONTENT_TYPE, asset.mime_type), (header::REFERRER_POLICY, "no-referrer".to_string()), frames],
                asset.bytes,
            )
                .into_response()
        }
        None => (
            StatusCode::NOT_FOUND,
            "The web interface is not built. Run `npm run build` once, then reload.",
        )
            .into_response(),
    }
}

/// Serves until the returned sender is dropped.
pub async fn start_http_server(
    app: AppHandle,
    token: String,
    allow_lan: bool,
    events_tx: broadcast::Sender<String>,
    assistant: bool,
) -> Result<(u16, watch::Sender<()>), String> {
    let ip = if allow_lan { [0, 0, 0, 0] } else { [127, 0, 0, 1] };
    let listener = tokio::net::TcpListener::bind(SocketAddr::from((ip, 0)))
        .await
        .map_err(|e| format!("Failed to bind remote control server: {e}"))?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();

    let (stop, mut stopped) = watch::channel(());
    let state = ServerState { app, token: Arc::new(token), events_tx, stopped: stopped.clone(), assistant };
    let mut router = Router::new().route("/ws", get(ws_handler));
    if assistant {
        router = router.route("/bridge/focus", post(focus_handler));
    }
    let router = router.fallback(asset_handler).with_state(state);

    tokio::spawn(async move {
        let _ = axum::serve(listener, router)
            .with_graceful_shutdown(async move {
                let _ = stopped.changed().await;
            })
            .await;
    });

    Ok((port, stop))
}
