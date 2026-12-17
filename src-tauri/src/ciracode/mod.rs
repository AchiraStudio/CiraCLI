//! CiraCode, the Code - OSS build CiraCLI installs, opens and keeps up to date.

mod install;
mod release;

use crate::app::errors::{AppError, AppResult};
use crate::database::Db;
use crate::{remote, settings};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

const CHECK_EVERY: Duration = Duration::from_secs(4 * 60 * 60);
/// How long a freshly updated CiraCode gets to stay running before it counts as broken.
const PROVE_ITSELF: Duration = Duration::from_secs(8);

#[derive(Debug, Clone, Copy, Default, Serialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Phase {
    #[default]
    Idle,
    Checking,
    Downloading,
    Installing,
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
    /// One install, update or switch at a time.
    working: AtomicBool,
    running: AtomicBool,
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
    let running = state.running.load(Ordering::SeqCst);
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

/// Process ids in `tasklist /FO CSV /NH` output.
fn parse_tasklist(output: &str) -> Vec<u32> {
    output
        .lines()
        .filter_map(|line| {
            let mut fields = line.split("\",\"");
            fields.next()?.trim_start_matches('"').eq_ignore_ascii_case("CiraCode.exe").then_some(())?;
            fields.next()?.trim_matches('"').parse().ok()
        })
        .collect()
}

fn hidden(program: &str) -> Command {
    let mut command = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    command
}

fn is_running() -> bool {
    hidden("tasklist")
        .args(["/FI", "IMAGENAME eq CiraCode.exe", "/FO", "CSV", "/NH"])
        .output()
        .is_ok_and(|o| !parse_tasklist(&String::from_utf8_lossy(&o.stdout)).is_empty())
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

/// Switches to a waiting update, if CiraCode is closed.
fn apply_staged(app: &AppHandle) -> AppResult<bool> {
    let root = root(app)?;
    let Some(staged) = install::read(&root).staged else { return Ok(false) };
    if is_running() || install::health_check(&install::version_dir(&root, &staged)).is_err() {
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
        apply_staged(app)?;
        Ok(())
    })
}

fn spawn(root: &Path, dir: &Path, folder: Option<&str>) -> AppResult<()> {
    let mut command = Command::new(install::executable(dir));
    if let Some(folder) = folder {
        command.arg(folder);
    }
    command.env("CIRACLI_BRIDGE", root.join("bridge.json"));
    // A CiraCLI started from a VS Code terminal would otherwise make Electron act as plain Node.
    command.env_remove("ELECTRON_RUN_AS_NODE");
    command.spawn()?;
    Ok(())
}

/// Opens CiraCode on a folder. An editor that is already open takes the request
/// itself, so there is never a second copy.
fn open(app: &AppHandle, folder: Option<String>) -> AppResult<()> {
    let root = root(app)?;
    let folder = folder.filter(|f| Path::new(f).is_dir());
    let was_running = is_running();
    let updated = if was_running { false } else { apply_staged(app)? };
    let current = install::read(&root)
        .current
        .ok_or_else(|| AppError::Invalid("CiraCode is not installed yet.".into()))?;
    let dir = install::version_dir(&root, &current);
    install::add_extension(&dir)?;
    remote::start_assistant_bridge(app, &root)?;
    spawn(&root, &dir, folder.as_deref())?;
    app.state::<CiraCode>().running.store(true, Ordering::SeqCst);
    announce(app);

    if updated {
        // An update that does not stay open is undone.
        std::thread::sleep(PROVE_ITSELF);
        if !is_running() && install::roll_back(&root).is_ok() {
            let now = install::read(&root).current.unwrap_or_default();
            spawn(&root, &install::version_dir(&root, &now), folder.as_deref())?;
            app.state::<CiraCode>().progress.lock().unwrap().error =
                format!("CiraCode {current} did not start, so {now} was restored.");
            announce(app);
        }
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
        exclusively(&app, || open(&app, folder))?;
        Ok(status(&app))
    })
    .await
}

/// Asks CiraCode to close, as its own close button would, so it can prompt about unsaved files.
#[tauri::command]
pub async fn ciracode_close() -> AppResult<()> {
    blocking(|| {
        hidden("taskkill").args(["/IM", "CiraCode.exe"]).output()?;
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn ciracode_rollback(app: AppHandle) -> AppResult<Status> {
    blocking(move || {
        exclusively(&app, || {
            if is_running() {
                return Err(AppError::Invalid("Close CiraCode first.".into()));
            }
            install::roll_back(&root(&app)?)?;
            Ok(())
        })?;
        Ok(status(&app))
    })
    .await
}

/// Watches the editor, and checks for updates in the background once installed.
pub fn start(app: AppHandle) {
    std::thread::spawn(move || {
        let mut checked: Option<Instant> = None;
        loop {
            let installed = root(&app).map(|r| install::read(&r)).unwrap_or_default();
            if installed.current.is_some() {
                let running = is_running();
                let state = app.state::<CiraCode>();
                let was = state.running.swap(running, Ordering::SeqCst);
                // Also when it was started from the Start menu.
                if running && let Ok(root) = root(&app) {
                    let _ = remote::start_assistant_bridge(&app, &root);
                }
                if was != running {
                    announce(&app);
                }
                if was && !running && apply_staged(&app).unwrap_or(false) {
                    announce(&app);
                }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_tasklist_output() {
        let running = "\"CiraCode.exe\",\"4120\",\"Console\",\"1\",\"120,004 K\"\r\n\"CiraCode.exe\",\"88\",\"Console\",\"1\",\"9 K\"\r\n";
        assert_eq!(parse_tasklist(running), [4120, 88]);
        assert!(parse_tasklist("INFO: No tasks are running which match the specified criteria.\r\n").is_empty());
    }
}
