//! What is known about each provider: its version, whether it is signed in, and
//! which features CiraCLI can really use with it.

use super::discovery::{self, ProviderStatus};
use crate::app::errors::{AppError, AppResult};
use crate::database::Db;
use serde::Serialize;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use tauri::State;

const FEATURES: [&str; 10] = [
    "Streaming replies",
    "Tool activity",
    "Interactive terminal",
    "Native session resume",
    "Cancel",
    "Approval prompts",
    "Model choice",
    "Reasoning effort",
    "File attachments",
    "Usage reporting",
];

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Capability {
    pub name: &'static str,
    /// `supported`, `unsupported` or `unknown` (not verified).
    pub state: &'static str,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderInfo {
    pub id: String,
    pub version: String,
    /// `signed_in` or `unknown`; CiraCLI never reads the credentials themselves.
    pub auth: &'static str,
    /// The version CiraCLI's handling of this CLI was checked against.
    pub tested_version: &'static str,
    pub capabilities: Vec<Capability>,
}

fn capabilities(id: &str) -> Vec<Capability> {
    // S supported, U unsupported, ? not verified. Same order as FEATURES.
    let marks = match id {
        "claude_code" => "SSSUSUSSSS",
        "agy" => "SSSUSUSSSS",
        "gemini_cli" | "codex" | "opencode" => "??SUSUSU?U",
        _ if id.starts_with("api:") => "SUUUSUSSSS",
        _ => "SUSUSU??UU",
    };
    FEATURES
        .iter()
        .zip(marks.chars())
        .map(|(name, mark)| Capability {
            name,
            state: match mark {
                'S' => "supported",
                'U' => "unsupported",
                _ => "unknown",
            },
        })
        .collect()
}

fn home() -> Option<PathBuf> {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from)
}

/// Looks only for the presence of a sign-in, never at what it holds.
fn auth(id: &str) -> &'static str {
    let (files, variable): (&[&str], &str) = match id {
        "claude_code" => (&[".claude/.credentials.json"], "ANTHROPIC_API_KEY"),
        "codex" => (&[".codex/auth.json"], "OPENAI_API_KEY"),
        "gemini_cli" => (&[".gemini/oauth_creds.json"], "GEMINI_API_KEY"),
        "opencode" => (&[".local/share/opencode/auth.json"], ""),
        _ => return "unknown",
    };
    let has_file = home().is_some_and(|h| files.iter().any(|f| h.join(f).is_file()));
    let has_variable = !variable.is_empty() && std::env::var_os(variable).is_some();
    if has_file || has_variable { "signed_in" } else { "unknown" }
}

/// The first line of `<binary> --version`, or empty if it does not answer in time.
pub fn version(binary: &str) -> String {
    let mut cmd = Command::new(binary);
    cmd.arg("--version")
        .env_remove("CLAUDECODE")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let Ok(mut child) = cmd.spawn() else { return String::new() };
    let deadline = Instant::now() + Duration::from_secs(10);
    while matches!(child.try_wait(), Ok(None)) {
        if Instant::now() > deadline {
            let _ = child.kill();
            return String::new();
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let Ok(out) = child.wait_with_output() else { return String::new() };
    let text = String::from_utf8_lossy(&out.stdout);
    text.lines().next().unwrap_or_default().trim().chars().take(60).collect()
}

fn describe(status: ProviderStatus) -> ProviderInfo {
    let tested_version = match status.id.as_str() {
        "claude_code" => "2.1.346",
        "agy" => "1.5.30",
        _ => "",
    };
    ProviderInfo {
        version: status.path.as_deref().map(version).unwrap_or_default(),
        auth: auth(&status.id),
        tested_version,
        capabilities: capabilities(&status.id),
        id: status.id,
    }
}

/// Slower than listing providers, as each CLI is asked for its version.
#[tauri::command]
pub async fn provider_info(db: State<'_, Db>) -> AppResult<Vec<ProviderInfo>> {
    let extra = {
        let conn = db.0.lock().unwrap();
        let mut extra = super::api::statuses(&conn);
        extra.extend(super::custom::statuses(&conn));
        extra
    };
    tauri::async_runtime::spawn_blocking(move || {
        let mut all = discovery::cached_or_detect();
        all.extend(extra);
        all.into_iter().filter(|p| p.installed).map(describe).collect()
    })
    .await
    .map_err(|e| AppError::Internal(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_provider_gets_every_feature() {
        for id in ["claude_code", "agy", "codex", "api:x", "cli:y"] {
            assert_eq!(capabilities(id).len(), FEATURES.len(), "{id}");
        }
    }
}
