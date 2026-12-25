use super::api;
use super::discovery::{self, ProviderStatus, QuotaUsageItem};
use super::context;
use super::custom;
use super::slots::{self, Slots};
use super::timeline::{Part, Step};
use super::usage::{Source, Tokens, Usage};
use crate::app::redact::redact;
use crate::settings;
use super::run::{self, RunInput, StreamEvent, StreamState};
use super::runs_repo::{self, AgentRun};
use crate::app::errors::{AppError, AppResult};
use crate::attachments;
use crate::attachments::service::Attachment;
use crate::conversations::compact;
use crate::conversations::service as conv_service;
use crate::conversations::service::ChatMessage;
use crate::database::Db;
use crate::graph::commands as graph;
use crate::mcp::secrets as mcp_secrets;
use crate::mcp::{service as mcp_service, sync as mcp_sync};
use crate::projects::service as proj_service;
use crate::skills::{service as skill_service, sync as skill_sync};
use serde::Serialize;
use std::collections::{BTreeSet, HashMap};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc::RecvTimeoutError,
    Arc, Mutex,
};
use std::time::{Duration, Instant, SystemTime};
use tauri::{AppHandle, Emitter, Manager, State};

#[derive(Default)]
pub struct ActiveRuns {
    runs: Mutex<HashMap<String, Arc<RunHandle>>>,
    slots: Arc<Slots>,
}

impl ActiveRuns {
    /// How many agents are working right now.
    pub fn count(&self) -> usize {
        self.runs.lock().unwrap().len()
    }

    /// Stops every agent, so none keeps working after the app has gone.
    pub fn stop_all(&self) -> usize {
        let runs = self.runs.lock().unwrap();
        for handle in runs.values() {
            handle.cancelled.store(true, Ordering::SeqCst);
            if let Some(pid) = *handle.pid.lock().unwrap() {
                kill_pid_tree(pid);
            }
        }
        runs.len()
    }

    pub fn cancel_one(&self, conversation_id: &str) -> bool {
        let handle = self.runs.lock().unwrap().get(conversation_id).cloned();
        let Some(h) = handle else { return false };
        h.cancelled.store(true, Ordering::SeqCst);
        if let Some(pid) = *h.pid.lock().unwrap() {
            kill_pid_tree(pid);
        }
        true
    }

}

/// Takes the run off the active list however the request ends.
struct RunEntry<'a> {
    runs: &'a ActiveRuns,
    id: String,
}

impl Drop for RunEntry<'_> {
    fn drop(&mut self) {
        if let Ok(mut runs) = self.runs.runs.lock() {
            runs.remove(&self.id);
        }
    }
}

#[tauri::command]
pub async fn agent_run_cancel_all(runs: State<'_, ActiveRuns>) -> AppResult<usize> {
    Ok(runs.stop_all())
}

fn save_partial(app: &AppHandle, run_id: &str, parts: &[Part]) {
    if let Ok(conn) = app.state::<Db>().0.lock() {
        runs_repo::set_partial(&conn, run_id, parts);
    }
}

/// Refusals for the paths a project excludes, in Claude Code's rule syntax.
fn exclusion_rules(excluded: &[String]) -> Vec<String> {
    let mut rules = Vec::new();
    for entry in excluded {
        let entry = entry.trim().replace('\\', "/");
        let entry = entry.trim_end_matches('/');
        if entry.is_empty() {
            continue;
        }
        let patterns = if let Some(suffix) = entry.strip_prefix('*') {
            vec![format!("./**/*{suffix}")]
        } else {
            vec![format!("./{entry}"), format!("./{entry}/**")]
        };
        for pattern in patterns {
            rules.push(format!("Read({pattern})"));
            rules.push(format!("Edit({pattern})"));
        }
    }
    rules
}

/// Files that changed during a run although no step claims them. Commands and
/// unknown tools can change anything, so nothing is said when there were any.
fn outside_edits(parts: &[Part], changed: &[String]) -> Option<Step> {
    let mut claimed = Vec::new();
    for part in parts {
        if let Part::Step(step) = part {
            match step.kind.as_str() {
                "edit" | "create" => claimed.push(step.path.replace('\\', "/").to_lowercase()),
                "read" | "search" | "web" | "thinking" => {}
                _ => return None,
            }
        }
    }
    let others: Vec<&str> = changed
        .iter()
        .filter(|file| {
            let file = file.replace('\\', "/").to_lowercase();
            !claimed.iter().any(|c| c.ends_with(&file))
        })
        .map(String::as_str)
        .collect();
    (!others.is_empty()).then(|| Step {
        id: "outside".into(),
        tool: "Outside edits".into(),
        kind: "other".into(),
        title: format!("{} file(s) also changed during this run, outside the agent's edits", others.len()),
        detail: others.join("\n"),
        done: true,
        ..Default::default()
    })
}

struct RunHandle {
    pid: Mutex<Option<u32>>,
    cancelled: AtomicBool,
    timed_out: AtomicBool,
    live: Mutex<LiveSnapshot>,
}

/// What a run has shown so far, for a window that was reloaded part way. It is
/// updated under the same lock the matching events are sent under, so the two
/// cannot disagree.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveSnapshot {
    parts: Vec<Part>,
    attachments: Vec<Attachment>,
    usage: Option<Usage>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct AgentChunkEvent<'a> {
    conversation_id: &'a str,
    chunk: &'a str,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct AgentActivityEvent<'a> {
    conversation_id: &'a str,
    step: &'a Step,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct AgentMediaEvent<'a> {
    conversation_id: &'a str,
    attachment: &'a Attachment,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PromptTurnResult {
    pub user_message: ChatMessage,
    pub assistant_message: ChatMessage,
    pub detected_files: Vec<String>,
    pub cancelled: bool,
}

/// `refresh` re-runs CLI detection; otherwise the cached result is returned at once.
#[tauri::command]
pub async fn provider_detect(db: State<'_, Db>, refresh: Option<bool>) -> AppResult<Vec<ProviderStatus>> {
    let detect = if refresh.unwrap_or(false) { discovery::detect_all } else { discovery::cached_or_detect };
    let mut list = tauri::async_runtime::spawn_blocking(detect)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;
    {
        let conn = db.0.lock().unwrap();
        list.extend(api::statuses(&conn));
        list.extend(custom::statuses(&conn));
    }
    Ok(list)
}

#[tauri::command]
pub async fn provider_usage() -> AppResult<Vec<QuotaUsageItem>> {
    tauri::async_runtime::spawn_blocking(discovery::fetch_all_usage)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))
}

#[tauri::command]
pub async fn agent_run_list(
    db: State<'_, Db>,
    project_id: Option<String>,
    limit: Option<usize>,
) -> AppResult<Vec<AgentRun>> {
    runs_repo::list(&db.0.lock().unwrap(), project_id.as_deref(), limit.unwrap_or(25))
}

/// `None` once the run is over.
#[tauri::command]
pub async fn agent_run_live(
    runs: State<'_, ActiveRuns>,
    conversation_id: String,
) -> AppResult<Option<LiveSnapshot>> {
    let handle = runs.runs.lock().unwrap().get(&conversation_id).cloned();
    Ok(handle.map(|h| h.live.lock().unwrap().clone()))
}

#[tauri::command]
pub async fn agent_run_cancel(runs: State<'_, ActiveRuns>, conversation_id: String) -> AppResult<bool> {
    Ok(runs.cancel_one(&conversation_id))
}

pub(crate) fn kill_pid_tree(pid: u32) {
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
    let Ok(out) = crate::projects::service::git_status_command(cwd).output() else { return BTreeSet::new() };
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

fn agy_brain_dir(conversation_id: &str) -> Option<PathBuf> {
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)?;
    let dir = home.join(".gemini").join("antigravity-cli").join("brain").join(conversation_id);
    dir.is_dir().then_some(dir)
}

/// What the CLI said about its session and how full it is.
#[derive(Default)]
struct Measured {
    session_id: String,
    context_tokens: i64,
    context_window: i64,
    /// Input tokens read from cache, and whether the provider reported any usage.
    cached_tokens: i64,
    usage_reported: bool,
}

/// Whether a CLI can still continue a session; its files may have been cleared.
fn session_exists(provider: &str, id: &str) -> bool {
    match provider {
        "agy" => agy_brain_dir(id).is_some(),
        "claude_code" => {
            let root = std::env::var_os("CLAUDE_CONFIG_DIR").map(PathBuf::from).or_else(|| {
                let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))?;
                Some(PathBuf::from(home).join(".claude"))
            });
            let file = format!("{id}.jsonl");
            root.and_then(|r| std::fs::read_dir(r.join("projects")).ok())
                .is_some_and(|dirs| dirs.flatten().any(|d| d.path().join(&file).is_file()))
        }
        _ => false,
    }
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct AgentContextEvent<'a> {
    conversation_id: &'a str,
    tokens: i64,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct AgentUsageEvent<'a> {
    conversation_id: &'a str,
    usage: &'a Usage,
}

/// Stands in until the provider reports, and for providers that never do. An
/// `input` of 0 means unknown: a resumed session holds more than the new message.
fn estimated_usage(input: i64, reply: &str) -> Usage {
    Usage {
        tokens: Tokens { input, output: conv_service::estimate_tokens(reply), ..Default::default() },
        cost_usd: None,
        source: Source::Estimated,
    }
}

struct RunOutcome {
    reply_text: String,
    in_tok: i64,
    out_tok: i64,
    cost_usd: f64,
    new_files: Vec<String>,
    attachments: Vec<Attachment>,
    was_cancelled: bool,
    /// Text and tool steps in order; empty when the reply is text alone.
    parts: Vec<Part>,
}

/// What a summarizing call needs, independent of the turn being run.
struct CompactJob {
    /// Argument template when the provider is a custom CLI.
    custom_args: Vec<String>,
    provider: String,
    model: String,
    bin: String,
    dir: PathBuf,
    attachments_root: PathBuf,
}

impl CompactJob {
    /// Returns the new summary and the last message it covers, or `None` when
    /// there is nothing old enough to fold away.
    async fn run(
        self,
        history: &[ChatMessage],
        summary: &str,
        summary_upto: &str,
        limit: i64,
        keep: usize,
        handle: Option<Arc<RunHandle>>,
    ) -> AppResult<Option<(String, String)>> {
        let live = compact::live(history, summary_upto);
        let cut = compact::split_at(live, limit, keep);
        if cut == 0 {
            return Ok(None);
        }
        let older = live[..cut].to_vec();
        let previous = summary.to_string();
        let upto = older[cut - 1].id.clone();
        tauri::async_runtime::spawn_blocking(move || {
            std::fs::create_dir_all(&self.dir)?;
            let max_chars = if self.provider == "opencode" { 5_000 } else { 300_000 };
            // Read-only where the CLI offers it; `claude` and `agy` would turn a
            // plan-mode request into a plan, so they run normally in an empty folder.
            let mode = if matches!(self.provider.as_str(), "claude_code" | "agy") { "chat" } else { "plan" };
            let mut next = previous.clone();
            for chunk in compact::chunks(&older, max_chars) {
                if handle.as_ref().is_some_and(|h| h.cancelled.load(Ordering::SeqCst)) {
                    return Ok(None);
                }
                let request = compact::summary_request(&next, &chunk);
                let reply = run::run_once(
                    &RunInput {
                        provider: &self.provider,
                        bin: &self.bin,
                        model: &self.model,
                        mode,
                        prompt: &request,
                        attachments: &[],
                        attachments_root: &self.attachments_root,
                        extra_add_dirs: &[],
                        allowed_mcp_servers: &[],
                        allowed_tools: &[],
                        denied_tools: &[],
                        env: &[],
                        mcp_cfg_path: Path::new(""),
                        cwd: &self.dir,
                        resume: "",
                        plugin_dir: None,
                        custom_args: &self.custom_args,
                    },
                    |pid| {
                        if let Some(h) = &handle {
                            *h.pid.lock().unwrap() = Some(pid);
                        }
                    },
                );
                match reply {
                    Some(text) => next = text,
                    None => return Ok(Some((compact::fallback_summary(&previous, &older), upto))),
                }
            }
            Ok::<_, AppError>(Some((next, upto)))
        })
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
    }
}

/// Compacts a chat now, keeping only the last exchange verbatim.
#[tauri::command]
pub async fn conversation_compact(
    app: AppHandle,
    db: State<'_, Db>,
    runs: State<'_, ActiveRuns>,
    conversation_id: String,
    provider: String,
    model: String,
) -> AppResult<bool> {
    if runs.runs.lock().unwrap().contains_key(&conversation_id) {
        return Err(AppError::Invalid("wait for the current run to finish before compacting".into()));
    }
    let detail = conv_service::get_detail(&db.0.lock().unwrap(), &conversation_id)?;
    let mut providers = tauri::async_runtime::spawn_blocking(discovery::cached_or_detect)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;
    let custom_args = {
        let conn = db.0.lock().unwrap();
        providers.extend(custom::statuses(&conn));
        custom::find(&conn, &provider).map(|c| c.args).unwrap_or_default()
    };
    let Some(status) = providers.into_iter().find(|p| p.id == provider && p.installed) else {
        return Err(AppError::Invalid(format!("`{provider}` is not installed")));
    };
    let app_dir = app.path().app_data_dir().map_err(|e| AppError::Internal(e.to_string()))?;
    let job = CompactJob {
        custom_args,
        provider,
        model,
        bin: status.path.unwrap_or(status.binary),
        dir: app_dir.join("general"),
        attachments_root: attachments::commands::root(&app)?,
    };
    let conv = detail.conversation;
    let done = job.run(&detail.messages, &conv.summary, &conv.summary_upto, 0, 2, None).await?;
    match done {
        Some((summary, upto)) => {
            conv_service::set_summary(&db.0.lock().unwrap(), &conversation_id, &summary, &upto)?;
            Ok(true)
        }
        None => Ok(false),
    }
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
    attachments_list: Option<Vec<Attachment>>,
    compact_at: Option<i64>,
) -> AppResult<PromptTurnResult> {
    execute_prompt(
        app,
        &db,
        &runs,
        conversation_id,
        prompt,
        provider,
        model,
        execution_mode,
        attachments_list,
        compact_at,
    )
    .await
}

pub async fn execute_prompt(
    app: AppHandle,
    db: &Db,
    runs: &ActiveRuns,
    conversation_id: String,
    prompt: String,
    provider: String,
    model: String,
    execution_mode: Option<String>,
    attachments_list: Option<Vec<Attachment>>,
    compact_at: Option<i64>,
) -> AppResult<PromptTurnResult> {
    let clean = prompt.trim().to_string();
    let user_attachments = attachments_list.unwrap_or_default();
    if clean.is_empty() && user_attachments.is_empty() {
        return Err(AppError::Invalid("prompt cannot be empty".into()));
    }

    let mode = execution_mode.unwrap_or_else(|| "chat".into());

    if runs.runs.lock().unwrap().contains_key(&conversation_id) {
        return Err(AppError::Invalid("this conversation already has an active run".into()));
    }

    let (role, workdir): (String, String);
    let (project_id, project_root, instructions, is_git, history, knowledge_items, mut summary, mut summary_upto) = {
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
        let (summary, upto) = (conv.summary, conv.summary_upto);
        (role, workdir) = (conv.role, conv.workdir);
        match conv.project_id {
            Some(pid) => {
                let p = proj_service::get(&conn, &pid)?;
                let knowledge = proj_service::knowledge_list(&conn, &pid).unwrap_or_default();
                (Some(pid), Some(p.root), p.instructions, p.is_git, history, knowledge, summary, upto)
            }
            None => (None, None, String::new(), false, history, Vec::new(), summary, upto),
        }
    };

    let mut user_msg = {
        let conn = db.0.lock().unwrap();
        let display = if clean.is_empty() {
            user_attachments
                .iter()
                .map(|a| a.name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        } else {
            clean.clone()
        };
        let msg = conv_service::add_message(
            &conn,
            &conversation_id,
            "user",
            &display,
            &provider,
            &model,
            conv_service::estimate_tokens(&display),
            0,
            0.0,
        )?;
        if !user_attachments.is_empty() {
            conv_service::set_attachments(&conn, &msg.id, &user_attachments)?;
        }
        msg
    };
    user_msg.attachments = user_attachments.clone();

    let run_record = {
        let conn = db.0.lock().unwrap();
        runs_repo::create(
            &conn,
            &conversation_id,
            project_id.as_deref(),
            &provider,
            &model,
            &mode,
            &user_msg.content,
        )?
    };
    let _ = app.emit("agent:run-updated", &run_record);

    let app_dir = app
        .path()
        .app_data_dir()
        .map_err(|e| AppError::Internal(e.to_string()))?;
    let attachments_root = attachments::commands::root(&app)?;
    let secret_env;
    let (active_skills, custom_dirs, allowed_mcp_servers, claude_rules, app_settings, controls) = {
        let conn = db.0.lock().unwrap();
        let app_settings = settings::load(&conn);
        let controls = project_id.as_deref().map(|p| settings::project_context(&conn, p)).unwrap_or_default();
        let mut servers = mcp_service::list(&conn)?;
        for server in &mut servers {
            if controls.mcp_off.contains(&server.name) {
                server.enabled = false;
            }
        }
        let _ = mcp_sync::write_launch_configs(&app_dir, &servers, project_root.as_deref().map(Path::new));
        let allowed_mcp: Vec<String> = servers
            .iter()
            .filter(|s| s.enabled && s.targets.iter().any(|t| t == &provider))
            .filter(|s| !mcp_sync::is_account_connector(&s.name))
            .map(|s| s.name.clone())
            .collect();
        let skills = skill_service::active_for_run(&conn, project_id.as_deref(), &provider).unwrap_or_default();
        let dirs = skill_service::list_dirs(&conn, project_id.as_deref()).unwrap_or_default();
        let mut rules = mcp_sync::claude_tool_rules(&servers, &mode);
        rules.1.extend(app_settings.denied_rules.iter().cloned());
        rules.1.extend(exclusion_rules(&controls.excluded));
        secret_env = mcp_secrets::env_pairs(&servers);
        (skills, dirs, allowed_mcp, rules, app_settings, controls)
    };
    // One folder per agent and project: they are sent different sets.
    let skills_dir = app_dir
        .join("skill_plugins")
        .join(provider.replace(|c: char| !c.is_ascii_alphanumeric(), "-"))
        .join(project_id.as_deref().unwrap_or("general"));
    let own_skills: Vec<_> = active_skills
        .iter()
        .filter(|_| controls.layers.skills)
        .filter(|s| !skill_sync::is_native_skill(&provider, &s.source_path, project_root.as_deref()))
        .cloned()
        .collect();
    let managed_skills_dir = {
        let (dir, skills, app_root) = (skills_dir, own_skills.clone(), app_dir.clone());
        tauri::async_runtime::spawn_blocking(move || {
            skill_sync::write_skill_plugin(&dir, &skills, Some(&app_root)).map(|_| dir)
        })
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?
            .map_err(|e| tracing::warn!("could not write skills: {e}"))
            .ok()
    };
    let invoked_names = skill_sync::extract_invoked_skill_names(&clean);
    let invoked_custom = if invoked_names.is_empty() {
        Vec::new()
    } else {
        let root_opt = project_root.as_deref().map(PathBuf::from);
        let dirs_clone = custom_dirs.clone();
        let discovered = tauri::async_runtime::spawn_blocking(move || {
            skill_sync::discover_from_clis(root_opt.as_deref(), &dirs_clone)
        })
        .await
        .unwrap_or_default();
        discovered
            .into_iter()
            .filter(|d| invoked_names.iter().any(|n| n.eq_ignore_ascii_case(&d.name)))
            .collect()
    };
    let mut graph_dir = None;
    let code_map = project_id
        .as_deref()
        .filter(|_| controls.layers.code_map)
        .and_then(|pid| graph::for_run(&app, pid))
        .map(|(map, dir)| {
            graph_dir = Some(dir);
            map
        });
    let context_sections = context::sections(&context::Inputs {
        provider: &provider,
        role: &role,
        instructions: &instructions,
        knowledge: &knowledge_items,
        controls: &controls,
        project_root: project_root.as_deref(),
        code_map,
        skills: &active_skills,
        invoked_custom: &invoked_custom,
        invoked_names: &invoked_names,
        skills_dir: managed_skills_dir.as_deref(),
    });
    let instructions_sig = context::signature(&context_sections);
    let combined_instructions = context::join(&context_sections);

    let measured = Arc::new(Mutex::new(Measured::default()));
    let last_before = history.last().map(|m| m.id.clone()).unwrap_or_default();

    let providers = tauri::async_runtime::spawn_blocking(discovery::cached_or_detect)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;
    let (custom_status, custom_args) = {
        let conn = db.0.lock().unwrap();
        match custom::find(&conn, &provider) {
            Some(cli) => (custom::statuses(&conn).into_iter().find(|p| p.id == provider), cli.args),
            None => (None, Vec::new()),
        }
    };
    let status = providers.into_iter().chain(custom_status).find(|p| p.id == provider);

    let run_handle = Arc::new(RunHandle {
        pid: Mutex::new(None),
        cancelled: AtomicBool::new(false),
        timed_out: AtomicBool::new(false),
        live: Mutex::new(LiveSnapshot::default()),
    });
    runs.runs
        .lock()
        .unwrap()
        .insert(conversation_id.clone(), run_handle.clone());

    // A task with its own worktree works there; its files are not the project's.
    let isolated = !workdir.is_empty() && Path::new(&workdir).is_dir();
    let project_root = if isolated { Some(workdir.clone()) } else { project_root };

    let endpoint = if provider.starts_with(api::PREFIX) {
        Some(api::endpoint_for(&db.0.lock().unwrap(), &provider))
    } else {
        None
    };

    let entry = RunEntry { runs, id: conversation_id.clone() };
    // Only one run that may change files works in a folder at a time.
    let writes = mode != "plan" && endpoint.is_none() && project_root.is_some();
    let folder = project_root.as_deref().filter(|_| writes).map(slots::folder_key);
    let limit = app_settings.max_parallel_runs as usize;
    let slot = match runs.slots.try_acquire(folder.as_deref(), limit) {
        Some(slot) => Some(slot),
        None => {
            if let Ok(run) = runs_repo::set_status(&db.0.lock().unwrap(), &run_record.id, "queued") {
                let _ = app.emit("agent:run-updated", &run);
            }
            let (slots, handle) = (runs.slots.clone(), run_handle.clone());
            let slot = tauri::async_runtime::spawn_blocking(move || {
                slots.acquire(folder.as_deref(), limit, &handle.cancelled)
            })
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?;
            if let Ok(run) = runs_repo::set_status(&db.0.lock().unwrap(), &run_record.id, "running") {
                let _ = app.emit("agent:run-updated", &run);
            }
            slot
        }
    };

    if writes
        && is_git
        && !isolated
        && app_settings.checkpoint_before_run
        && !run_handle.cancelled.load(Ordering::SeqCst)
        && let Some(root) = project_root.clone()
    {
        let label = format!("Before run {}", &run_record.id[..8]);
        let saved = tauri::async_runtime::spawn_blocking(move || {
            proj_service::git_checkpoint_create(Path::new(&root), &label)
        })
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;
        if let Ok(checkpoint) = saved {
            settings::log(
                &db.0.lock().unwrap(),
                project_id.as_deref(),
                Some(&conversation_id),
                "checkpoint",
                &format!("Checkpoint {} saved before a run", checkpoint.commit),
            );
        }
    }

    let run_limit = Duration::from_secs(u64::from(app_settings.run_timeout_minutes) * 60);
    let limit_note = format!("[Stopped after {} minutes, the limit set in Settings]", app_settings.run_timeout_minutes);

    let mut outcome = match status.filter(|_| endpoint.is_none()) {
        _ if run_handle.cancelled.load(Ordering::SeqCst) => RunOutcome {
            reply_text: "Run cancelled by user.".into(),
            in_tok: 0,
            out_tok: 0,
            cost_usd: 0.0,
            new_files: Vec::new(),
            attachments: Vec::new(),
            was_cancelled: true,
            parts: Vec::new(),
        },
        Some(p) if p.installed => {
            let bin = p.path.unwrap_or(p.binary);
            let mcp_cfg_path = app_dir.join("mcp_configs/claude-mcp.json");
            let prompt_body = run::attach_prompt_note(&clean, &user_attachments);
            // Only OpenCode still takes the prompt as an argument, which Windows limits.
            let uses_cli_arg = provider == "opencode";
            let line_limit: usize = if uses_cli_arg && run::is_batch_shim(&bin) { 6_000 } else { 18_000 };

            if !history.iter().any(|m| m.id == summary_upto) {
                summary.clear();
                summary_upto.clear();
            }
            let limit = compact::threshold(compact_at, &model);
            let fixed_tokens = conv_service::estimate_tokens(&combined_instructions)
                + conv_service::estimate_tokens(&prompt_body);
            let measured_due =
                compact::is_due(conv_service::session(&db.0.lock().unwrap(), &conversation_id).context_tokens, limit);
            if measured_due
                || compact::is_due(fixed_tokens + compact::tokens_of(&summary, compact::live(&history, &summary_upto)), limit)
            {
                let mut compacting = Step {
                    id: "compact".into(),
                    tool: "Compacting".into(),
                    kind: "other".into(),
                    title: "Compacting earlier messages to save context".into(),
                    ..Default::default()
                };
                {
                    let mut live = run_handle.live.lock().unwrap();
                    live.parts = vec![Part::Step(compacting.clone())];
                    let _ = app.emit(
                        "agent:activity",
                        AgentActivityEvent { conversation_id: &conversation_id, step: &compacting },
                    );
                }
                let job = CompactJob {
                    custom_args: custom_args.clone(),
                    provider: provider.clone(),
                    model: model.clone(),
                    bin: bin.clone(),
                    dir: app_dir.join("general"),
                    attachments_root: attachments_root.clone(),
                };
                if let Some((next, upto)) =
                    job.run(&history, &summary, &summary_upto, if measured_due { 0 } else { limit }, compact::default_keep(), Some(run_handle.clone())).await?
                {
                    conv_service::set_summary(&db.0.lock().unwrap(), &conversation_id, &next, &upto)?;
                    (summary, summary_upto) = (next, upto);
                }
                compacting.done = true;
                run_handle.live.lock().unwrap().parts = vec![Part::Step(compacting.clone())];
                let _ = app.emit(
                    "agent:activity",
                    AgentActivityEvent { conversation_id: &conversation_id, step: &compacting },
                );
            }

            let budget = if uses_cli_arg {
                10_000.min(line_limit.saturating_sub(prompt_body.chars().count() + combined_instructions.chars().count()))
            } else if limit > 0 {
                limit as usize * 4
            } else {
                1_600_000
            };
            // A full session is dropped, which also drops its old tool results.
            if measured_due {
                conv_service::clear_session(&db.0.lock().unwrap(), &conversation_id)?;
            }
            // Continuing the CLI's own session keeps what it read and ran in
            // context, so only the new message has to be sent.
            let session = conv_service::session(&db.0.lock().unwrap(), &conversation_id);
            let resume = if session.provider == provider
                && !session.id.is_empty()
                && session.upto == last_before
                && session_exists(&provider, &session.id)
            {
                session.id
            } else {
                String::new()
            };
            let mut prompt_with_ctx = if resume.is_empty() {
                conv_service::compose_prompt(
                    &combined_instructions,
                    &compact::carried(&summary, &history, &summary_upto),
                    compact::live(&history, &summary_upto),
                    &prompt_body,
                    budget,
                )
            } else {
                // The session has the context already: send the message, plus
                // only what changed since.
                match context::update(&context_sections, &session.sig) {
                    extra if extra.is_empty() => prompt_body.clone(),
                    extra => format!("{extra}\n\nUser request:\n{prompt_body}"),
                }
            };

            let mut extra_add_dirs: Vec<PathBuf> = Vec::new();
            extra_add_dirs.extend(managed_skills_dir.clone());
            let plugin_dir = managed_skills_dir.clone().filter(|_| !own_skills.is_empty());
            extra_add_dirs.extend(graph_dir);

            // If a CLI takes the prompt via argv and it still exceeds safe OS arg limits,
            // spill the full prompt to a file inside app_data/prompts and pass a compact pointer.
            let mut spillover_file: Option<PathBuf> = None;
            if uses_cli_arg && prompt_with_ctx.chars().count() > line_limit {
                let prompts_dir = app_dir.join("prompts");
                if std::fs::create_dir_all(&prompts_dir).is_ok() {
                    let path = prompts_dir.join(format!("prompt-{}.md", run_record.id));
                    if std::fs::write(&path, &prompt_with_ctx).is_ok() {
                        extra_add_dirs.push(prompts_dir);
                        let short_req: String = prompt_body.chars().take(line_limit.saturating_sub(400).min(4_000)).collect();
                        prompt_with_ctx = format!(
                            "Read the full context, instructions, and conversation history in {} before responding.\n\nUser request:\n{}",
                            path.display(),
                            short_req
                        );
                        spillover_file = Some(path);
                    }
                }
            }

            // A general chat gets its own empty folder so the agent never
            // inherits this app's working directory.
            let cwd = match project_root.as_deref() {
                Some(root) => PathBuf::from(root),
                None => {
                    let dir = app_dir.join("general");
                    std::fs::create_dir_all(&dir)?;
                    dir
                }
            };
            let prov_id = provider.clone();
            let model_name = model.clone();
            let exec_mode = mode.clone();
            let conv_id = conversation_id.clone();
            let app_clone = app.clone();
            let rh = run_handle.clone();
            let (allowed_tools, denied_tools) = claude_rules;
            let env_values: Vec<(String, String)> =
                mcp_sync::source_env_values(project_root.as_deref().map(Path::new))
                    .into_iter()
                    .filter(|(key, _)| std::env::var_os(key).is_none())
                    .chain(secret_env)
                    .collect();
            let att_root = attachments_root.clone();
            let turn_attachments = user_attachments.clone();
            let run_id = run_record.id.clone();
            let report = measured.clone();

            tauri::async_runtime::spawn_blocking(move || {
                let started_at = SystemTime::now();
                let before = if is_git { git_changed_set(&cwd) } else { BTreeSet::new() };

                let mut prepared = run::build_command(&RunInput {
                    provider: &prov_id,
                    bin: &bin,
                    model: &model_name,
                    mode: &exec_mode,
                    prompt: &prompt_with_ctx,
                    attachments: &turn_attachments,
                    attachments_root: &att_root,
                    extra_add_dirs: &extra_add_dirs,
                    allowed_mcp_servers: &allowed_mcp_servers,
                    allowed_tools: &allowed_tools,
                    denied_tools: &denied_tools,
                    env: &env_values,
                    mcp_cfg_path: &mcp_cfg_path,
                    cwd: &cwd,
                    resume: &resume,
                    plugin_dir: plugin_dir.as_deref(),
                    custom_args: &custom_args,
                });

                let mut child = match prepared.cmd.spawn() {
                    Ok(c) => c,
                    Err(e) => {
                        return RunOutcome {
                            reply_text: format!("Failed to launch `{prov_id}`: {e}"),
                            in_tok: conv_service::estimate_tokens(&prompt_with_ctx),
                            out_tok: 0,
                            cost_usd: 0.0,
                            new_files: Vec::new(),
                            attachments: Vec::new(),
                            was_cancelled: false,
                            parts: Vec::new(),
                        };
                    }
                };
                *rh.pid.lock().unwrap() = Some(child.id());

                if let (Some(data), Some(mut stdin)) = (prepared.stdin_data.take(), child.stdin.take()) {
                    std::thread::spawn(move || {
                        let _ = stdin.write_all(data.as_bytes());
                        let _ = stdin.flush();
                    });
                }

                let stdout = child.stdout.take();
                let stderr = child.stderr.take();

                // Both pipes are drained on their own threads: a process the agent
                // leaves running keeps them open long after the CLI has exited.
                let err_buf = Arc::new(Mutex::new(String::new()));
                if let Some(se) = stderr {
                    let err_buf = err_buf.clone();
                    std::thread::spawn(move || {
                        for line in BufReader::new(se).lines().map_while(Result::ok) {
                            if let Ok(mut buf) = err_buf.lock() {
                                buf.push_str(&line);
                                buf.push('\n');
                            }
                        }
                    });
                }

                let mut state = StreamState::default();
                let mut raw_out = String::new();
                let outbox = attachments::service::new_dir(&att_root).ok();
                let canonical_att_root = std::fs::canonicalize(&att_root).ok();
                let input_sigs: std::collections::HashSet<(String, u64)> = turn_attachments
                    .iter()
                    .map(|a| (a.name.to_ascii_lowercase(), a.size))
                    .collect();
                let mut live_seen: std::collections::HashSet<PathBuf> = std::collections::HashSet::new();
                let mut saved_inline = 0usize;

                let is_user_input = |p: &Path| -> bool {
                    if let (Some(root), Ok(full)) = (&canonical_att_root, std::fs::canonicalize(p))
                        && full.starts_with(root)
                    {
                        return true;
                    }
                    if let (Some(name), Ok(meta)) = (p.file_name(), std::fs::metadata(p))
                        && input_sigs.contains(&(name.to_string_lossy().to_ascii_lowercase(), meta.len()))
                    {
                        return true;
                    }
                    false
                };

                if let Some(so) = stdout {
                    let (line_tx, line_rx) = std::sync::mpsc::channel::<String>();
                    std::thread::spawn(move || {
                        for line in BufReader::new(so).lines().map_while(Result::ok) {
                            if line_tx.send(line).is_err() {
                                break;
                            }
                        }
                    });
                    let mut last_scan: Option<Instant> = None;
                    let mut scan_gap = Duration::ZERO;
                    let mut scan_due = false;
                    let mut exited_at: Option<Instant> = None;
                    let began = Instant::now();
                    let mut saved_at = Instant::now();
                    let estimate_input =
                        if resume.is_empty() { conv_service::estimate_tokens(&prompt_with_ctx) } else { 0 };
                    let mut usage_at: Option<Instant> = None;
                    let mut shown_usage: Option<Usage> = None;
                    while !state.finished {
                        if !run_limit.is_zero() && began.elapsed() > run_limit {
                            rh.timed_out.store(true, Ordering::SeqCst);
                            if let Some(pid) = *rh.pid.lock().unwrap() {
                                kill_pid_tree(pid);
                            }
                            break;
                        }
                        if saved_at.elapsed() > Duration::from_secs(3) && !state.timeline.parts.is_empty() {
                            saved_at = Instant::now();
                            save_partial(&app_clone, &run_id, &state.timeline.parts);
                        }
                        let line = match line_rx.recv_timeout(Duration::from_millis(400)) {
                            Ok(line) => Some(line),
                            Err(RecvTimeoutError::Disconnected) => break,
                            Err(RecvTimeoutError::Timeout) => {
                                if matches!(child.try_wait(), Ok(Some(_)))
                                    && exited_at.get_or_insert_with(Instant::now).elapsed() > Duration::from_secs(2)
                                {
                                    break;
                                }
                                None
                            }
                        };
                        let events = match &line {
                            Some(line) => {
                                raw_out.push_str(line);
                                raw_out.push('\n');
                                state.feed_line(&prov_id, line)
                            }
                            None => Vec::new(),
                        };
                        let mut live = rh.live.lock().unwrap();
                        if !events.is_empty() {
                            live.parts.clone_from(&state.timeline.parts);
                        }
                        for ev in events {
                            match ev {
                                StreamEvent::Text(chunk) => {
                                    let _ = app_clone.emit(
                                        "agent:chunk",
                                        AgentChunkEvent {
                                            conversation_id: &conv_id,
                                            chunk: &chunk,
                                        },
                                    );
                                }
                                StreamEvent::Context(tokens) => {
                                    let _ = app_clone.emit(
                                        "agent:context",
                                        AgentContextEvent { conversation_id: &conv_id, tokens },
                                    );
                                }
                                StreamEvent::Step(step) => {
                                    if step.kind != "thinking" {
                                        scan_due = true;
                                    }
                                    let _ = app_clone.emit(
                                        "agent:activity",
                                        AgentActivityEvent { conversation_id: &conv_id, step: &step },
                                    );
                                }
                            }
                        }
                        if usage_at.is_none_or(|t| t.elapsed() >= Duration::from_millis(500)) {
                            usage_at = Some(Instant::now());
                            let usage =
                                state.usage().unwrap_or_else(|| estimated_usage(estimate_input, &state.text));
                            if shown_usage.as_ref() != Some(&usage) {
                                let _ = app_clone.emit(
                                    "agent:usage",
                                    AgentUsageEvent { conversation_id: &conv_id, usage: &usage },
                                );
                                live.usage = Some(usage.clone());
                                shown_usage = Some(usage);
                            }
                        }
                        drop(live);
                        // Stream newly produced inline images or media files live as the agent works.
                        if let Some(ref ob) = outbox {
                            while saved_inline < state.inline_images.len() {
                                let (ref name, ref bytes) = state.inline_images[saved_inline];
                                saved_inline += 1;
                                let dest = ob.join(name);
                                if std::fs::write(&dest, bytes).is_ok() {
                                    let att = Attachment {
                                        path: dest.to_string_lossy().to_string(),
                                        name: name.clone(),
                                        kind: attachments::service::kind_of(name).into(),
                                        size: bytes.len() as u64,
                                    };
                                    let mut live = rh.live.lock().unwrap();
                                    live.attachments.push(att.clone());
                                    let _ = app_clone.emit(
                                        "agent:media",
                                        AgentMediaEvent {
                                            conversation_id: &conv_id,
                                            attachment: &att,
                                        },
                                    );
                                }
                            }
                            // Walking a large project is slow, so the scan waits in
                            // proportion to how long the last one took.
                            if scan_due && last_scan.is_none_or(|t| t.elapsed() >= scan_gap) {
                                scan_due = false;
                                let scan_began = Instant::now();
                                let mut made: Vec<String> = Vec::new();
                                let mut live_found = attachments::service::changed_media(&cwd, started_at);
                                if let Some(ref agy_cid) = state.agy_conversation_id
                                    && let Some(brain) = agy_brain_dir(agy_cid)
                                {
                                    live_found.extend(attachments::service::changed_media(&brain, started_at));
                                }
                                for src in live_found {
                                    if is_user_input(&src) {
                                        continue;
                                    }
                                    let Ok(canon) = std::fs::canonicalize(&src) else { continue };
                                    if !live_seen.insert(canon) {
                                        continue;
                                    }
                                    let Some(name) = src.file_name().map(|n| n.to_string_lossy().to_string()) else {
                                        continue;
                                    };
                                    let Ok(meta) = std::fs::metadata(&src) else { continue };
                                    if !meta.is_file() || meta.len() > attachments::service::MAX_BYTES {
                                        continue;
                                    }
                                    let mut dest = ob.join(attachments::service::safe_name(&name));
                                    let mut n = 1;
                                    while dest.exists() {
                                        n += 1;
                                        dest = ob.join(format!("{n}-{}", attachments::service::safe_name(&name)));
                                    }
                                    if std::fs::copy(&src, &dest).is_ok() {
                                        let att = Attachment {
                                            path: dest.to_string_lossy().to_string(),
                                            name: dest
                                                .file_name()
                                                .map(|f| f.to_string_lossy().to_string())
                                                .unwrap_or(name),
                                            kind: attachments::service::kind_of(&dest.to_string_lossy()).into(),
                                            size: meta.len(),
                                        };
                                        let mut live = rh.live.lock().unwrap();
                                        live.attachments.push(att.clone());
                                        let _ = app_clone.emit(
                                            "agent:media",
                                            AgentMediaEvent {
                                                conversation_id: &conv_id,
                                                attachment: &att,
                                            },
                                        );
                                        made.push(att.name);
                                    }
                                }
                                // Show each file under the step that wrote it.
                                let placed = state.timeline.place_files(&made, "");
                                let mut live = rh.live.lock().unwrap();
                                live.parts.clone_from(&state.timeline.parts);
                                for step in placed {
                                    let _ = app_clone.emit(
                                        "agent:activity",
                                        AgentActivityEvent { conversation_id: &conv_id, step: &step },
                                    );
                                }
                                last_scan = Some(Instant::now());
                                scan_gap = (scan_began.elapsed() * 10).max(Duration::from_millis(700));
                            }
                        }
                    }
                }

                // The answer is complete once the CLI says so. Its shutdown (hooks,
                // MCP servers) must not hold the reply back, so it is reaped behind it.
                let exit_status = if state.finished && matches!(child.try_wait(), Ok(None)) {
                    let pid = *rh.pid.lock().unwrap();
                    std::thread::spawn(move || {
                        let deadline = Instant::now() + Duration::from_secs(15);
                        while matches!(child.try_wait(), Ok(None)) && Instant::now() < deadline {
                            std::thread::sleep(Duration::from_millis(100));
                        }
                        if matches!(child.try_wait(), Ok(None))
                            && let Some(pid) = pid
                        {
                            kill_pid_tree(pid);
                        }
                        let _ = child.wait();
                    });
                    Ok(std::process::ExitStatus::default())
                } else {
                    child.wait()
                };
                if let Some(ref sp) = spillover_file {
                    let _ = std::fs::remove_file(sp);
                }
                std::thread::sleep(Duration::from_millis(150));
                let err_buf = err_buf.lock().map(|b| b.clone()).unwrap_or_default();
                let cancelled = rh.cancelled.load(Ordering::SeqCst);
                let reported = state.usage().map(|u| u.tokens);
                *report.lock().unwrap() = Measured {
                    session_id: state.session_id.clone().unwrap_or_default(),
                    context_tokens: state.context_tokens,
                    context_window: state.context_window,
                    cached_tokens: reported.map_or(0, |t| t.cached),
                    usage_reported: reported.is_some(),
                };

                let after = if is_git { git_changed_set(&cwd) } else { BTreeSet::new() };
                let diff_files: Vec<String> = after.difference(&before).cloned().collect();

                let timed_out = rh.timed_out.load(Ordering::SeqCst);
                if cancelled || timed_out {
                    let note = if timed_out { limit_note.as_str() } else { "[Run cancelled by user]" };
                    // Files the user already saw appear stay with the partial reply.
                    let kept = outbox.as_deref().map(|ob| {
                        let kept = attachments::service::collect_outputs(ob, Vec::new());
                        if kept.is_empty() {
                            let _ = std::fs::remove_dir_all(ob);
                        }
                        kept
                    });
                    let partial = state.final_text();
                    let text = format!("{partial}\n\n{note}").trim().to_string();
                    return RunOutcome {
                        in_tok: reported.map_or_else(|| conv_service::estimate_tokens(&prompt_with_ctx), |t| t.input),
                        out_tok: reported.map_or_else(|| conv_service::estimate_tokens(&text), |t| t.output),
                        reply_text: text,
                        cost_usd: state.cost_usd,
                        new_files: diff_files,
                        attachments: kept.unwrap_or_default(),
                        was_cancelled: cancelled,
                        parts: std::mem::take(&mut state.timeline).finish(note),
                    };
                }

                // Collect any remaining media outputs produced during this run, excluding user inputs and live-seen files.
                let mut found: Vec<PathBuf> = attachments::service::changed_media(&cwd, started_at);
                if let Some(ref agy_cid) = state.agy_conversation_id
                    && let Some(brain) = agy_brain_dir(agy_cid)
                {
                    found.extend(attachments::service::changed_media(&brain, started_at));
                }
                let final_txt = state.final_text();
                for target in attachments::service::markdown_images(&final_txt) {
                    let p = PathBuf::from(&target);
                    let resolved = if p.is_absolute() { p } else { cwd.join(p) };
                    if resolved.is_file() {
                        found.push(resolved);
                    }
                }
                found.retain(|p| {
                    if is_user_input(p) {
                        return false;
                    }
                    if let Ok(canon) = std::fs::canonicalize(p)
                        && live_seen.contains(&canon)
                    {
                        return false;
                    }
                    true
                });

                let out_attachments = if let Some(ref ob) = outbox {
                    while saved_inline < state.inline_images.len() {
                        let (ref name, ref bytes) = state.inline_images[saved_inline];
                        saved_inline += 1;
                        let dest = ob.join(name);
                        let _ = std::fs::write(&dest, bytes);
                    }
                    let collected = attachments::service::collect_outputs(ob, found);
                    if collected.is_empty() {
                        let _ = std::fs::remove_dir_all(ob);
                    }
                    collected
                } else {
                    Vec::new()
                };

                match exit_status {
                    Ok(st) if (st.success() || state.finished) && !state.is_error => {
                        let txt = if !final_txt.is_empty() {
                            final_txt
                        } else if !raw_out.trim().is_empty() && !prepared.json_stream {
                            raw_out.trim().to_string()
                        } else {
                            err_buf.trim().to_string()
                        };
                        let it = reported
                            .map(|t| t.input)
                            .filter(|n| *n > 0)
                            .unwrap_or_else(|| conv_service::estimate_tokens(&prompt_with_ctx));
                        let ot = reported
                            .map(|t| t.output)
                            .filter(|n| *n > 0)
                            .unwrap_or_else(|| conv_service::estimate_tokens(&txt));
                        let names: Vec<String> = out_attachments.iter().map(|a| a.name.clone()).collect();
                        state.timeline.place_files(&names, &txt);
                        let parts = std::mem::take(&mut state.timeline).finish(&txt);
                        RunOutcome {
                            reply_text: txt,
                            in_tok: it,
                            out_tok: ot,
                            cost_usd: state.cost_usd,
                            new_files: diff_files,
                            attachments: out_attachments,
                            was_cancelled: false,
                            parts,
                        }
                    }
                    Ok(st) => {
                        let detail = if !final_txt.is_empty() {
                            final_txt
                        } else if !err_buf.trim().is_empty() {
                            err_buf.trim().to_string()
                        } else {
                            raw_out.trim().to_string()
                        };
                        let failure = format!("`{prov_id}` exited with code {:?}.\n\n```\n{}\n```", st.code(), detail);
                        let names: Vec<String> = out_attachments.iter().map(|a| a.name.clone()).collect();
                        state.timeline.place_files(&names, &failure);
                        let parts = std::mem::take(&mut state.timeline).finish(&failure);
                        RunOutcome {
                            reply_text: failure,
                            in_tok: conv_service::estimate_tokens(&prompt_with_ctx),
                            out_tok: 0,
                            cost_usd: state.cost_usd,
                            new_files: diff_files,
                            attachments: out_attachments,
                            was_cancelled: false,
                            parts,
                        }
                    }
                    Err(e) => RunOutcome {
                        reply_text: format!("Error waiting for `{prov_id}`: {e}"),
                        in_tok: conv_service::estimate_tokens(&prompt_with_ctx),
                        out_tok: 0,
                        cost_usd: 0.0,
                        new_files: diff_files,
                        attachments: out_attachments,
                        was_cancelled: false,
                        parts: Vec::new(),
                    },
                }
            })
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?
        }
        _ if matches!(endpoint, Some(Ok(_))) => {
            let endpoint = endpoint.and_then(Result::ok).expect("matched above");
            let limit = compact::threshold(compact_at, &model);
            let prompt_with_ctx = conv_service::compose_prompt(
                &combined_instructions,
                &compact::carried(&summary, &history, &summary_upto),
                compact::live(&history, &summary_upto),
                &clean,
                if limit > 0 { limit as usize * 4 } else { 1_600_000 },
            );
            let (app_clone, conv_id, model_name, turn_attachments, handle) = (
                app.clone(),
                conversation_id.clone(),
                model.clone(),
                user_attachments.clone(),
                run_handle.clone(),
            );
            let run_id = run_record.id.clone();
            let report = measured.clone();
            tauri::async_runtime::spawn_blocking(move || {
                let began = Instant::now();
                let mut saved_at = Instant::now();
                let mut so_far = String::new();
                let estimate_input = conv_service::estimate_tokens(&prompt_with_ctx);
                let mut usage_at: Option<Instant> = None;
                let reply = api::send(&endpoint, &model_name, &prompt_with_ctx, &turn_attachments, &handle.cancelled, |chunk, tokens| {
                    so_far.push_str(chunk);
                    {
                        let mut live = handle.live.lock().unwrap();
                        live.parts = vec![Part::Text { text: so_far.clone() }];
                        let _ = app_clone.emit("agent:chunk", AgentChunkEvent { conversation_id: &conv_id, chunk });
                    }
                    if usage_at.is_none_or(|t| t.elapsed() >= Duration::from_millis(500)) {
                        usage_at = Some(Instant::now());
                        let usage = if tokens.input > 0 {
                            // The output count arrives at the end of the stream.
                            let output = tokens.output.max(conv_service::estimate_tokens(&so_far));
                            Usage { tokens: Tokens { output, ..tokens }, cost_usd: None, source: Source::Reported }
                        } else {
                            estimated_usage(estimate_input, &so_far)
                        };
                        handle.live.lock().unwrap().usage = Some(usage.clone());
                        let _ = app_clone
                            .emit("agent:usage", AgentUsageEvent { conversation_id: &conv_id, usage: &usage });
                    }
                    if saved_at.elapsed() > Duration::from_secs(3) {
                        saved_at = Instant::now();
                        save_partial(&app_clone, &run_id, &[Part::Text { text: so_far.clone() }]);
                    }
                    if !run_limit.is_zero() && began.elapsed() > run_limit {
                        handle.timed_out.store(true, Ordering::SeqCst);
                        handle.cancelled.store(true, Ordering::SeqCst);
                    }
                });
                if reply.usage.input > 0 {
                    let mut measured = report.lock().unwrap();
                    measured.context_tokens = reply.usage.input + reply.usage.output;
                    measured.cached_tokens = reply.usage.cached;
                    measured.usage_reported = true;
                }
                let timed_out = handle.timed_out.load(Ordering::SeqCst);
                let was_cancelled = handle.cancelled.load(Ordering::SeqCst) && !timed_out;
                let text = match (&reply.error, was_cancelled) {
                    _ if timed_out => format!("{}\n\n{limit_note}", reply.text).trim().to_string(),
                    (_, true) => format!("{}\n\n[Run cancelled by user]", reply.text).trim().to_string(),
                    (Some(e), _) => format!("{}\n\nRequest failed: {e}", reply.text).trim().to_string(),
                    _ => reply.text.clone(),
                };
                RunOutcome {
                    in_tok: if reply.usage.input > 0 {
                        reply.usage.input
                    } else {
                        conv_service::estimate_tokens(&prompt_with_ctx)
                    },
                    out_tok: if reply.usage.output > 0 {
                        reply.usage.output
                    } else {
                        conv_service::estimate_tokens(&reply.text)
                    },
                    reply_text: text,
                    cost_usd: 0.0,
                    new_files: Vec::new(),
                    attachments: Vec::new(),
                    was_cancelled,
                    parts: Vec::new(),
                }
            })
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?
        }
        _ => RunOutcome {
            reply_text: format!(
                "`{provider}` CLI was not found on PATH. Choose an installed CLI in the model selector or install `{provider}`."
            ),
            in_tok: conv_service::estimate_tokens(&clean),
            out_tok: 0,
            cost_usd: 0.0,
            new_files: Vec::new(),
            attachments: Vec::new(),
            was_cancelled: false,
            parts: Vec::new(),
        },
    };

    drop(slot);
    drop(entry);

    // Never save a blank bubble: say that nothing came back.
    if outcome.reply_text.trim().is_empty() && outcome.attachments.is_empty() {
        outcome.reply_text = format!("`{provider}` finished without a reply. Use Regenerate to try again.");
        if !outcome.parts.is_empty() {
            outcome.parts.push(Part::Text { text: outcome.reply_text.clone() });
        }
    }

    if writes
        && !isolated
        && !outcome.parts.is_empty()
        && let Some(note) = outside_edits(&outcome.parts, &outcome.new_files)
    {
        outcome.parts.push(Part::Step(note));
    }

    let run_status = if run_handle.timed_out.load(Ordering::SeqCst) {
        "timed_out"
    } else if outcome.was_cancelled {
        "cancelled"
    } else if outcome.reply_text.starts_with("Failed to launch ")
        || outcome.reply_text.starts_with("Error waiting for ")
        || outcome.reply_text.contains("CLI was not found on PATH")
        || outcome.reply_text.contains("exited with code ")
        || outcome.reply_text.contains("Request failed: ")
    {
        "failed"
    } else {
        "completed"
    };
    let run_error = if run_status == "failed" {
        redact(outcome.reply_text.lines().next().unwrap_or(""))
    } else {
        String::new()
    };

    let (mut assistant_msg, finished_run) = {
        let conn = db.0.lock().unwrap();
        for f in &outcome.new_files {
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
        let msg = conv_service::add_message(
            &conn,
            &conversation_id,
            "assistant",
            &outcome.reply_text,
            &provider,
            &model,
            outcome.in_tok,
            outcome.out_tok,
            outcome.cost_usd,
        )?;
        {
            let m = measured.lock().unwrap();
            conv_service::set_usage(&conn, &msg.id, m.cached_tokens, !m.usage_reported)?;
            if run_status == "failed" {
                conv_service::clear_session(&conn, &conversation_id)?;
            } else {
                let session = conv_service::Session {
                    id: m.session_id.clone(),
                    provider: provider.clone(),
                    upto: msg.id.clone(),
                    sig: instructions_sig.clone(),
                    context_tokens: m.context_tokens,
                };
                conv_service::save_run_session(&conn, &conversation_id, session, m.context_window)?;
            }
        }
        if !outcome.attachments.is_empty() {
            conv_service::set_attachments(&conn, &msg.id, &outcome.attachments)?;
        }
        if !outcome.parts.is_empty() {
            conv_service::set_parts(&conn, &msg.id, &outcome.parts)?;
        }
        let finished = runs_repo::finish(
            &conn,
            &run_record.id,
            run_status,
            outcome.in_tok,
            outcome.out_tok,
            outcome.cost_usd,
            &outcome.new_files,
            &run_error,
        )
        .ok();
        settings::log(
            &conn,
            project_id.as_deref(),
            Some(&conversation_id),
            "run",
            &format!("{provider} {model} run {run_status}, {} file(s) changed", outcome.new_files.len()),
        );
        (msg, finished)
    };
    if let Some(ref fr) = finished_run {
        let _ = app.emit("agent:run-updated", fr);
    }
    assistant_msg.attachments = outcome.attachments;
    assistant_msg.parts = outcome.parts;

    Ok(PromptTurnResult {
        user_message: user_msg,
        assistant_message: assistant_msg,
        detected_files: outcome.new_files,
        cancelled: outcome.was_cancelled,
    })
}

/// Exactly what would travel with the next request, for the user to inspect.
#[tauri::command]
pub async fn context_preview(
    app: AppHandle,
    db: State<'_, Db>,
    project_id: Option<String>,
    conversation_id: Option<String>,
    provider: String,
) -> AppResult<Vec<context::Section>> {
    let conn = db.0.lock().unwrap();
    let project = project_id.as_deref().and_then(|id| proj_service::get(&conn, id).ok());
    let knowledge = project_id
        .as_deref()
        .map(|id| proj_service::knowledge_list(&conn, id).unwrap_or_default())
        .unwrap_or_default();
    let controls = project_id.as_deref().map(|id| settings::project_context(&conn, id)).unwrap_or_default();
    let detail = conversation_id.as_deref().and_then(|id| conv_service::get_detail(&conn, id).ok());
    let skills = skill_service::active_for_run(&conn, project_id.as_deref(), &provider).unwrap_or_default();
    let code_map = project_id
        .as_deref()
        .filter(|_| controls.layers.code_map)
        .and_then(|id| graph::for_run(&app, id))
        .map(|(map, _)| map);
    let role = detail.as_ref().map(|d| d.conversation.role.clone()).unwrap_or_default();
    let mut sections = context::sections(&context::Inputs {
        provider: &provider,
        role: &role,
        instructions: project.as_ref().map(|p| p.instructions.as_str()).unwrap_or_default(),
        knowledge: &knowledge,
        controls: &controls,
        project_root: project.as_ref().map(|p| p.root.as_str()),
        code_map,
        skills: &skills,
        invoked_custom: &[],
        invoked_names: &[],
        skills_dir: None,
    });
    if let Some(detail) = detail {
        let live = compact::live(&detail.messages, &detail.conversation.summary_upto);
        let summary = compact::carried(
            &detail.conversation.summary,
            &detail.messages,
            &detail.conversation.summary_upto,
        );
        let prompt = conv_service::compose_prompt("", &summary, live, "", 1_600_000);
        // The request itself is not known yet.
        let history = prompt.trim_end().trim_end_matches("User request:").trim_end().to_string();
        if !history.is_empty() {
            let tokens = conv_service::estimate_tokens(&history);
            sections.push(context::Section { name: "Conversation so far".into(), text: history, tokens });
        }
    }
    Ok(sections)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs the real compaction path with the installed `claude` CLI, then checks the
    /// compacted prompt is enough to finish the task. Uses the signed-in account:
    /// `cargo test continues_after_compaction -- --ignored --nocapture`
    #[test]
    #[ignore = "needs a signed-in claude CLI and uses its quota"]
    fn continues_after_compaction() {
        let claude = discovery::cached_or_detect()
            .into_iter()
            .find(|p| p.id == "claude_code" && p.installed)
            .expect("claude is not installed");
        let bin = claude.path.unwrap_or(claude.binary);
        // Not `temp_dir()`: Windows may spell it with a short name, which CLIs refuse.
        let temp = std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("Temp"));
        let dir = temp.unwrap_or_else(std::env::temp_dir).join(format!("ciracli-compact-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "alpha").unwrap();
        let first_written = std::fs::metadata(dir.join("a.txt")).unwrap().modified().unwrap();

        let message = |id: &str, role: &str, content: &str, parts: Vec<Part>| ChatMessage {
            id: id.into(),
            conversation_id: "c".into(),
            role: role.into(),
            content: content.into(),
            provider: String::new(),
            model: String::new(),
            input_tokens: 0,
            output_tokens: 0,
            cached_tokens: 0,
            usage_estimated: false,
            cost_usd: 0.0,
            created_at: String::new(),
            attachments: Vec::new(),
            parts,
        };
        let created = Part::Step(Step {
            kind: "create".into(),
            path: dir.join("a.txt").to_string_lossy().into(),
            done: true,
            ..Default::default()
        });
        let history = vec![
            message(
                "1",
                "user",
                "In this folder create these files in order: a.txt containing exactly alpha, b.txt containing \
                 exactly bravo, c.txt containing exactly charlie. When all three exist, create done.txt listing \
                 the three file names, one per line. Never write a file that is already correct.",
                Vec::new(),
            ),
            message("2", "assistant", "First file is in place; more to come.", vec![created]),
        ];

        let job = CompactJob {
            custom_args: Vec::new(),
            provider: "claude_code".into(),
            model: "haiku".into(),
            bin: bin.clone(),
            dir: dir.join("summarize"),
            attachments_root: dir.join("attachments"),
        };
        let (summary, upto) = tauri::async_runtime::block_on(job.run(&history, "", "", 0, 0, None))
            .unwrap()
            .expect("nothing was compacted");
        assert_eq!(upto, "2");
        assert!(!summary.contains("Earlier turns (excerpts)"), "the CLI failed to summarize: {summary}");
        println!("--- summary ---\n{summary}\n");

        let prompt = conv_service::compose_prompt(
            "",
            &compact::carried(&summary, &history, &upto),
            compact::live(&history, &upto),
            "continue",
            400_000,
        );
        let reply = run::run_once(
            &RunInput {
                provider: "claude_code",
                bin: &bin,
                model: "haiku",
                mode: "chat",
                prompt: &prompt,
                attachments: &[],
                attachments_root: &dir.join("attachments"),
                extra_add_dirs: &[],
                allowed_mcp_servers: &[],
                allowed_tools: &[],
                denied_tools: &[],
                env: &[],
                mcp_cfg_path: Path::new(""),
                cwd: &dir,
                resume: "",
                plugin_dir: None,
                custom_args: &[],
            },
            |_| {},
        );
        println!("--- reply ---\n{reply:?}");

        let read = |name: &str| std::fs::read_to_string(dir.join(name)).unwrap_or_default().trim().to_string();
        assert_eq!(read("b.txt"), "bravo");
        assert_eq!(read("c.txt"), "charlie");
        assert_eq!(read("done.txt").split_whitespace().collect::<Vec<_>>(), ["a.txt", "b.txt", "c.txt"]);
        // The finished step was not redone.
        assert_eq!(std::fs::metadata(dir.join("a.txt")).unwrap().modified().unwrap(), first_written);
        let _ = std::fs::remove_dir_all(dir);
    }
}
