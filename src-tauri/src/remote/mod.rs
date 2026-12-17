mod server;
mod tunnel;

use std::net::UdpSocket;
use std::process::Child;
use std::sync::{Arc, Mutex};

use crate::app::errors::{AppError, AppResult};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Listener, Manager, State};
use tokio::sync::{broadcast, watch};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteStatus {
    pub running: bool,
    pub port: Option<u16>,
    pub token: String,
    pub local_url: Option<String>,
    pub lan_url: Option<String>,
    pub public_url: Option<String>,
    pub tunnel_status: String,
    pub tunnel_error: Option<String>,
    pub allow_lan: bool,
    pub use_tunnel: bool,
    pub cloudflared_installed: bool,
    pub cloudflared_path: Option<String>,
}

struct Inner {
    running: bool,
    port: Option<u16>,
    token: String,
    local_url: Option<String>,
    lan_url: Option<String>,
    public_url: Option<String>,
    tunnel_status: String,
    tunnel_error: Option<String>,
    allow_lan: bool,
    use_tunnel: bool,
    /// Dropping it stops the server and every connection to it.
    server: Option<watch::Sender<()>>,
    /// Counts restarts, so a stopped tunnel cannot report into the next one.
    generation: u64,
    tunnel_child: Option<Child>,
    events_tx: broadcast::Sender<String>,
}

pub struct RemoteControlState {
    inner: Arc<Mutex<Inner>>,
    /// The loopback server for CiraCode's sidebar, apart from Remote Control so
    /// that stopping one does not stop the other.
    assistant: Mutex<Option<Assistant>>,
}

struct Assistant {
    /// Dropping it stops the server.
    _server: watch::Sender<()>,
    file: std::path::PathBuf,
}

impl Default for RemoteControlState {
    fn default() -> Self {
        let (events_tx, _) = broadcast::channel(2048);
        Self {
            inner: Arc::new(Mutex::new(Inner {
                running: false,
                port: None,
                token: generate_token(),
                local_url: None,
                lan_url: None,
                public_url: None,
                tunnel_status: "off".into(),
                tunnel_error: None,
                allow_lan: false,
                use_tunnel: true,
                server: None,
                generation: 0,
                tunnel_child: None,
                events_tx,
            })),
            assistant: Mutex::new(None),
        }
    }
}

impl RemoteControlState {
    pub fn stop_all(&self) {
        let mut guard = self.inner.lock().unwrap();
        guard.server = None;
        guard.generation += 1;
        if let Some(mut child) = guard.tunnel_child.take() {
            tunnel::kill_tunnel_child(&mut child);
        }
        guard.running = false;
        guard.port = None;
        guard.local_url = None;
        guard.lan_url = None;
        guard.public_url = None;
        guard.tunnel_status = "off".into();
        guard.tunnel_error = None;
    }

    pub fn snapshot(&self, app: &AppHandle) -> RemoteStatus {
        let bin = tunnel::find_cloudflared(app);
        let guard = self.inner.lock().unwrap();
        RemoteStatus {
            running: guard.running,
            port: guard.port,
            token: guard.token.clone(),
            local_url: guard.local_url.clone(),
            lan_url: guard.lan_url.clone(),
            public_url: guard.public_url.clone(),
            tunnel_status: guard.tunnel_status.clone(),
            tunnel_error: guard.tunnel_error.clone(),
            allow_lan: guard.allow_lan,
            use_tunnel: guard.use_tunnel,
            cloudflared_installed: bin.is_some(),
            cloudflared_path: bin.map(|p| p.to_string_lossy().to_string()),
        }
    }
}

fn generate_token() -> String {
    uuid::Uuid::new_v4().simple().to_string()
}

fn detect_lan_ip() -> Option<String> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("8.8.8.8:80").ok()?;
    let addr = socket.local_addr().ok()?;
    let ip = addr.ip();
    if ip.is_loopback() {
        None
    } else {
        Some(ip.to_string())
    }
}

/// Forward Tauri agent streaming events to all connected remote control SSE clients.
pub fn attach_event_bridge(app: &AppHandle, state: &RemoteControlState) {
    let events = [
        "agent:chunk",
        "agent:part",
        "agent:activity",
        "agent:media",
        "agent:context",
        "agent:usage",
        "agent:run-updated",
        "providers:updated",
        "graph:updated",
        "remote:conversations-changed",
    ];
    for name in events {
        let tx = state.inner.lock().unwrap().events_tx.clone();
        let event_name = name.to_string();
        app.listen_any(name, move |ev| {
            let payload = ev.payload();
            let wrapped = format!(r#"{{"type":"event","event":"{}","payload":{}}}"#, event_name, payload);
            let _ = tx.send(wrapped);
        });
    }
}

/// Starts the server CiraCode's assistant connects to, once, and tells it where
/// that is through a file in this user's app data.
pub fn start_assistant_bridge(app: &AppHandle, dir: &std::path::Path) -> AppResult<()> {
    let state = app.state::<RemoteControlState>();
    let mut assistant = state.assistant.lock().unwrap();
    if assistant.as_ref().is_some_and(|a| a.file.is_file()) {
        return Ok(());
    }
    let token = generate_token();
    let events = state.inner.lock().unwrap().events_tx.clone();
    let (port, server) =
        tauri::async_runtime::block_on(server::start_http_server(app.clone(), token.clone(), false, events, true))
            .map_err(AppError::Internal)?;
    std::fs::create_dir_all(dir)?;
    let file = dir.join("bridge.json");
    std::fs::write(&file, serde_json::json!({ "port": port, "token": token }).to_string())?;
    *assistant = Some(Assistant { _server: server, file });
    Ok(())
}

/// Forgets the server's address when CiraCLI closes.
pub fn stop_assistant_bridge(app: &AppHandle) {
    if let Some(assistant) = app.state::<RemoteControlState>().assistant.lock().unwrap().take() {
        let _ = std::fs::remove_file(assistant.file);
    }
}

#[tauri::command]
pub fn remote_status(app: AppHandle, state: State<'_, RemoteControlState>) -> RemoteStatus {
    state.snapshot(&app)
}

#[tauri::command]
pub async fn remote_start(
    app: AppHandle,
    state: State<'_, RemoteControlState>,
    use_tunnel: bool,
    allow_lan: bool,
) -> Result<RemoteStatus, String> {
    state.stop_all();

    let (token, events_tx) = {
        let mut guard = state.inner.lock().unwrap();
        guard.use_tunnel = use_tunnel;
        guard.allow_lan = allow_lan;
        (guard.token.clone(), guard.events_tx.clone())
    };

    let (port, server) =
        server::start_http_server(app.clone(), token.clone(), allow_lan, events_tx, false).await?;

    let local_url = format!("http://127.0.0.1:{port}/#token={token}");
    let lan_url = if allow_lan {
        detect_lan_ip().map(|ip| format!("http://{ip}:{port}/#token={token}"))
    } else {
        None
    };

    {
        let mut guard = state.inner.lock().unwrap();
        guard.running = true;
        guard.port = Some(port);
        guard.local_url = Some(local_url);
        guard.lan_url = lan_url;
        guard.server = Some(server);
        guard.public_url = None;
        guard.tunnel_error = None;
        guard.tunnel_status = if use_tunnel { "starting".into() } else { "off".into() };
    }

    if use_tunnel {
        match tunnel::find_cloudflared(&app) {
            None => {
                let mut guard = state.inner.lock().unwrap();
                guard.tunnel_status = "missing_binary".into();
                guard.tunnel_error = Some(
                    "cloudflared is not installed. Click Install cloudflared to get a public HTTPS link.".into(),
                );
            }
            Some(bin) => {
                let inner_arc = Arc::clone(&state.inner);
                let generation = state.inner.lock().unwrap().generation;
                let handle = app.clone();
                match tunnel::spawn_quick_tunnel(&bin, port, move |url, status, err| {
                    {
                        let mut guard = inner_arc.lock().unwrap();
                        if guard.generation != generation {
                            return;
                        }
                        guard.public_url = url.map(|u| format!("{u}/#token={token}"));
                        guard.tunnel_status = status.to_string();
                        guard.tunnel_error = err;
                    }
                    let state = handle.state::<RemoteControlState>();
                    let _ = handle.emit("remote:status-changed", state.snapshot(&handle));
                }) {
                    Ok(child) => {
                        let mut guard = state.inner.lock().unwrap();
                        guard.tunnel_child = Some(child);
                    }
                    Err(e) => {
                        let mut guard = state.inner.lock().unwrap();
                        guard.tunnel_status = "error".into();
                        guard.tunnel_error = Some(e);
                    }
                }
            }
        }
    }

    let snap = state.snapshot(&app);
    let _ = app.emit("remote:status-changed", &snap);
    Ok(snap)
}

#[tauri::command]
pub fn remote_stop(app: AppHandle, state: State<'_, RemoteControlState>) -> RemoteStatus {
    state.stop_all();
    let snap = state.snapshot(&app);
    let _ = app.emit("remote:status-changed", &snap);
    snap
}

#[tauri::command]
pub async fn remote_regenerate_token(
    app: AppHandle,
    state: State<'_, RemoteControlState>,
) -> Result<RemoteStatus, String> {
    let (was_running, use_tunnel, allow_lan) = {
        let mut guard = state.inner.lock().unwrap();
        guard.token = generate_token();
        (guard.running, guard.use_tunnel, guard.allow_lan)
    };
    if was_running {
        remote_start(app, state, use_tunnel, allow_lan).await
    } else {
        Ok(state.snapshot(&app))
    }
}

#[tauri::command]
pub async fn remote_install_cloudflared(
    app: AppHandle,
    state: State<'_, RemoteControlState>,
) -> Result<RemoteStatus, String> {
    let app_clone = app.clone();
    tokio::task::spawn_blocking(move || tunnel::install_cloudflared(&app_clone))
        .await
        .map_err(|e| e.to_string())??;

    let (was_running, use_tunnel, allow_lan) = {
        let guard = state.inner.lock().unwrap();
        (guard.running, guard.use_tunnel, guard.allow_lan)
    };
    if was_running && use_tunnel {
        remote_start(app, state, true, allow_lan).await
    } else {
        let snap = state.snapshot(&app);
        let _ = app.emit("remote:status-changed", &snap);
        Ok(snap)
    }
}
