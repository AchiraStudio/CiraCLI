//! CiraCode, the Code - OSS build CiraCLI installs, opens and keeps up to date.

mod install;
mod release;
mod server;

use crate::app::errors::{AppError, AppResult};
use crate::database::Db;
use crate::{remote, settings};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

const CHECK_EVERY: Duration = Duration::from_secs(4 * 60 * 60);

#[derive(Debug, Clone, Copy, Default, Serialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Phase {
    #[default]
    Idle,
    Checking,
    Downloading,
    Installing,
    Starting,
}

#[derive(Default)]
struct Progress {
    phase: Phase,
    percent: u8,
    error: String,
    latest: Option<release::Manifest>,
}

#[derive(Default)]
pub struct CiraCode {
    progress: Mutex<Progress>,
    /// One download at a time: an install or an update.
    working: AtomicBool,
    /// Held while the editor starts or the current version changes. Apart from
    /// `working`, so a background update check never stops CiraCode opening.
    switching: Mutex<()>,
    server: Mutex<Option<server::Server>>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub supported: bool,
    pub installed: Option<String>,
    pub previous: Option<String>,
    pub staged: Option<String>,
    /// The newest published version, once a check has reached it.
    pub latest: Option<String>,
    pub latest_upstream: Option<String>,
    pub running: bool,
    pub phase: Phase,
    pub percent: u8,
    pub error: String,
    /// The folder open in CiraCode, while it runs.
    pub workspace: Option<String>,
    /// Where the running editor is, sign-in included. CiraCLI shows it in its window.
    pub url: Option<String>,
}

pub fn root(app: &AppHandle) -> AppResult<PathBuf> {
    Ok(app.path().app_data_dir().map_err(|e| AppError::Internal(e.to_string()))?.join("ciracode"))
}

fn workspace(root: &Path) -> Option<String> {
    let json = std::fs::read_to_string(root.join("workspace.json")).ok()?;
    let value: serde_json::Value = serde_json::from_str(&json).ok()?;
    value["folder"].as_str().filter(|s| !s.is_empty()).map(String::from)
}

fn status(app: &AppHandle) -> Status {
    let state = app.state::<CiraCode>();
    let root = root(app).unwrap_or_default();
    let installed = install::read(&root);
    let url = state.server.lock().unwrap().as_mut().and_then(|s| s.running().then(|| s.url.clone()));
    let running = url.is_some();
    let progress = state.progress.lock().unwrap();
    Status {
        supported: cfg!(all(windows, target_arch = "x86_64")),
        installed: installed.current,
        previous: installed.previous,
        staged: installed.staged,
        latest: progress.latest.as_ref().map(|m| m.version.clone()),
        latest_upstream: progress.latest.as_ref().map(|m| m.upstream.tag.clone()),
        running,
        phase: progress.phase,
        percent: progress.percent,
        error: progress.error.clone(),
        workspace: if running { workspace(&root) } else { None },
        url,
    }
}

fn announce(app: &AppHandle) {
    let _ = app.emit("ciracode:status", status(app));
}

fn step(app: &AppHandle, phase: Phase, percent: u8) {
    {
        let state = app.state::<CiraCode>();
        let mut progress = state.progress.lock().unwrap();
        progress.phase = phase;
        progress.percent = percent;
    }
    announce(app);
}

fn is_running(app: &AppHandle) -> bool {
    app.state::<CiraCode>().server.lock().unwrap().as_mut().is_some_and(server::Server::running)
}

/// Stops the editor's server and everything it started.
pub fn stop(app: &AppHandle) {
    let server = app.state::<CiraCode>().server.lock().unwrap().take();
    if let Some(server) = server {
        server.stop();
    }
}

/// Runs `work` unless another CiraCode operation is under way, and records how it went.
fn exclusively<T>(app: &AppHandle, work: impl FnOnce() -> AppResult<T>) -> AppResult<T> {
    let state = app.state::<CiraCode>();
    if state.working.swap(true, Ordering::SeqCst) {
        return Err(AppError::Invalid("CiraCode is already being set up. Give it a moment.".into()));
    }
    state.progress.lock().unwrap().error.clear();
    let result = work();
    {
        let mut progress = state.progress.lock().unwrap();
        progress.phase = Phase::Idle;
        progress.percent = 0;
        if let Err(e) = &result {
            progress.error = e.to_string();
        }
    }
    state.working.store(false, Ordering::SeqCst);
    announce(app);
    result
}

fn find_latest(app: &AppHandle) -> AppResult<release::Manifest> {
    step(app, Phase::Checking, 0);
    let manifest = release::latest()?;
    app.state::<CiraCode>().progress.lock().unwrap().latest = Some(manifest.clone());
    Ok(manifest)
}

/// Downloads, checks and unpacks a release beside the others. It is not used yet.
fn fetch(app: &AppHandle, manifest: &release::Manifest) -> AppResult<()> {
    let root = root(app)?;
    let target = install::version_dir(&root, &manifest.version);
    if install::health_check(&target).is_ok() {
        return Ok(());
    }
    step(app, Phase::Downloading, 0);
    let zip = release::download(manifest, &root.join("downloads"), |percent| step(app, Phase::Downloading, percent))?;
    step(app, Phase::Installing, 0);
    let partial = root.join("versions").join(format!("{}.partial", manifest.version));
    for stale in [&partial, &target] {
        if stale.exists() {
            std::fs::remove_dir_all(stale)?;
        }
    }
    release::extract(&zip, &partial)?;
    let checked = install::health_check(&partial);
    if checked.is_err() {
        let _ = std::fs::remove_dir_all(&partial);
    }
    checked?;
    std::fs::rename(&partial, &target)?;
    let _ = std::fs::remove_file(zip);
    Ok(())
}

/// Switches to a waiting update, if CiraCode is closed. The caller holds `switching`.
fn apply_staged(app: &AppHandle) -> AppResult<bool> {
    let root = root(app)?;
    let Some(staged) = install::read(&root).staged else { return Ok(false) };
    if is_running(app) || install::health_check(&install::version_dir(&root, &staged)).is_err() {
        return Ok(false);
    }
    install::activate(&root, &staged)?;
    install::prune(&root);
    Ok(true)
}

/// Looks for a newer release and, when `download` is set, gets it ready.
fn update(app: &AppHandle, download: bool) -> AppResult<()> {
    exclusively(app, || {
        let root = root(app)?;
        let installed = install::read(&root);
        let manifest = find_latest(app)?;
        let Some(current) = installed.current else { return Ok(()) };
        let waiting = installed.staged.as_deref() == Some(manifest.version.as_str());
        if download && !waiting && release::is_newer(&manifest.version, &current) {
            fetch(app, &manifest)?;
            let mut installed = install::read(&root);
            installed.staged = Some(manifest.version.clone());
            install::write(&root, &installed)?;
        }
        let state = app.state::<CiraCode>();
        let _one = state.switching.lock().unwrap();
        apply_staged(app)?;
        Ok(())
    })
}

fn launch(app: &AppHandle, root: &Path, version: &str) -> AppResult<()> {
    let dir = install::version_dir(root, version);
    install::add_extension(&dir)?;
    // Without it the editor keeps its own title bar below CiraCLI's, and still works.
    if let Err(e) = install::add_shell(&dir) {
        tracing::warn!(error = %e, "CiraCode's title bar could not be joined to CiraCLI's");
    }
    let server = server::start(root, &dir)?;
    *app.state::<CiraCode>().server.lock().unwrap() = Some(server);
    Ok(())
}

/// Starts CiraCode's server if it is not already running. There is only ever one.
fn open(app: &AppHandle, folder: Option<String>) -> AppResult<()> {
    let root = root(app)?;
    if let Some(folder) = folder.filter(|f| Path::new(f).is_dir()) {
        std::fs::create_dir_all(&root)?;
        std::fs::write(root.join("workspace.json"), serde_json::json!({ "folder": folder }).to_string())?;
    }
    if is_running(app) {
        announce(app);
        return Ok(());
    }
    let updated = apply_staged(app)?;
    let current = install::read(&root)
        .current
        .ok_or_else(|| AppError::Invalid("CiraCode is not installed yet.".into()))?;
    remote::start_assistant_bridge(app, &root)?;
    step(app, Phase::Starting, 0);
    if let Err(failed) = launch(app, &root, &current) {
        // An update that does not start is undone.
        if !updated || install::roll_back(&root).is_err() {
            return Err(failed);
        }
        let now = install::read(&root).current.unwrap_or_default();
        launch(app, &root, &now)?;
        app.state::<CiraCode>().progress.lock().unwrap().error =
            format!("CiraCode {current} did not start, so {now} was restored.");
    }
    Ok(())
}

async fn blocking<T: Send + 'static>(work: impl FnOnce() -> AppResult<T> + Send + 'static) -> AppResult<T> {
    tauri::async_runtime::spawn_blocking(work).await.map_err(|e| AppError::Internal(e.to_string()))?
}

#[tauri::command]
pub async fn ciracode_status(app: AppHandle) -> AppResult<Status> {
    blocking(move || Ok(status(&app))).await
}

/// Checks for a newer release and downloads it if there is one.
#[tauri::command]
pub async fn ciracode_check(app: AppHandle) -> AppResult<Status> {
    blocking(move || {
        update(&app, true)?;
        Ok(status(&app))
    })
    .await
}

#[tauri::command]
pub async fn ciracode_install(app: AppHandle) -> AppResult<Status> {
    blocking(move || {
        exclusively(&app, || {
            let manifest = find_latest(&app)?;
            fetch(&app, &manifest)?;
            let state = app.state::<CiraCode>();
            let _one = state.switching.lock().unwrap();
            install::activate(&root(&app)?, &manifest.version)?;
            Ok(())
        })?;
        Ok(status(&app))
    })
    .await
}

#[tauri::command]
pub async fn ciracode_open(app: AppHandle, folder: Option<String>) -> AppResult<Status> {
    blocking(move || {
        let state = app.state::<CiraCode>();
        let _one = state.switching.lock().unwrap();
        state.progress.lock().unwrap().error.clear();
        let result = open(&app, folder);
        {
            let mut progress = state.progress.lock().unwrap();
            // A download under way keeps its own progress.
            if !state.working.load(Ordering::SeqCst) {
                progress.phase = Phase::Idle;
            }
            if let Err(e) = &result {
                progress.error = e.to_string();
            }
        }
        announce(&app);
        result?;
        Ok(status(&app))
    })
    .await
}

/// Stops CiraCode. Unsaved files are kept and come back the next time it opens.
#[tauri::command]
pub async fn ciracode_close(app: AppHandle) -> AppResult<()> {
    blocking(move || {
        stop(&app);
        announce(&app);
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn ciracode_rollback(app: AppHandle) -> AppResult<Status> {
    blocking(move || {
        exclusively(&app, || {
            if is_running(&app) {
                return Err(AppError::Invalid("Stop CiraCode first.".into()));
            }
            let state = app.state::<CiraCode>();
            let _one = state.switching.lock().unwrap();
            install::roll_back(&root(&app)?)?;
            Ok(())
        })?;
        Ok(status(&app))
    })
    .await
}

/// Passes the theme, and a button pressed in CiraCLI's bottom bar, to the
/// assistant extension, which watches this file.
#[tauri::command]
pub async fn ciracode_tell(app: AppHandle, theme: String, command: Option<String>) -> AppResult<()> {
    blocking(move || {
        let root = root(&app)?;
        if !root.is_dir() {
            return Ok(());
        }
        let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis();
        let message = serde_json::json!({ "theme": theme, "command": command, "at": at as u64 });
        // Renamed into place so it is never read half written.
        let partial = root.join("shell.json.partial");
        std::fs::write(&partial, message.to_string())?;
        std::fs::rename(partial, root.join("shell.json"))?;
        Ok(())
    })
    .await
}

/// Watches the editor, and checks for updates in the background once installed.
pub fn start(app: AppHandle) {
    std::thread::spawn(move || {
        let mut checked: Option<Instant> = None;
        let mut was = false;
        loop {
            let installed = root(&app).map(|r| install::read(&r)).unwrap_or_default();
            if installed.current.is_some() {
                let running = is_running(&app);
                if was && !running {
                    let state = app.state::<CiraCode>();
                    let _one = state.switching.lock().unwrap();
                    let _ = apply_staged(&app);
                    announce(&app);
                }
                was = running;
                if checked.is_none_or(|t| t.elapsed() >= CHECK_EVERY) {
                    checked = Some(Instant::now());
                    let auto = settings::load(&app.state::<Db>().0.lock().unwrap()).ciracode_auto_update;
                    if let Err(e) = update(&app, auto) {
                        tracing::warn!(error = %e, "CiraCode update check failed");
                    }
                }
            }
            std::thread::sleep(Duration::from_secs(5));
        }
    });
}
