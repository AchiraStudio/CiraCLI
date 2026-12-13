use super::discovery::{self, ProviderStatus, QuotaUsageItem};
use crate::app::errors::{AppError, AppResult};
use crate::conversations::service as conv_service;
use crate::conversations::service::ChatMessage;
use crate::database::Db;
use crate::mcp::{service as mcp_service, sync as mcp_sync};
use crate::projects::service as proj_service;
use serde::Serialize;
use serde_json::Value;
use std::collections::{BTreeSet, HashMap};
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};
use tauri::{AppHandle, Emitter, Manager, State};

#[derive(Default)]
pub struct ActiveRuns {
    runs: Mutex<HashMap<String, Arc<RunHandle>>>,
}

struct RunHandle {
    pid: Mutex<Option<u32>>,
    cancelled: AtomicBool,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct AgentChunkEvent<'a> {
    conversation_id: &'a str,
    chunk: &'a str,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PromptTurnResult {
    pub user_message: ChatMessage,
    pub assistant_message: ChatMessage,
    pub detected_files: Vec<String>,
    pub cancelled: bool,
}

#[tauri::command]
pub async fn provider_detect() -> AppResult<Vec<ProviderStatus>> {
    tauri::async_runtime::spawn_blocking(discovery::detect_all)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))
}

#[tauri::command]
pub async fn provider_usage() -> AppResult<Vec<QuotaUsageItem>> {
    tauri::async_runtime::spawn_blocking(discovery::fetch_agy_usage)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))
}

#[tauri::command]
pub async fn agent_run_cancel(runs: State<'_, ActiveRuns>, conversation_id: String) -> AppResult<bool> {
    let handle = runs.runs.lock().unwrap().get(&conversation_id).cloned();
    let Some(h) = handle else { return Ok(false) };
    h.cancelled.store(true, Ordering::SeqCst);
    if let Some(pid) = *h.pid.lock().unwrap() {
        kill_pid_tree(pid);
    }
    Ok(true)
}

fn kill_pid_tree(pid: u32) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .creation_flags(0x0800_0000)
            .output();
    }
    #[cfg(not(windows))]
    {
        let _ = Command::new("kill").args(["-TERM", &pid.to_string()]).output();
    }
}

fn git_changed_set(cwd: &Path) -> BTreeSet<String> {
    let mut cmd = Command::new("git");
    cmd.args(["status", "--porcelain"]).current_dir(cwd);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let Ok(out) = cmd.output() else { return BTreeSet::new() };
    if !out.status.success() {
        return BTreeSet::new();
    }
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|line| {
            let trimmed = line.get(3..)?.trim();
            if trimmed.is_empty() { None } else { Some(trimmed.trim_matches('"').to_string()) }
        })
        .collect()
}

fn parse_claude_json(raw: &str) -> Option<(String, i64, i64, f64)> {
    let val: Value = serde_json::from_str(raw.trim()).ok()?;
    let text = val.get("result")?.as_str()?.to_string();
    let usage = val.get("usage");
    let inp = usage
        .and_then(|u| u.get("input_tokens"))
        .and_then(|v| v.as_i64())
        .unwrap_or(0);
    let outp = usage
        .and_then(|u| u.get("output_tokens"))
        .and_then(|v| v.as_i64())
        .unwrap_or(0);
    let cost = val.get("total_cost_usd").and_then(|v| v.as_f64()).unwrap_or(0.0);
    Some((text, inp, outp, cost))
}

#[tauri::command]
pub async fn agent_send_prompt(
    app: AppHandle,
    db: State<'_, Db>,
    runs: State<'_, ActiveRuns>,
    conversation_id: String,
    prompt: String,
    provider: String,
    model: String,
    execution_mode: Option<String>,
) -> AppResult<PromptTurnResult> {
    let clean = prompt.trim().to_string();
    if clean.is_empty() {
        return Err(AppError::Invalid("prompt cannot be empty".into()));
    }

    let mode = execution_mode.unwrap_or_else(|| "chat".into());

    let (project_id, project_root, instructions, is_git, history) = {
        let conn = db.0.lock().unwrap();
        let detail = conv_service::get_detail(&conn, &conversation_id)?;
        let conv = detail.conversation;
        let history = detail.messages;
        let _ = conv_service::update(
            &conn,
            &conversation_id,
            conv_service::ConversationPatch {
                provider: Some(provider.clone()),
                model: Some(model.clone()),
                mode: Some(mode.clone()),
                ..Default::default()
            },
        )?;
        match conv.project_id {
            Some(pid) => {
                let p = proj_service::get(&conn, &pid)?;
                (Some(pid), Some(p.root), p.instructions, p.is_git, history)
            }
            None => (None, None, String::new(), false, history),
        }
    };

    let user_msg = {
        let conn = db.0.lock().unwrap();
        conv_service::add_message(
            &conn,
            &conversation_id,
            "user",
            &clean,
            &provider,
            &model,
            conv_service::estimate_tokens(&clean),
            0,
            0.0,
        )?
    };

    let app_dir = app
        .path()
        .app_data_dir()
        .map_err(|e| AppError::Internal(e.to_string()))?;
    {
        let conn = db.0.lock().unwrap();
        let servers = mcp_service::list(&conn)?;
        let _ = mcp_sync::write_launch_configs(&app_dir, &servers);
    }

    let providers = tauri::async_runtime::spawn_blocking(discovery::detect_all)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;
    let status = providers.into_iter().find(|p| p.id == provider);

    let run_handle = Arc::new(RunHandle {
        pid: Mutex::new(None),
        cancelled: AtomicBool::new(false),
    });
    runs.runs
        .lock()
        .unwrap()
        .insert(conversation_id.clone(), run_handle.clone());

    let (reply_text, in_tok, out_tok, cost_usd, new_files, was_cancelled) = match status {
        Some(p) if p.installed => {
            let bin = p.path.unwrap_or(p.binary);
            let mcp_cfg_path = app_dir.join("mcp_configs/claude-mcp.json");
            // npm installs some CLIs as .cmd shims, which reject newlines in
            // arguments and cap the command line near 8k characters.
            let lower = bin.to_ascii_lowercase();
            let is_batch = lower.ends_with(".cmd") || lower.ends_with(".bat");
            let (line_limit, history_cap): (usize, usize) = if is_batch { (7_000, 4_000) } else { (28_000, 16_000) };
            let fixed = clean.chars().count() + instructions.chars().count();
            let budget = history_cap.min(line_limit.saturating_sub(fixed));
            let mut prompt_with_ctx = conv_service::compose_prompt(&instructions, &history, &clean, budget);
            if is_batch {
                prompt_with_ctx = prompt_with_ctx.replace("\r\n", " ").replace(['\r', '\n'], " ");
            }

            // A general chat gets its own empty folder so the agent never
            // inherits this app's working directory.
            let cwd = match project_root.as_deref() {
                Some(root) => root.to_string(),
                None => {
                    let dir = app_dir.join("general");
                    std::fs::create_dir_all(&dir)?;
                    dir.to_string_lossy().to_string()
                }
            };
            let cwd_opt = Some(cwd);
            let prov_id = provider.clone();
            let model_name = model.clone();
            let exec_mode = mode.clone();
            let conv_id = conversation_id.clone();
            let app_clone = app.clone();
            let rh = run_handle.clone();

            tauri::async_runtime::spawn_blocking(move || {
                let before = if is_git {
                    cwd_opt
                        .as_deref()
                        .map(|r| git_changed_set(Path::new(r)))
                        .unwrap_or_default()
                } else {
                    BTreeSet::new()
                };

                let mut cmd = Command::new(&bin);
                if let Some(ref cwd) = cwd_opt {
                    cmd.current_dir(cwd);
                }
                #[cfg(windows)]
                {
                    use std::os::windows::process::CommandExt;
                    cmd.creation_flags(0x0800_0000);
                }
                cmd.stdout(Stdio::piped()).stderr(Stdio::piped());

                let mut json_mode = false;
                match prov_id.as_str() {
                    "agy" => {
                        cmd.args(["-p", &prompt_with_ctx, "--output-format", "text"]);
                        if !model_name.is_empty() {
                            cmd.args(["--model", &model_name]);
                        }
                        let agy_mode = match exec_mode.as_str() {
                            "plan" => "plan",
                            "auto" => "auto",
                            _ => "accept-edits",
                        };
                        cmd.args(["--mode", agy_mode]);
                    }
                    "claude_code" => {
                        json_mode = true;
                        cmd.args(["-p", &prompt_with_ctx, "--output-format", "json"]);
                        if !model_name.is_empty() && model_name != "auto" {
                            cmd.args(["--model", &model_name]);
                        }
                        if exec_mode == "plan" {
                            cmd.args(["--permission-mode", "plan"]);
                        }
                        if mcp_cfg_path.exists() {
                            cmd.args(["--mcp-config", &mcp_cfg_path.to_string_lossy()]);
                        }
                    }
                    "gemini_cli" => {
                        cmd.args(["-p", &prompt_with_ctx]);
                        if !model_name.is_empty() {
                            cmd.args(["-m", &model_name]);
                        }
                    }
                    "codex" => {
                        cmd.args(["exec", &prompt_with_ctx]);
                    }
                    "opencode" => {
                        cmd.args(["run", &prompt_with_ctx]);
                    }
                    _ => {}
                }

                let mut child = match cmd.spawn() {
                    Ok(c) => c,
                    Err(e) => {
                        return (
                            format!("Failed to launch `{prov_id}`: {e}"),
                            conv_service::estimate_tokens(&clean),
                            0,
                            0.0,
                            Vec::new(),
                            false,
                        );
                    }
                };
                *rh.pid.lock().unwrap() = Some(child.id());

                let stdout = child.stdout.take();
                let stderr = child.stderr.take();

                let err_handle = std::thread::spawn(move || {
                    let mut err_buf = String::new();
                    if let Some(se) = stderr {
                        let reader = BufReader::new(se);
                        for line in reader.lines().map_while(Result::ok) {
                            err_buf.push_str(&line);
                            err_buf.push('\n');
                        }
                    }
                    err_buf
                });

                let mut out_buf = String::new();
                if let Some(so) = stdout {
                    let reader = BufReader::new(so);
                    for line in reader.lines().map_while(Result::ok) {
                        out_buf.push_str(&line);
                        out_buf.push('\n');
                        if !json_mode {
                            let _ = app_clone.emit(
                                "agent:chunk",
                                AgentChunkEvent {
                                    conversation_id: &conv_id,
                                    chunk: &format!("{line}\n"),
                                },
                            );
                        }
                    }
                }

                let exit_status = child.wait();
                let err_buf = err_handle.join().unwrap_or_default();
                let cancelled = rh.cancelled.load(Ordering::SeqCst);

                let after = if is_git {
                    cwd_opt
                        .as_deref()
                        .map(|r| git_changed_set(Path::new(r)))
                        .unwrap_or_default()
                } else {
                    BTreeSet::new()
                };
                let diff_files: Vec<String> = after.difference(&before).cloned().collect();

                if cancelled {
                    let partial = out_buf.trim();
                    let text = if partial.is_empty() || json_mode {
                        "Run cancelled by user.".to_string()
                    } else {
                        format!("{partial}\n\n[Run cancelled by user]")
                    };
                    let it = conv_service::estimate_tokens(&prompt_with_ctx);
                    let ot = conv_service::estimate_tokens(&text);
                    return (text, it, ot, 0.0, diff_files, true);
                }

                match exit_status {
                    Ok(st) if st.success() => {
                        if prov_id == "claude_code" {
                            if let Some((txt, it, ot, c)) = parse_claude_json(&out_buf) {
                                return (txt, it, ot, c, diff_files, false);
                            }
                        }
                        let txt = if out_buf.trim().is_empty() {
                            err_buf.trim().to_string()
                        } else {
                            out_buf.trim().to_string()
                        };
                        let it = conv_service::estimate_tokens(&prompt_with_ctx);
                        let ot = conv_service::estimate_tokens(&txt);
                        (txt, it, ot, 0.0, diff_files, false)
                    }
                    Ok(st) => {
                        let detail = if !err_buf.trim().is_empty() {
                            err_buf.trim()
                        } else {
                            out_buf.trim()
                        };
                        (
                            format!(
                                "`{prov_id}` exited with code {:?}.\n\n```\n{}\n```",
                                st.code(),
                                detail
                            ),
                            conv_service::estimate_tokens(&clean),
                            0,
                            0.0,
                            diff_files,
                            false,
                        )
                    }
                    Err(e) => (
                        format!("Error waiting for `{prov_id}`: {e}"),
                        conv_service::estimate_tokens(&clean),
                        0,
                        0.0,
                        diff_files,
                        false,
                    ),
                }
            })
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?
        }
        _ => (
            format!(
                "`{provider}` CLI was not found on PATH. Choose an installed CLI in the model selector or install `{provider}`."
            ),
            conv_service::estimate_tokens(&clean),
            0,
            0.0,
            Vec::new(),
            false,
        ),
    };

    runs.runs.lock().unwrap().remove(&conversation_id);

    let assistant_msg = {
        let conn = db.0.lock().unwrap();
        for f in &new_files {
            let size = project_root
                .as_deref()
                .and_then(|r| std::fs::metadata(Path::new(r).join(f)).ok())
                .map(|m| m.len() as i64)
                .unwrap_or(0);
            let _ = conv_service::track_file(
                &conn,
                &conversation_id,
                project_id.as_deref(),
                f,
                "modified",
                size,
            );
        }
        conv_service::add_message(
            &conn,
            &conversation_id,
            "assistant",
            &reply_text,
            &provider,
            &model,
            in_tok,
            out_tok,
            cost_usd,
        )?
    };

    Ok(PromptTurnResult {
        user_message: user_msg,
        assistant_message: assistant_msg,
        detected_files: new_files,
        cancelled: was_cancelled,
    })
}
