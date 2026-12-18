//! Builds CLI invocations and parses streaming output for every supported agent CLI.
use crate::attachments::service::Attachment;
use base64::Engine;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use super::timeline::{self, Part, Step, Timeline};
use super::usage::{Meter, Source, Tokens, Usage};

fn lists_servers(config: &Path) -> bool {
    std::fs::read_to_string(config)
        .ok()
        .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
        .is_some_and(|v| v["mcpServers"].as_object().is_some_and(|m| !m.is_empty()))
}

pub struct RunInput<'a> {
    pub provider: &'a str,
    pub bin: &'a str,
    pub model: &'a str,
    pub mode: &'a str,
    pub prompt: &'a str,
    pub attachments: &'a [Attachment],
    pub attachments_root: &'a Path,
    pub extra_add_dirs: &'a [PathBuf],
    /// Enabled MCP server names for this provider (used by `agy` permission rules).
    pub allowed_mcp_servers: &'a [String],
    /// Claude Code tool rules, e.g. `mcp__kivo`.
    pub allowed_tools: &'a [String],
    pub denied_tools: &'a [String],
    /// Values for `${KEY}` placeholders in the launch MCP config.
    pub env: &'a [(String, String)],
    pub mcp_cfg_path: &'a Path,
    pub cwd: &'a Path,
    /// CLI session to continue, empty for a fresh one.
    pub resume: &'a str,
    /// Skills Claude Code loads on demand.
    pub plugin_dir: Option<&'a Path>,
    /// Argument template of a custom CLI.
    pub custom_args: &'a [String],
}

pub struct PreparedCommand {
    pub cmd: Command,
    pub stdin_data: Option<String>,
    pub json_stream: bool,
}

pub fn split_claude_model(model: &str) -> (&str, Option<&str>) {
    match model.split_once(':') {
        Some((alias, effort)) => (alias, (!effort.is_empty()).then_some(effort)),
        None => (model, None),
    }
}

pub fn is_batch_shim(bin: &str) -> bool {
    let lower = bin.to_ascii_lowercase();
    lower.ends_with(".cmd") || lower.ends_with(".bat")
}

pub fn flatten_for_batch(text: &str) -> String {
    text.replace("\r\n", " ").replace(['\r', '\n'], " ")
}

/// Appends the current turn's attached file paths so CLIs without a native
/// attachment flag can read them directly.
pub fn attach_prompt_note(prompt: &str, attachments: &[Attachment]) -> String {
    if attachments.is_empty() {
        return prompt.to_string();
    }
    let list: Vec<String> = attachments.iter().map(|a| format!("- {}", a.path)).collect();
    format!("{prompt}\n\nAttached files:\n{}", list.join("\n"))
}

/// Builds session-scoped `agy --settings` JSON for headless permission rules.
/// Never uses `--dangerously-skip-permissions`.
pub fn build_agy_settings(mode: &str, allowed_mcp_servers: &[String]) -> Option<String> {
    let mut allow: Vec<String> = Vec::new();
    match mode {
        "auto" => {
            allow.push("command(*)".into());
            allow.push("mcp(*)".into());
        }
        "plan" => {
            // Plan mode remains read-only.
        }
        _ => {
            // Accept Edits: allow MCP servers explicitly enabled for `agy` in Unified MCP Hub.
            for name in allowed_mcp_servers {
                let clean = name.trim();
                if !clean.is_empty() {
                    allow.push(format!("mcp({clean})"));
                    allow.push(format!("mcp({clean}/*)"));
                }
            }
        }
    }
    if allow.is_empty() {
        None
    } else {
        Some(serde_json::json!({ "permissions": { "allow": allow } }).to_string())
    }
}

pub fn build_command(input: &RunInput<'_>) -> PreparedCommand {
    let mut cmd = Command::new(input.bin);
    cmd.current_dir(input.cwd);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    cmd.envs(input.env.iter().map(|(k, v)| (k, v)));

    let add_dir = input.attachments_root.to_string_lossy().to_string();
    let batch = is_batch_shim(input.bin);
    let mut stdin_data = None;
    let mut json_stream = false;

    match input.provider {
        id if id.starts_with(super::custom::PREFIX) => {
            let prompt = if batch { flatten_for_batch(input.prompt) } else { input.prompt.to_string() };
            let (args, via_stdin) = super::custom::arguments(input.custom_args, input.model, &prompt);
            cmd.args(args);
            if via_stdin {
                cmd.stdin(Stdio::piped());
                stdin_data = Some(input.prompt.to_string());
            } else {
                cmd.stdin(Stdio::null());
            }
        }
        "claude_code" => {
            json_stream = true;
            cmd.env_remove("CLAUDECODE");
            // The process ends with the reply and takes background commands with
            // it, so Claude has to wait for them instead.
            if std::env::var_os("CLAUDE_CODE_DISABLE_BACKGROUND_TASKS").is_none() {
                cmd.env("CLAUDE_CODE_DISABLE_BACKGROUND_TASKS", "1");
            }
            cmd.args([
                "-p",
                "--output-format",
                "stream-json",
                "--verbose",
                "--include-partial-messages",
            ]);
            let (alias, effort) = split_claude_model(input.model);
            if !alias.is_empty() && alias != "auto" {
                cmd.args(["--model", alias]);
            }
            if let Some(eff) = effort {
                cmd.args(["--effort", eff]);
            }
            if !input.resume.is_empty() {
                cmd.args(["--resume", input.resume]);
            }
            if let Some(dir) = input.plugin_dir {
                cmd.args(["--plugin-dir", &dir.to_string_lossy()]);
            }
            let perm_mode = match input.mode {
                "plan" => "plan",
                "auto" => "auto",
                _ => "acceptEdits",
            };
            cmd.args(["--permission-mode", perm_mode]);
            cmd.args(["--add-dir", &add_dir]);
            for dir in input.extra_add_dirs {
                cmd.args(["--add-dir", &dir.to_string_lossy()]);
            }
            // Comma-joined: both flags would otherwise swallow following arguments.
            if !input.allowed_tools.is_empty() {
                cmd.args(["--allowedTools", &input.allowed_tools.join(",")]);
            }
            if !input.denied_tools.is_empty() {
                cmd.args(["--disallowedTools", &input.denied_tools.join(",")]);
            }
            // Passing any server makes Claude wait for all of them, so an empty
            // list is left out and the wait is capped when there is one.
            if lists_servers(input.mcp_cfg_path) {
                cmd.args(["--mcp-config", &input.mcp_cfg_path.to_string_lossy()]);
                if std::env::var_os("MCP_TIMEOUT").is_none() {
                    cmd.env("MCP_TIMEOUT", "15000");
                }
            }
            cmd.stdin(Stdio::piped());
            stdin_data = Some(input.prompt.to_string());
        }
        "agy" => {
            json_stream = true;
            // `--print=` keeps the flag from swallowing the next argument.
            cmd.args(["--print=", "--input-format", "stream-json", "--output-format", "stream-json"]);
            if !input.model.is_empty() && input.model != "auto" {
                cmd.args(["--model", input.model]);
            }
            if !input.resume.is_empty() {
                cmd.args(["--conversation", input.resume]);
            }
            let agy_mode = match input.mode {
                "plan" => "plan",
                "auto" => "auto",
                _ => "accept-edits",
            };
            cmd.args(["--mode", agy_mode]);
            if let Some(settings_json) = build_agy_settings(input.mode, input.allowed_mcp_servers) {
                cmd.args(["--settings", &settings_json]);
            }
            cmd.args(["--add-dir", &add_dir]);
            for dir in input.extra_add_dirs {
                cmd.args(["--add-dir", &dir.to_string_lossy()]);
            }
            cmd.stdin(Stdio::piped());
            let message = serde_json::json!({ "event": "user", "message": { "content": input.prompt } });
            stdin_data = Some(format!("{message}\n"));
        }
        "gemini_cli" => {
            let approval = if input.mode == "plan" { "plan" } else { "auto_edit" };
            cmd.args(["--approval-mode", approval]);
            cmd.args(["--include-directories", &add_dir]);
            for dir in input.extra_add_dirs {
                cmd.args(["--include-directories", &dir.to_string_lossy()]);
            }
            if !input.model.is_empty() && input.model != "auto" {
                cmd.args(["-m", input.model]);
            }
            cmd.stdin(Stdio::piped());
            stdin_data = Some(input.prompt.to_string());
        }
        "codex" => {
            let sandbox = if input.mode == "plan" {
                "read-only"
            } else {
                "workspace-write"
            };
            cmd.args(["exec", "--skip-git-repo-check", "--sandbox", sandbox]);
            if !input.model.is_empty() && input.model != "auto" {
                cmd.args(["-m", input.model]);
            }
            cmd.args(["--add-dir", &add_dir]);
            for dir in input.extra_add_dirs {
                cmd.args(["--add-dir", &dir.to_string_lossy()]);
            }
            for a in input.attachments {
                if a.kind == "image" {
                    cmd.arg(format!("--image={}", a.path));
                }
            }
            cmd.arg("-");
            cmd.stdin(Stdio::piped());
            stdin_data = Some(input.prompt.to_string());
        }
        "opencode" => {
            cmd.arg("run");
            if !input.model.is_empty() && input.model != "auto" {
                cmd.args(["-m", input.model]);
            }
            if input.mode == "plan" {
                cmd.args(["--agent", "plan"]);
            }
            for a in input.attachments {
                cmd.arg(format!("--file={}", a.path));
            }
            let prompt_arg = if batch {
                flatten_for_batch(input.prompt)
            } else {
                input.prompt.to_string()
            };
            cmd.arg(prompt_arg);
            cmd.stdin(Stdio::null());
        }
        _ => {
            cmd.stdin(Stdio::null());
        }
    }

    PreparedCommand {
        cmd,
        stdin_data,
        json_stream,
    }
}

/// Runs one prompt to completion and returns the reply, for internal jobs such
/// as compaction. `on_spawn` receives the process id so the job can be cancelled.
pub fn run_once(input: &RunInput<'_>, on_spawn: impl FnOnce(u32)) -> Option<String> {
    use std::io::Write;
    let mut prepared = build_command(input);
    let mut child = prepared.cmd.spawn().ok()?;
    on_spawn(child.id());
    if let (Some(data), Some(mut stdin)) = (prepared.stdin_data.take(), child.stdin.take()) {
        std::thread::spawn(move || {
            let _ = stdin.write_all(data.as_bytes());
        });
    }
    let output = child.wait_with_output().ok()?;
    let mut state = StreamState::default();
    for line in String::from_utf8_lossy(&output.stdout).lines() {
        state.feed_line(input.provider, line);
    }
    let text = state.final_text();
    (output.status.success() && !state.is_error && !text.is_empty()).then_some(text)
}

#[derive(Debug, Clone, PartialEq)]
pub enum StreamEvent {
    Text(String),
    Step(Step),
    /// Tokens now in the model's context window.
    Context(i64),
}

#[derive(Debug, Default)]
pub struct StreamState {
    pub text: String,
    pub result_text: Option<String>,
    pub input_tokens: i64,
    pub output_tokens: i64,
    pub cost_usd: f64,
    /// Usage of each model request, for showing it while the turn runs.
    meter: Meter,
    /// The closing figure, once the CLI has given it.
    final_usage: Option<Tokens>,
    /// What the last model request held plus its reply: the real context size.
    /// `input_tokens` is summed over every step of a turn, so it is not this.
    pub context_tokens: i64,
    /// The model's window, when the CLI says.
    pub context_window: i64,
    pub session_id: Option<String>,
    model: String,
    pub is_error: bool,
    /// The CLI sent its closing event; anything after it is not part of the turn.
    pub finished: bool,
    pub agy_conversation_id: Option<String>,
    pub inline_images: Vec<(String, Vec<u8>)>,
    read_tool_ids: HashSet<String>,
    /// Text and steps in the order they happened.
    pub timeline: Timeline,
    /// The thinking block being streamed, and how many there have been.
    thought: String,
    thoughts: u32,
    /// Files as they were before an edit, for CLIs that report only the path.
    before: HashMap<String, Option<String>>,
}

impl StreamState {
    fn say(&mut self, chunk: &str, events: &mut Vec<StreamEvent>) {
        self.close_thought(events);
        self.text.push_str(chunk);
        self.timeline.text(chunk);
        events.push(StreamEvent::Text(chunk.to_string()));
    }

    fn step(&mut self, step: Step, events: &mut Vec<StreamEvent>) {
        self.timeline.step(step.clone());
        events.push(StreamEvent::Step(step));
    }

    fn think(&mut self, delta: &str, events: &mut Vec<StreamEvent>) {
        // Enough to show what it was about; the rest only costs memory.
        if self.thought.len() > 1_500 {
            return;
        }
        if self.thought.is_empty() {
            self.thoughts += 1;
        }
        self.thought.push_str(delta);
        let step = Step {
            id: format!("thought-{}", self.thoughts),
            tool: "Thinking".into(),
            kind: "thinking".into(),
            title: "Thinking".into(),
            detail: self.thought.clone(),
            ..Default::default()
        };
        self.step(step, events);
    }

    fn close_thought(&mut self, events: &mut Vec<StreamEvent>) {
        if self.thought.is_empty() {
            return;
        }
        self.thought.clear();
        let id = format!("thought-{}", self.thoughts);
        if let Some(mut step) = self.timeline.find(&id).cloned() {
            step.done = true;
            self.step(step, events);
        }
    }

    fn set_context(&mut self, usage: &Value, events: &mut Vec<StreamEvent>) {
        let n = |key: &str| usage.get(key).and_then(Value::as_i64).unwrap_or(0);
        let total = n("input_tokens")
            + n("cache_read_input_tokens")
            + n("cache_creation_input_tokens")
            + n("cache_read_tokens")
            + n("output_tokens");
        if total > 0 && total != self.context_tokens {
            self.context_tokens = total;
            events.push(StreamEvent::Context(total));
        }
    }

    pub fn feed_line(&mut self, provider: &str, line: &str) -> Vec<StreamEvent> {
        match provider {
            "claude_code" => self.feed_claude(line),
            "agy" => self.feed_agy(line),
            _ => {
                let mut chunk = String::with_capacity(line.len() + 1);
                chunk.push_str(line);
                chunk.push('\n');
                let mut events = Vec::new();
                self.say(&chunk, &mut events);
                events
            }
        }
    }

    /// What the provider has reported so far, or `None` if it has not said.
    pub fn usage(&self) -> Option<Usage> {
        match self.final_usage {
            Some(tokens) => Some(Usage {
                tokens,
                cost_usd: (self.cost_usd > 0.0).then_some(self.cost_usd),
                source: Source::Final,
            }),
            None => self.meter.total().map(|tokens| Usage { tokens, cost_usd: None, source: Source::Reported }),
        }
    }

    pub fn final_text(&self) -> String {
        if let Some(ref r) = self.result_text
            && !r.trim().is_empty()
        {
            return r.trim().to_string();
        }
        self.text.trim().to_string()
    }

    fn feed_claude(&mut self, line: &str) -> Vec<StreamEvent> {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            return Vec::new();
        }
        let Ok(val) = serde_json::from_str::<Value>(trimmed) else {
            return Vec::new();
        };
        let mut events = Vec::new();
        match val.get("type").and_then(Value::as_str).unwrap_or_default() {
            // A sub-agent's inner messages are not part of this reply.
            "stream_event" | "assistant" if val.get("parent_tool_use_id").is_some_and(|p| !p.is_null()) => {}
            "system" if val["subtype"] == "init" => {
                self.session_id = val["session_id"].as_str().map(String::from);
                self.model = val["model"].as_str().unwrap_or_default().to_string();
            }
            "stream_event" => {
                match val.pointer("/event/type").and_then(Value::as_str) {
                    Some("message_start") => {
                        if let Some(message) = val.pointer("/event/message") {
                            let id = message["id"].as_str().unwrap_or_default();
                            self.meter.record(id, Tokens::parse(&message["usage"]));
                        }
                    }
                    Some("message_delta") => {
                        if let Some(usage) = val.pointer("/event/usage") {
                            self.meter.record_current(Tokens::parse(usage));
                            if usage.get("input_tokens").is_some() {
                                self.set_context(usage, &mut events);
                            }
                        }
                    }
                    _ => {}
                }
                // Two text blocks with nothing between them still read as two.
                if val.pointer("/event/content_block/type").and_then(Value::as_str) == Some("text")
                    && matches!(self.timeline.parts.last(), Some(Part::Text { text }) if !text.ends_with('\n'))
                {
                    self.say("\n\n", &mut events);
                }
                if let Some(delta) = val
                    .pointer("/event/delta/text")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                {
                    self.say(delta, &mut events);
                } else if let Some(thinking) = val
                    .pointer("/event/delta/thinking")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                {
                    self.think(thinking, &mut events);
                }
            }
            "assistant" => {
                // A later `message_delta` has the final output count.
                if let Some(usage) = val.pointer("/message/usage") {
                    self.set_context(usage, &mut events);
                    match val.pointer("/message/id").and_then(Value::as_str) {
                        Some(id) => self.meter.record(id, Tokens::parse(usage)),
                        None => self.meter.record_current(Tokens::parse(usage)),
                    }
                }
                if let Some(blocks) = val.pointer("/message/content").and_then(Value::as_array) {
                    for block in blocks {
                        if block.get("type").and_then(Value::as_str) == Some("tool_use") {
                            let name = block.get("name").and_then(Value::as_str).unwrap_or("tool");
                            let id = block.get("id").and_then(Value::as_str).unwrap_or(name);
                            if name == "Read" {
                                self.read_tool_ids.insert(id.to_string());
                            }
                            self.close_thought(&mut events);
                            let step = timeline::step_for(id, name, block.get("input").unwrap_or(&Value::Null));
                            self.step(step, &mut events);
                        }
                    }
                }
            }
            "user" => {
                if let Some(blocks) = val.pointer("/message/content").and_then(Value::as_array) {
                    for block in blocks {
                        if block.get("type").and_then(Value::as_str) != Some("tool_result") {
                            continue;
                        }
                        let tool_id = block.get("tool_use_id").and_then(Value::as_str).unwrap_or_default();
                        let content = &block["content"];
                        let items = content.as_array().map(Vec::as_slice).unwrap_or_default();
                        let mut images = Vec::new();
                        // What `Read` shows back is the user's own input, not an output.
                        if !self.read_tool_ids.contains(tool_id) {
                            for item in items {
                                if item.get("type").and_then(Value::as_str) == Some("image")
                                    && let Some(data) = item.pointer("/source/data").and_then(Value::as_str)
                                    && let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(data)
                                {
                                    let ext = match item.pointer("/source/media_type").and_then(Value::as_str) {
                                        Some("image/jpeg") => "jpg",
                                        Some("image/webp") => "webp",
                                        Some("image/gif") => "gif",
                                        _ => "png",
                                    };
                                    let name = format!("output-{}.{ext}", self.inline_images.len() + 1);
                                    images.push(name.clone());
                                    self.inline_images.push((name, bytes));
                                }
                            }
                        }
                        if let Some(mut step) = self.timeline.find(tool_id).cloned() {
                            step.done = true;
                            step.failed = block.get("is_error").and_then(Value::as_bool).unwrap_or(false);
                            step.images.extend(images);
                            if step.kind == "command" || step.failed {
                                let output = content.as_str().map(String::from).unwrap_or_else(|| {
                                    items.iter().filter_map(|c| c["text"].as_str()).collect::<Vec<_>>().join("\n")
                                });
                                step.output = timeline::clip(output.trim(), 2_000);
                            }
                            self.step(step, &mut events);
                        }
                    }
                }
            }
            "result" => {
                if let Some(res) = val.get("result").and_then(Value::as_str) {
                    self.result_text = Some(res.to_string());
                }
                if let Some(usage) = val.get("usage") {
                    let tokens = Tokens::parse(usage);
                    self.input_tokens = tokens.input;
                    self.output_tokens = tokens.output;
                    self.final_usage = (!tokens.is_empty()).then_some(tokens);
                }
                if let Some(models) = val.get("modelUsage").and_then(Value::as_object) {
                    // Helper calls use smaller models, so prefer the chat's own.
                    let window = |m: &Value| m["contextWindow"].as_i64().unwrap_or(0);
                    self.context_window = models
                        .get(&self.model)
                        .map(window)
                        .or_else(|| models.values().map(window).max())
                        .unwrap_or(0);
                }
                self.cost_usd = val.get("total_cost_usd").and_then(Value::as_f64).unwrap_or(0.0);
                self.is_error = val.get("is_error").and_then(Value::as_bool).unwrap_or(false);
                // Not every result answers the prompt: a background command left over
                // from an earlier run is reported first, as a turn of its own.
                let by_task = val.pointer("/origin/kind").and_then(Value::as_str) == Some("task-notification");
                let silent = val.pointer("/usage/output_tokens").and_then(Value::as_i64).unwrap_or(0) == 0
                    && self.final_text().is_empty()
                    && !self.timeline.parts.iter().any(|p| matches!(p, Part::Step(s) if s.kind != "thinking"));
                self.finished = self.is_error || !(by_task || silent);
                if !self.finished {
                    self.result_text = None;
                    self.final_usage = None;
                }
            }
            _ => {}
        }
        events
    }

    /// `agy` reports a tool twice (started, then done) with its path or command
    /// but never the file contents, so changed lines are counted from disk.
    fn agy_step(&mut self, tool: &str, body: &Value) -> Step {
        let index = body.get("step_index").and_then(Value::as_i64).unwrap_or_default();
        let id = format!("agy-{index}");
        let info = &body["tool_info"];
        let mut step = timeline::step_for(&id, tool, &info["parameters"]);
        step.done = body.get("state").and_then(Value::as_str).is_none_or(|s| s != "ACTIVE");
        if step.kind == "command" {
            step.output = timeline::clip(info["output"].as_str().unwrap_or_default().trim(), 2_000);
        }
        if matches!(step.kind.as_str(), "edit" | "create") && Path::new(&step.path).is_absolute() {
            let read = || {
                let small = std::fs::metadata(&step.path).is_ok_and(|m| m.len() < 1_000_000);
                small.then(|| std::fs::read_to_string(&step.path).ok()).flatten()
            };
            if !step.done {
                let old = read();
                step.kind = if old.is_some() { "edit".into() } else { "create".into() };
                self.before.insert(id, old);
            } else if let Some(old) = self.before.remove(&id) {
                step.kind = if old.is_some() { "edit".into() } else { "create".into() };
                (step.added, step.removed) =
                    timeline::line_changes(old.as_deref().unwrap_or_default(), &read().unwrap_or_default());
            }
        }
        step
    }

    fn feed_agy(&mut self, line: &str) -> Vec<StreamEvent> {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            return Vec::new();
        }
        let Ok(val) = serde_json::from_str::<Value>(trimmed) else {
            return Vec::new();
        };
        let mut events = Vec::new();
        let kind = val
            .get("event")
            .or_else(|| val.get("type"))
            .and_then(Value::as_str)
            .unwrap_or_default();
        match kind {
            "init" => {
                if let Some(cid) = val
                    .get("conversation_id")
                    .or_else(|| val.pointer("/init/conversation_id"))
                    .and_then(Value::as_str)
                {
                    self.agy_conversation_id = Some(cid.to_string());
                    self.session_id = Some(cid.to_string());
                }
            }
            "step_update" => {
                let body = val.get("step_update").unwrap_or(&val);
                if self.agy_conversation_id.is_none()
                    && let Some(cid) = body.get("conversation_id").and_then(Value::as_str)
                {
                    self.agy_conversation_id = Some(cid.to_string());
                    self.session_id = Some(cid.to_string());
                }
                // Per request; the closing `result` sums every turn of the session.
                if let Some(usage) = body.get("usage") {
                    self.set_context(usage, &mut events);
                    let index = body.get("step_index").and_then(Value::as_i64).unwrap_or_default();
                    self.meter.record(&index.to_string(), Tokens::parse(usage));
                }
                let step_type = body.get("step_type").and_then(Value::as_str).unwrap_or_default();
                if step_type == "agent_response" {
                    if let Some(delta) = body.get("text_delta").and_then(Value::as_str).filter(|s| !s.is_empty()) {
                        self.say(delta, &mut events);
                    }
                    if let Some(thought) = body
                        .get("thinking_delta")
                        .or_else(|| body.get("thought_delta"))
                        .and_then(Value::as_str)
                        .filter(|s| !s.is_empty())
                    {
                        self.think(thought, &mut events);
                    }
                } else if step_type == "tool"
                    && let Some(tool) = body.get("tool_name").and_then(Value::as_str).filter(|s| !s.is_empty())
                {
                    self.close_thought(&mut events);
                    let step = self.agy_step(tool, body);
                    self.step(step, &mut events);
                }
            }
            "result" => {
                let body = val.get("result").unwrap_or(&val);
                if let Some(resp) = body.get("response").and_then(Value::as_str) {
                    self.result_text = Some(resp.to_string());
                }
                if let Some(status) = body.get("status").and_then(Value::as_str)
                    && status.eq_ignore_ascii_case("error")
                {
                    self.is_error = true;
                }
                // `result` counts the whole session, so this turn's own requests win.
                let tokens = self.meter.total().or_else(|| body.get("usage").map(Tokens::parse));
                if let Some(tokens) = tokens.filter(|t| !t.is_empty()) {
                    self.input_tokens = tokens.input;
                    self.output_tokens = tokens.output;
                    self.final_usage = Some(tokens);
                }
                self.finished = true;
            }
            _ => {}
        }
        events
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn usage_is_reported_while_a_turn_runs_and_replaced_by_the_closing_figure() {
        let mut s = StreamState::default();
        assert!(s.usage().is_none());
        for (id, output) in [("m1", 40), ("m2", 9)] {
            s.feed_line("claude_code", &format!(r#"{{"type":"stream_event","event":{{"type":"message_start","message":{{"id":"{id}","usage":{{"input_tokens":2,"cache_read_input_tokens":100,"output_tokens":1}}}}}}}}"#));
            s.feed_line("claude_code", &format!(r#"{{"type":"stream_event","event":{{"type":"message_delta","usage":{{"output_tokens":{output}}}}}}}"#));
            // The same request again, as the finished message.
            s.feed_line("claude_code", &format!(r#"{{"type":"assistant","message":{{"id":"{id}","usage":{{"input_tokens":2,"cache_read_input_tokens":100,"output_tokens":1}},"content":[]}}}}"#));
        }
        let live = s.usage().unwrap();
        assert_eq!((live.source, live.tokens.input, live.tokens.cached, live.tokens.output), (Source::Reported, 204, 200, 49));
        assert_eq!(live.cost_usd, None);
        s.feed_line("claude_code", r#"{"type":"result","usage":{"input_tokens":4,"cache_read_input_tokens":200,"output_tokens":55},"total_cost_usd":0.02}"#);
        let done = s.usage().unwrap();
        assert_eq!((done.source, done.tokens.input, done.tokens.output, done.cost_usd), (Source::Final, 204, 55, Some(0.02)));

        // `agy` closes with the whole session's count; this turn's requests win.
        let mut a = StreamState::default();
        a.feed_line("agy", r#"{"event":"step_update","step_update":{"step_index":1,"usage":{"input_tokens":30,"output_tokens":3}}}"#);
        a.feed_line("agy", r#"{"event":"result","result":{"usage":{"input_tokens":9000,"output_tokens":800}}}"#);
        assert_eq!((a.input_tokens, a.output_tokens), (30, 3));
    }

    #[test]
    fn splits_claude_model_and_effort() {
        assert_eq!(split_claude_model("sonnet:high"), ("sonnet", Some("high")));
        assert_eq!(split_claude_model("haiku"), ("haiku", None));
        assert_eq!(split_claude_model("opus:"), ("opus", None));
    }

    #[test]
    fn builds_agy_session_permission_settings() {
        let auto = build_agy_settings("auto", &[]).unwrap();
        assert!(auto.contains("command(*)"));
        assert!(auto.contains("mcp(*)"));

        assert!(build_agy_settings("plan", &["monolith".into()]).is_none());

        let chat = build_agy_settings("chat", &["monolith".into()]).unwrap();
        assert!(chat.contains("mcp(monolith)"));
        assert!(chat.contains("mcp(monolith/*)"));
        assert!(!chat.contains("command(*)"));
    }

    #[test]
    fn parses_claude_stream_and_skips_read_images() {
        let mut s = StreamState::default();
        assert_eq!(
            s.feed_line(
                "claude_code",
                r#"{"type":"stream_event","event":{"delta":{"text":"Hi "}}}"#,
            ),
            vec![StreamEvent::Text("Hi ".into())]
        );
        assert_eq!(
            s.feed_line(
                "claude_code",
                r#"{"type":"assistant","message":{"content":[{"type":"tool_use","id":"t1","name":"Read"},{"type":"tool_use","id":"t2","name":"Generate"}]}}"#,
            ),
            vec![
                StreamEvent::Step(timeline::step_for("t1", "Read", &Value::Null)),
                StreamEvent::Step(timeline::step_for("t2", "Generate", &Value::Null)),
            ]
        );
        // Image from Read should be ignored; image from Generate should be kept.
        s.feed_line(
            "claude_code",
            r#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t1","content":[{"type":"image","source":{"media_type":"image/png","data":"AA=="}}]}]}}"#,
        );
        assert!(s.inline_images.is_empty());

        s.feed_line(
            "claude_code",
            r#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t2","content":[{"type":"image","source":{"media_type":"image/png","data":"AA=="}}]}]}}"#,
        );
        assert_eq!(s.inline_images.len(), 1);

        s.feed_line(
            "claude_code",
            r#"{"type":"result","result":"Hi there","usage":{"input_tokens":10,"output_tokens":5},"total_cost_usd":0.01,"is_error":false}"#,
        );
        assert_eq!(s.final_text(), "Hi there");
        assert_eq!(s.input_tokens, 10);
        assert_eq!(s.output_tokens, 5);
    }

    #[test]
    fn measures_context_from_the_last_request_not_the_turn_total() {
        let mut s = StreamState::default();
        s.feed_line("claude_code", r#"{"type":"system","subtype":"init","session_id":"s1","model":"big"}"#);
        s.feed_line("claude_code", r#"{"type":"assistant","message":{"usage":{"input_tokens":2,"cache_creation_input_tokens":100,"cache_read_input_tokens":1000,"output_tokens":10},"content":[]}}"#);
        assert_eq!(
            s.feed_line("claude_code", r#"{"type":"stream_event","event":{"type":"message_delta","usage":{"input_tokens":2,"cache_read_input_tokens":2000,"output_tokens":50}}}"#),
            vec![StreamEvent::Context(2052)]
        );
        s.feed_line("claude_code", r#"{"type":"result","usage":{"input_tokens":4,"cache_read_input_tokens":3000},"modelUsage":{"small":{"contextWindow":200000},"big":{"contextWindow":1000000}}}"#);
        assert_eq!((s.context_tokens, s.context_window, s.session_id.as_deref()), (2052, 1_000_000, Some("s1")));
    }

    #[test]
    fn keeps_reading_past_a_leftover_task_turn() {
        let mut s = StreamState::default();
        s.feed_line("claude_code", r#"{"type":"result","result":"","usage":{"input_tokens":12},"is_error":false}"#);
        assert!(!s.finished);
        s.feed_line(
            "claude_code",
            r#"{"type":"result","result":"The task stopped.","origin":{"kind":"task-notification"},"is_error":false}"#,
        );
        assert!(!s.finished);
        s.feed_line("claude_code", r#"{"type":"stream_event","event":{"delta":{"text":"Hello"}}}"#);
        s.feed_line("claude_code", r#"{"type":"result","result":"Hello","is_error":false}"#);
        assert!(s.finished);
        assert_eq!(s.final_text(), "Hello");
    }

    #[test]
    fn parses_agy_stream() {
        let mut s = StreamState::default();
        s.feed_line("agy", r#"{"event":"init","conversation_id":"abc-123","init":{"model":"gemini-4-hydrogen-medium"}}"#);
        assert_eq!(s.agy_conversation_id.as_deref(), Some("abc-123"));
        let started = r#"{"event":"step_update","step_update":{"step_index":2,"state":"ACTIVE","step_type":"tool","tool_name":"run_command","tool_info":{"parameters":{"CommandLine":"dir"}}}}"#;
        s.feed_line("agy", started);
        s.feed_line("agy", &started.replace("ACTIVE", "DONE"));
        // Started and done are one step.
        assert_eq!(s.timeline.parts.len(), 1);
        assert!(matches!(&s.timeline.parts[0], Part::Step(step) if step.done && step.title == "dir"));
        assert_eq!(
            s.feed_line("agy", r#"{"event":"step_update","step_update":{"step_type":"agent_response","text_delta":"Done"}}"#),
            vec![StreamEvent::Text("Done".into())]
        );
        s.feed_line("agy", r#"{"event":"result","result":{"status":"SUCCESS","response":"Done.","usage":{"input_tokens":4,"output_tokens":2}}}"#);
        assert_eq!(s.final_text(), "Done.");
        assert_eq!(s.input_tokens, 4);
        assert_eq!(s.output_tokens, 2);
    }
}
