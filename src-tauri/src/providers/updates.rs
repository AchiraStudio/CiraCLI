//! Keeps the agent CLIs current. On a timer CiraCLI reads each installed CLI's
//! version and the latest one published on npm. When no agent is running it
//! installs the update with the CLI's own updater, and tells the window what changed.

use super::commands::ActiveRuns;
use super::discovery;
use super::info;
use crate::app::errors::{AppError, AppResult};
use crate::app::redact::redact;
use crate::database::Db;
use crate::settings;
use serde::Serialize;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};

/// The full list, after every check.
pub const EVENT: &str = "cli-updates:updated";
/// Short lines for the user, only when something was installed or failed.
pub const NOTICE_EVENT: &str = "cli-updates:notice";

/// Provider id, display name, and the npm package when the CLI is published there.
const CLIS: [(&str, &str, Option<&str>); 5] = [
    ("claude_code", "Claude Code", Some("@anthropic-ai/claude-code")),
    ("agy", "Antigravity CLI", None),
    ("codex", "Codex CLI", Some("@openai/codex")),
    ("gemini_cli", "Gemini CLI", Some("@google/gemini-cli")),
    ("opencode", "OpenCode", Some("opencode-ai")),
];

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CliUpdate {
    pub id: String,
    pub name: String,
    pub installed: String,
    /// Empty when the latest version cannot be read.
    pub latest: String,
    pub state: &'static str,
    pub updatable: bool,
    /// Result of the last update attempt in the latest check, if any.
    pub message: String,
}

/// What a check may do besides looking.
pub enum Install {
    Never,
    /// Install what is out of date, but only while no agent is running.
    IfIdle,
    /// Install this one CLI now, if no agent is running.
    Only(String),
}

static STATE: Mutex<Vec<CliUpdate>> = Mutex::new(Vec::new());
/// Only one check at a time, so a manual check and the timer never overlap.
static BUSY: AtomicBool = AtomicBool::new(false);

struct Busy;

impl Drop for Busy {
    fn drop(&mut self) {
        BUSY.store(false, Ordering::SeqCst);
    }
}

fn command(program: &str) -> Command {
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd
}

/// Runs a command and returns whether it succeeded and what it printed. Gives up after `timeout`.
fn run_capture(mut cmd: Command, timeout: Duration) -> Option<(bool, String)> {
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let child = cmd.spawn().ok()?;
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(child.wait_with_output());
    });
    let out = rx.recv_timeout(timeout).ok()?.ok()?;
    let mut text = String::from_utf8_lossy(&out.stdout).to_string();
    text.push_str(&String::from_utf8_lossy(&out.stderr));
    Some((out.status.success(), text))
}

/// The latest version of an npm package, from the public registry.
fn latest_npm(package: &str) -> Option<String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .max_redirects(0)
        .http_status_as_error(true)
        .timeout_global(Some(Duration::from_secs(20)))
        .build()
        .into();
    let mut res = agent.get(&format!("https://registry.npmjs.org/{package}/latest")).call().ok()?;
    let body: serde_json::Value = serde_json::from_str(&res.body_mut().read_to_string().ok()?).ok()?;
    body.get("version")?.as_str().map(str::to_string)
}

/// The version number at the start of a `--version` line, e.g. `2.1.350` from `2.1.350 (Claude Code)`.
fn first_token(version_line: &str) -> String {
    version_line.split_whitespace().next().unwrap_or_default().to_string()
}

fn numbers(version: &str) -> Vec<u64> {
    let core = version.trim().trim_start_matches('v');
    let core = core.split(|c: char| !(c.is_ascii_digit() || c == '.')).next().unwrap_or_default();
    core.split('.').filter_map(|part| part.parse().ok()).collect()
}

/// True when `latest` is a higher version than `installed`.
pub fn is_newer(latest: &str, installed: &str) -> bool {
    let (a, b) = (numbers(latest), numbers(installed));
    if a.is_empty() || b.is_empty() {
        return false;
    }
    for i in 0..a.len().max(b.len()) {
        let (x, y) = (a.get(i).copied().unwrap_or(0), b.get(i).copied().unwrap_or(0));
        if x != y {
            return x > y;
        }
    }
    false
}

fn last_line(text: &str) -> String {
    let line = text.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or_default().trim();
    redact(line).chars().take(200).collect()
}

/// npm-installed CLIs live in npm's global folder. Others were installed another way,
/// and CiraCLI leaves those alone.
fn installed_by_npm(path: &str) -> bool {
    path.to_ascii_lowercase().contains("npm")
}

/// Runs the CLI's own updater. None when CiraCLI has no way to update that CLI.
fn install_update(path: &str, id: &str, npm: Option<&str>) -> Option<(bool, String)> {
    let cmd = match (id, npm) {
        ("claude_code" | "agy", _) => {
            let mut cmd = command(path);
            cmd.arg("update");
            cmd
        }
        (_, Some(package)) if installed_by_npm(path) => {
            let spec = format!("{package}@latest");
            if cfg!(windows) {
                let mut cmd = command("cmd");
                cmd.args(["/C", "npm", "install", "-g", &spec]);
                cmd
            } else {
                let mut cmd = command("npm");
                cmd.args(["install", "-g", &spec]);
                cmd
            }
        }
        _ => return None,
    };
    run_capture(cmd, Duration::from_secs(600))
}

/// Looks at every installed CLI, and installs updates as `install` allows.
/// Returns false, having done nothing, when another check is already under way.
pub fn cycle(app: &AppHandle, install: Install) -> bool {
    if BUSY.swap(true, Ordering::SeqCst) {
        return false;
    }
    let _busy = Busy;

    let providers = discovery::cached_or_detect();
    let mut list: Vec<CliUpdate> = Vec::new();
    for (id, name, npm) in CLIS {
        let Some(path) = providers.iter().find(|p| p.id == id && p.installed).and_then(|p| p.path.clone()) else {
            continue;
        };
        let installed = first_token(&info::version(&path));
        let latest = npm.and_then(latest_npm).unwrap_or_default();
        let state = if installed.is_empty() || latest.is_empty() {
            "unknown"
        } else if is_newer(&latest, &installed) {
            "outdated"
        } else {
            "current"
        };
        let updatable = id == "claude_code" || id == "agy" || (npm.is_some() && installed_by_npm(&path));
        list.push(CliUpdate {
            id: id.into(),
            name: name.into(),
            installed,
            latest,
            state,
            updatable,
            message: String::new(),
        });
    }

    let mut notices: Vec<String> = Vec::new();
    let handle = app.state::<ActiveRuns>();
    for entry in list.iter_mut().filter(|e| e.updatable) {
        // Never change a CLI under a running agent.
        if handle.count() > 0 {
            break;
        }
        let wanted = match &install {
            Install::Never => false,
            // Antigravity has no published version to compare with, so its updater decides.
            Install::IfIdle => entry.state == "outdated" || entry.id == "agy",
            Install::Only(id) => &entry.id == id,
        };
        if !wanted {
            continue;
        }
        let Some(path) = providers.iter().find(|p| p.id == entry.id).and_then(|p| p.path.clone()) else {
            continue;
        };
        let npm = CLIS.iter().find(|(id, _, _)| *id == entry.id).and_then(|(_, _, npm)| *npm);
        let Some((ok, output)) = install_update(&path, &entry.id, npm) else { continue };
        let after = first_token(&info::version(&path));
        if !ok {
            entry.message = format!("Update failed: {}", last_line(&output));
            notices.push(format!("{} update failed.", entry.name));
        } else if !after.is_empty() && after != entry.installed {
            entry.message = format!("Updated to {after}");
            notices.push(format!("{} updated to {after}.", entry.name));
            entry.installed = after;
            entry.state = if entry.latest.is_empty() || !is_newer(&entry.latest, &entry.installed) {
                "current"
            } else {
                "outdated"
            };
        } else {
            entry.message = "Already up to date".into();
        }
    }

    *STATE.lock().unwrap() = list.clone();
    let _ = app.emit(EVENT, &list);
    if !notices.is_empty() {
        let db = app.state::<Db>();
        let conn = db.0.lock().unwrap();
        for notice in &notices {
            settings::log(&conn, None, None, "cli", notice);
        }
        drop(conn);
        let _ = app.emit(NOTICE_EVENT, &notices);
    }
    true
}

/// The timer: check every `cli_check_minutes` (0 pauses it), and install when `cli_auto_update` is on.
pub async fn run_schedule(app: AppHandle) {
    tokio::time::sleep(Duration::from_secs(30)).await;
    loop {
        let (minutes, auto) = {
            let db = app.state::<Db>();
            let conn = db.0.lock().unwrap();
            let s = settings::load(&conn);
            (s.cli_check_minutes, s.cli_auto_update)
        };
        if minutes == 0 {
            tokio::time::sleep(Duration::from_secs(60)).await;
            continue;
        }
        let handle = app.clone();
        let install = if auto { Install::IfIdle } else { Install::Never };
        let _ = tauri::async_runtime::spawn_blocking(move || cycle(&handle, install)).await;
        tokio::time::sleep(Duration::from_secs(u64::from(minutes) * 60)).await;
    }
}

#[tauri::command]
pub async fn cli_updates_get() -> AppResult<Vec<CliUpdate>> {
    Ok(STATE.lock().unwrap().clone())
}

/// Checks now. Installs updates only if automatic updates are on.
#[tauri::command]
pub async fn cli_updates_check(app: AppHandle, db: State<'_, Db>) -> AppResult<Vec<CliUpdate>> {
    let auto = settings::load(&db.0.lock().unwrap()).cli_auto_update;
    let handle = app.clone();
    let install = if auto { Install::IfIdle } else { Install::Never };
    tauri::async_runtime::spawn_blocking(move || cycle(&handle, install))
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;
    Ok(STATE.lock().unwrap().clone())
}

/// Installs one CLI's update now, unless an agent is running.
#[tauri::command]
pub async fn cli_update_now(app: AppHandle, runs: State<'_, ActiveRuns>, id: String) -> AppResult<Vec<CliUpdate>> {
    if runs.count() > 0 {
        return Err(AppError::Invalid("Wait until no agent is running, then update.".into()));
    }
    let handle = app.clone();
    let ran = tauri::async_runtime::spawn_blocking(move || cycle(&handle, Install::Only(id)))
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;
    if !ran {
        return Err(AppError::Invalid("A check is already running. Try again in a moment.".into()));
    }
    Ok(STATE.lock().unwrap().clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_versions_numerically() {
        assert!(is_newer("2.1.351", "2.1.350"));
        assert!(is_newer("1.10.0", "1.9.9"));
        assert!(!is_newer("2.1.350", "2.1.350"));
        assert!(!is_newer("2.1.349", "2.1.350"));
        assert!(is_newer("0.74.0", "0.73"));
        assert!(!is_newer("", "1.0.0"));
    }

    #[test]
    fn reads_the_version_token() {
        assert_eq!(first_token("2.1.350 (Claude Code)"), "2.1.350");
        assert_eq!(first_token(""), "");
    }
}
