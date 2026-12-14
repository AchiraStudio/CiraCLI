use super::service::{McpServer, McpUpsertInput, ALL_TARGETS};
use crate::app::errors::{AppError, AppResult};
use crate::providers::discovery;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveredMcp {
    pub name: String,
    pub transport: String,
    pub command: String,
    pub args: Vec<String>,
    pub url: String,
    pub env_keys: Vec<String>,
    pub source_cli: String,
    pub source_path: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncReportItem {
    pub target: String,
    pub path: String,
    pub server_count: usize,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpSyncPreviewItem {
    pub target: String,
    pub path: String,
    pub file_exists: bool,
    pub servers_to_write: Vec<String>,
    pub conflicts: Vec<String>,
    pub note: String,
}

fn home_dir() -> Option<PathBuf> {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from)
}

/// claude.ai connectors are signed in through the Claude account, so their URLs
/// are useless to any config CiraCLI could write.
pub fn is_account_connector(name: &str) -> bool {
    name.starts_with("claude.ai ")
}

/// Claude Code's tool namespace for a server, e.g. `mcp__claude_ai_Gmail`.
pub fn claude_tool_prefix(name: &str) -> String {
    let clean: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
        .collect();
    format!("mcp__{clean}")
}

/// `(allowed, denied)` tool rules for one headless Claude Code run. Without an
/// allow rule every MCP call is refused, because nobody can answer the prompt.
pub fn claude_tool_rules(servers: &[McpServer], mode: &str) -> (Vec<String>, Vec<String>) {
    let (mut allowed, mut denied) = (Vec::new(), Vec::new());
    for s in servers {
        let prefix = claude_tool_prefix(&s.name);
        if !s.enabled || !s.targets.iter().any(|t| t == "claude_code") {
            denied.push(prefix);
            continue;
        }
        denied.extend(s.blocked_tools.iter().map(|tool| format!("{prefix}__{tool}")));
        // Account connectors reach mail and documents: they stay behind Claude's own rules.
        if mode != "plan" && !is_account_connector(&s.name) {
            allowed.push(prefix);
        }
    }
    (allowed, denied)
}

/// Servers Claude Code already loads from the user's own settings.
fn claude_native_names() -> HashSet<String> {
    let Some(home) = home_dir() else { return HashSet::new() };
    existing_mcp_names_in_file(&home.join(".claude.json"), "claude_code")
}

/// Environment values defined in the CLIs' own config files. Imports keep only
/// `${KEY}` placeholders, so the real values are handed to the child process at
/// launch and never stored by CiraCLI.
pub fn source_env_values(project_root: Option<&Path>) -> BTreeMap<String, String> {
    let mut files = Vec::new();
    if let Some(home) = home_dir() {
        files.extend([".claude.json", ".gemini/config/mcp_config.json", ".gemini/settings.json"].map(|f| home.join(f)));
    }
    if let Some(root) = project_root {
        files.extend([".mcp.json", ".agents/mcp_config.json", ".gemini/settings.json"].map(|f| root.join(f)));
    }
    let mut values = BTreeMap::new();
    for file in files {
        let Ok(raw) = std::fs::read_to_string(file) else { continue };
        let Ok(json) = serde_json::from_str::<Value>(&raw) else { continue };
        let Some(servers) = json.get("mcpServers").and_then(Value::as_object) else { continue };
        for env in servers.values().filter_map(|s| s.get("env").and_then(Value::as_object)) {
            for (key, value) in env {
                if let Some(v) = value.as_str().filter(|v| !v.starts_with("${")) {
                    values.entry(key.clone()).or_insert_with(|| v.to_string());
                }
            }
        }
    }
    values
}

fn for_target<'a>(servers: &'a [McpServer], target: &str) -> Vec<&'a McpServer> {
    servers
        .iter()
        .filter(|s| s.enabled && s.targets.iter().any(|t| t == target))
        .collect()
}

fn build_agy_mcp_map(servers: &[&McpServer]) -> Map<String, Value> {
    let mut map = Map::new();
    for s in servers {
        let mut obj = Map::new();
        if s.transport == "stdio" {
            obj.insert("command".into(), json!(s.command));
            obj.insert("args".into(), json!(s.args));
            if !s.env.is_empty() {
                obj.insert("env".into(), json!(s.env));
            }
        } else {
            obj.insert("serverUrl".into(), json!(s.url));
        }
        map.insert(s.name.clone(), Value::Object(obj));
    }
    map
}

fn build_standard_mcp_map(servers: &[&McpServer]) -> Map<String, Value> {
    let mut map = Map::new();
    for s in servers {
        let mut obj = Map::new();
        if s.transport == "stdio" {
            obj.insert("command".into(), json!(s.command));
            obj.insert("args".into(), json!(s.args));
            if !s.env.is_empty() {
                obj.insert("env".into(), json!(s.env));
            }
        } else {
            obj.insert("type".into(), json!(s.transport));
            obj.insert("url".into(), json!(s.url));
        }
        map.insert(s.name.clone(), Value::Object(obj));
    }
    map
}

fn build_opencode_mcp_map(servers: &[&McpServer]) -> Map<String, Value> {
    let mut map = Map::new();
    for s in servers {
        let mut obj = Map::new();
        if s.transport == "stdio" {
            obj.insert("type".into(), json!("local"));
            let mut cmd = vec![s.command.clone()];
            cmd.extend(s.args.clone());
            obj.insert("command".into(), json!(cmd));
            if !s.env.is_empty() {
                obj.insert("environment".into(), json!(s.env));
            }
        } else {
            obj.insert("type".into(), json!("remote"));
            obj.insert("url".into(), json!(s.url));
        }
        obj.insert("enabled".into(), json!(true));
        map.insert(s.name.clone(), Value::Object(obj));
    }
    map
}

fn build_codex_toml(servers: &[&McpServer]) -> toml::Table {
    let mut root = toml::Table::new();
    let mut mcp_tbl = toml::Table::new();
    for s in servers {
        let mut entry = toml::Table::new();
        if s.transport == "stdio" {
            entry.insert("command".into(), toml::Value::String(s.command.clone()));
            let args: Vec<toml::Value> = s.args.iter().map(|a| toml::Value::String(a.clone())).collect();
            entry.insert("args".into(), toml::Value::Array(args));
            if !s.env.is_empty() {
                let mut env_tbl = toml::Table::new();
                for (k, v) in &s.env {
                    env_tbl.insert(k.clone(), toml::Value::String(v.clone()));
                }
                entry.insert("env".into(), toml::Value::Table(env_tbl));
            }
        } else {
            entry.insert("url".into(), toml::Value::String(s.url.clone()));
        }
        mcp_tbl.insert(s.name.clone(), toml::Value::Table(entry));
    }
    root.insert("mcp_servers".into(), toml::Value::Table(mcp_tbl));
    root
}

/// A server that cannot start would stall every run, since Claude waits for each
/// listed server before answering. A relative command belongs to one project.
fn launchable(server: &McpServer, root: Option<&Path>) -> Option<McpServer> {
    let mut server = server.clone();
    if server.transport == "stdio" && server.command.contains(['/', '\\']) {
        let path = Path::new(&server.command);
        let full = if path.is_relative() { root?.join(path) } else { path.to_path_buf() };
        if !full.is_file() {
            return None;
        }
        server.command = full.to_string_lossy().into_owned();
    }
    Some(server)
}

/// Writes CiraCLI's isolated launch-time MCP configs for every CLI inside `app_data_dir/mcp_configs/`.
/// `root` is the folder the run will work in.
pub fn write_launch_configs(
    base_dir: &Path,
    servers: &[McpServer],
    root: Option<&Path>,
) -> AppResult<Vec<SyncReportItem>> {
    let dir = base_dir.join("mcp_configs");
    std::fs::create_dir_all(&dir)?;
    let mut report = Vec::new();
    let native = claude_native_names();

    for target in ALL_TARGETS {
        let mut matched = for_target(servers, target);
        // Passing a server Claude already has would replace its full definition
        // (headers, env) with our trimmed copy.
        matched.retain(|s| {
            !is_account_connector(&s.name) && !(*target == "claude_code" && native.contains(&s.name))
        });
        let usable: Vec<McpServer> =
            matched.iter().filter_map(|s| launchable(s, root)).map(|s| super::secrets::placeholders(&s)).collect();
        let matched: Vec<&McpServer> = usable.iter().collect();
        let (file, content) = match *target {
            "agy" => (
                dir.join("agy-mcp.json"),
                serde_json::to_string_pretty(&json!({ "mcpServers": build_standard_mcp_map(&matched) }))
                    .unwrap_or_default(),
            ),
            "claude_code" => (
                dir.join("claude-mcp.json"),
                serde_json::to_string_pretty(&json!({ "mcpServers": build_standard_mcp_map(&matched) }))
                    .unwrap_or_default(),
            ),
            "gemini_cli" => (
                dir.join("gemini-settings.json"),
                serde_json::to_string_pretty(&json!({ "mcpServers": build_standard_mcp_map(&matched) }))
                    .unwrap_or_default(),
            ),
            "codex" => (
                dir.join("codex-mcp.toml"),
                toml::to_string_pretty(&build_codex_toml(&matched)).unwrap_or_default(),
            ),
            "opencode" => (
                dir.join("opencode-mcp.json"),
                serde_json::to_string_pretty(&json!({ "mcp": build_opencode_mcp_map(&matched) }))
                    .unwrap_or_default(),
            ),
            _ => continue,
        };
        std::fs::write(&file, content)?;
        report.push(SyncReportItem {
            target: (*target).to_string(),
            path: file.to_string_lossy().to_string(),
            server_count: matched.len(),
        });
    }
    Ok(report)
}

fn parse_mcp_object(obj: &Map<String, Value>, source_cli: &str, source_path: &str, out: &mut Vec<DiscoveredMcp>) {
    for (name, cfg) in obj {
        let Some(c) = cfg.as_object() else { continue };
        let url = c
            .get("url")
            .or_else(|| c.get("serverUrl"))
            .or_else(|| c.get("httpUrl"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let command = c.get("command").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let args = c
            .get("args")
            .and_then(|v| v.as_array())
            .map(|arr| arr.iter().filter_map(|x| x.as_str().map(String::from)).collect())
            .unwrap_or_default();
        let env_keys = c
            .get("env")
            .and_then(|v| v.as_object())
            .map(|e| e.keys().cloned().collect())
            .unwrap_or_default();
        let transport = if !url.is_empty() {
            c.get("type").and_then(|v| v.as_str()).unwrap_or("http").to_string()
        } else {
            "stdio".into()
        };
        if command.is_empty() && url.is_empty() {
            continue;
        }
        out.push(DiscoveredMcp {
            name: name.clone(),
            transport,
            command,
            args,
            url,
            env_keys,
            source_cli: source_cli.into(),
            source_path: source_path.into(),
        });
    }
}

fn parse_standard_json(path: &Path, key: &str, source_cli: &str, out: &mut Vec<DiscoveredMcp>) {
    let Ok(raw) = std::fs::read_to_string(path) else { return };
    let Ok(val) = serde_json::from_str::<Value>(&raw) else { return };
    let Some(obj) = val.get(key).and_then(|v| v.as_object()) else { return };
    parse_mcp_object(obj, source_cli, &path.to_string_lossy(), out);
}

fn parse_claude_user_json(path: &Path, out: &mut Vec<DiscoveredMcp>) {
    let Ok(raw) = std::fs::read_to_string(path) else { return };
    let Ok(val) = serde_json::from_str::<Value>(&raw) else { return };
    let path_str = path.to_string_lossy().to_string();
    if let Some(obj) = val.get("mcpServers").and_then(|v| v.as_object()) {
        parse_mcp_object(obj, "claude_code", &path_str, out);
    }
    if let Some(projects) = val.get("projects").and_then(|v| v.as_object()) {
        for (proj_path, proj_val) in projects {
            if let Some(obj) = proj_val.get("mcpServers").and_then(|v| v.as_object()) {
                let src = format!("{path_str} ({proj_path})");
                parse_mcp_object(obj, "claude_code", &src, out);
            }
        }
    }
}

fn parse_codex_toml(path: &Path, out: &mut Vec<DiscoveredMcp>) {
    let Ok(raw) = std::fs::read_to_string(path) else { return };
    let Ok(tbl) = raw.parse::<toml::Table>() else { return };
    let Some(servers) = tbl.get("mcp_servers").and_then(|v| v.as_table()) else { return };
    for (name, cfg) in servers {
        let Some(c) = cfg.as_table() else { continue };
        let command = c.get("command").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let url = c
            .get("url")
            .or_else(|| c.get("serverUrl"))
            .or_else(|| c.get("httpUrl"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let args = c
            .get("args")
            .and_then(|v| v.as_array())
            .map(|arr| arr.iter().filter_map(|x| x.as_str().map(String::from)).collect())
            .unwrap_or_default();
        let env_keys = c
            .get("env")
            .and_then(|v| v.as_table())
            .map(|e| e.keys().cloned().collect())
            .unwrap_or_default();
        let transport = if !url.is_empty() { "http" } else { "stdio" }.to_string();
        if command.is_empty() && url.is_empty() {
            continue;
        }
        out.push(DiscoveredMcp {
            name: name.clone(),
            transport,
            command,
            args,
            url,
            env_keys,
            source_cli: "codex".into(),
            source_path: path.to_string_lossy().to_string(),
        });
    }
}

/// Parse `agy mcp list` output (`NAME TYPE STATUS COMMAND/URL`).
pub fn discover_from_agy(out: &mut Vec<DiscoveredMcp>) {
    let Some(bin) = discovery::find_binary(&["agy.exe", "agy.cmd", "agy"]) else { return };
    let mut cmd = std::process::Command::new(bin);
    cmd.args(["mcp", "list"]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let Ok(res) = cmd.output() else { return };
    if !res.status.success() {
        return;
    }
    for line in String::from_utf8_lossy(&res.stdout).lines().skip(1) {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() < 4 {
            continue;
        }
        let name = parts[0].to_string();
        let transport = parts[1].to_string();
        let target_rest = parts[3..].to_vec();
        let (command, args, url) = if transport == "http" || transport == "sse" {
            (String::new(), Vec::new(), target_rest.join(" "))
        } else {
            let cmd_bin = target_rest.first().cloned().unwrap_or("").to_string();
            let args = target_rest.into_iter().skip(1).map(String::from).collect();
            (cmd_bin, args, String::new())
        };
        if command.is_empty() && url.is_empty() {
            continue;
        }
        out.push(DiscoveredMcp {
            name,
            transport,
            command,
            args,
            url,
            env_keys: Vec::new(),
            source_cli: "agy".into(),
            source_path: "agy mcp list".into(),
        });
    }
}

/// Parse `claude mcp list` output (`<name>: <url or command> - <status>`).
pub fn parse_claude_mcp_list_output(stdout: &str, out: &mut Vec<DiscoveredMcp>) {
    for line in stdout.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with("Checking ") || trimmed.starts_with("No MCP") {
            continue;
        }
        let Some((raw_name, rest)) = trimmed.split_once(": ") else { continue };
        let name = raw_name.trim().to_string();
        if name.is_empty() {
            continue;
        }
        // Strip trailing health suffix (` - ✔ Connected`, ` - ✗ ...`, etc.)
        let target = rest.rsplit_once(" - ").map(|(left, _)| left).unwrap_or(rest).trim();
        if target.is_empty() {
            continue;
        }
        let (transport, command, args, url) = if target.starts_with("http://") || target.starts_with("https://") {
            ("http".to_string(), String::new(), Vec::new(), target.to_string())
        } else {
            let parts: Vec<String> = target.split_whitespace().map(String::from).collect();
            let cmd_bin = parts.first().cloned().unwrap_or_default();
            let args = parts.into_iter().skip(1).collect();
            ("stdio".to_string(), cmd_bin, args, String::new())
        };
        if command.is_empty() && url.is_empty() {
            continue;
        }
        out.push(DiscoveredMcp {
            name,
            transport,
            command,
            args,
            url,
            env_keys: Vec::new(),
            source_cli: "claude_code".into(),
            source_path: "claude mcp list".into(),
        });
    }
}

pub fn discover_from_claude_cli(out: &mut Vec<DiscoveredMcp>) {
    let Some(bin) = discovery::find_binary(&["claude.exe", "claude.cmd", "claude"]) else { return };
    let mut cmd = std::process::Command::new(bin);
    cmd.env_remove("CLAUDECODE").args(["mcp", "list"]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let Ok(res) = cmd.output() else { return };
    if !res.status.success() {
        return;
    }
    parse_claude_mcp_list_output(&String::from_utf8_lossy(&res.stdout), out);
}

/// Read-only scan of existing CLI MCP definitions (global + optional project root).
/// `ask_clis` also runs `mcp list`, which starts every server to health-check it:
/// slow, so only on an explicit scan.
pub fn discover_from_clis(project_root: Option<&Path>, ask_clis: bool) -> Vec<DiscoveredMcp> {
    let mut out = Vec::new();
    if let Some(home) = home_dir() {
        parse_claude_user_json(&home.join(".claude.json"), &mut out);
        parse_standard_json(&home.join(".claude/settings.json"), "mcpServers", "claude_code", &mut out);
        parse_standard_json(&home.join(".claude/settings.local.json"), "mcpServers", "claude_code", &mut out);
        parse_standard_json(&home.join(".gemini/config/mcp_config.json"), "mcpServers", "agy", &mut out);
        parse_standard_json(&home.join(".gemini/settings.json"), "mcpServers", "gemini_cli", &mut out);
        parse_codex_toml(&home.join(".codex/config.toml"), &mut out);
        parse_standard_json(&home.join(".config/opencode/opencode.json"), "mcp", "opencode", &mut out);
    }
    if let Some(root) = project_root {
        parse_standard_json(&root.join(".agents/mcp_config.json"), "mcpServers", "agy", &mut out);
        parse_standard_json(&root.join(".mcp.json"), "mcpServers", "claude_code", &mut out);
        parse_standard_json(&root.join(".claude/settings.local.json"), "mcpServers", "claude_code", &mut out);
        parse_standard_json(&root.join(".gemini/settings.json"), "mcpServers", "gemini_cli", &mut out);
        parse_codex_toml(&root.join(".codex/config.toml"), &mut out);
        parse_standard_json(&root.join("opencode.json"), "mcp", "opencode", &mut out);
    }
    if ask_clis {
        discover_from_agy(&mut out);
        discover_from_claude_cli(&mut out);
    }

    // Deduplicate by (source_cli, name) so config-file entries win over CLI list entries.
    let mut seen = HashSet::new();
    out.retain(|d| seen.insert((d.source_cli.clone(), d.name.to_ascii_lowercase())));
    out
}

pub fn to_upsert(d: DiscoveredMcp) -> McpUpsertInput {
    let mut env = BTreeMap::new();
    for k in d.env_keys {
        env.insert(k.clone(), format!("${{{k}}}"));
    }
    McpUpsertInput {
        id: None,
        name: d.name,
        transport: d.transport,
        command: if d.command.is_empty() { None } else { Some(d.command) },
        args: Some(d.args),
        url: if d.url.is_empty() { None } else { Some(d.url) },
        env: Some(env),
        enabled: Some(true),
        targets: Some(ALL_TARGETS.iter().map(|s| s.to_string()).collect()),
        source_cli: Some(d.source_cli),
        description: Some(format!("Imported from {}", d.source_path)),
        tools_count: Some(0),
    }
}

fn merge_json_file(path: &Path, key: &str, new_map: Map<String, Value>) -> AppResult<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut root: Map<String, Value> = if path.exists() {
        let raw = std::fs::read_to_string(path)?;
        serde_json::from_str(&raw).map_err(|e| AppError::Invalid(format!("invalid JSON in {}: {e}", path.display())))?
    } else {
        Map::new()
    };
    let existing = root
        .entry(key)
        .or_insert_with(|| Value::Object(Map::new()));
    let Some(target_obj) = existing.as_object_mut() else {
        return Err(AppError::Invalid(format!("{} in {} is not an object", key, path.display())));
    };
    // A definition the user already has is richer than our copy: leave it alone.
    for (k, v) in new_map {
        target_obj.entry(k).or_insert(v);
    }
    std::fs::write(path, serde_json::to_string_pretty(&Value::Object(root)).unwrap_or_default())?;
    Ok(())
}

fn merge_codex_toml_file(path: &Path, servers: &[&McpServer]) -> AppResult<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut root: toml::Table = if path.exists() {
        let raw = std::fs::read_to_string(path)?;
        raw.parse::<toml::Table>()
            .map_err(|e| AppError::Invalid(format!("invalid TOML in {}: {e}", path.display())))?
    } else {
        toml::Table::new()
    };
    let generated = build_codex_toml(servers);
    let new_tbl = generated.get("mcp_servers").and_then(|v| v.as_table()).cloned().unwrap_or_default();
    let entry = root
        .entry("mcp_servers".to_string())
        .or_insert_with(|| toml::Value::Table(toml::Table::new()));
    let Some(target_tbl) = entry.as_table_mut() else {
        return Err(AppError::Invalid(format!("mcp_servers in {} is not a table", path.display())));
    };
    for (k, v) in new_tbl {
        target_tbl.entry(k).or_insert(v);
    }
    std::fs::write(path, toml::to_string_pretty(&root).unwrap_or_default())?;
    Ok(())
}

fn existing_mcp_names_in_file(path: &Path, target: &str) -> HashSet<String> {
    let mut names = HashSet::new();
    let Ok(raw) = std::fs::read_to_string(path) else { return names };
    if target == "codex" {
        if let Ok(tbl) = raw.parse::<toml::Table>()
            && let Some(servers) = tbl.get("mcp_servers").and_then(|v| v.as_table())
        {
            names.extend(servers.keys().cloned());
        }
        return names;
    }
    let key = if target == "opencode" { "mcp" } else { "mcpServers" };
    if let Ok(val) = serde_json::from_str::<Value>(&raw)
        && let Some(obj) = val.get(key).and_then(|v| v.as_object())
    {
        names.extend(obj.keys().cloned());
    }
    names
}

/// Preview what syncing MCP configs would touch and detect existing server name conflicts.
pub fn preview_sync_to_clis(
    servers: &[McpServer],
    scope: &str,
    project_root: Option<&Path>,
    targets: &[String],
) -> AppResult<Vec<McpSyncPreviewItem>> {
    let base: PathBuf = match scope {
        "project" => project_root
            .ok_or_else(|| AppError::Invalid("select a project before previewing project MCP configs".into()))?
            .to_path_buf(),
        "global" => home_dir().ok_or_else(|| AppError::Invalid("home directory not found".into()))?,
        _ => return Err(AppError::Invalid("scope must be 'project' or 'global'".into())),
    };
    let mut out = Vec::new();
    for target in targets {
        let mut matched = for_target(servers, target);
        matched.retain(|s| !is_account_connector(&s.name));
        let server_names: Vec<String> = matched.iter().map(|s| s.name.clone()).collect();
        match target.as_str() {
            "agy" => {
                if scope == "project" {
                    let path = base.join(".agents/mcp_config.json");
                    let existing = existing_mcp_names_in_file(&path, target);
                    let conflicts: Vec<String> = server_names
                        .iter()
                        .filter(|n| existing.contains(*n))
                        .cloned()
                        .collect();
                    let file_exists = path.exists();
                    let note = if !file_exists {
                        "Will create workspace Antigravity MCP config.".into()
                    } else if !conflicts.is_empty() {
                        format!("{} already defined there and left as they are.", conflicts.len())
                    } else {
                        "Will merge into existing .agents/mcp_config.json.".into()
                    };
                    out.push(McpSyncPreviewItem {
                        target: target.clone(),
                        path: path.to_string_lossy().to_string(),
                        file_exists,
                        servers_to_write: server_names,
                        conflicts,
                        note,
                    });
                } else if scope == "global" {
                    let existing = existing_mcp_names_in_file(&base.join(".gemini/config/mcp_config.json"), target);
                    let conflicts: Vec<String> =
                        server_names.iter().filter(|n| existing.contains(*n)).cloned().collect();
                    out.push(McpSyncPreviewItem {
                        target: target.clone(),
                        path: "agy mcp add (global CLI registry)".into(),
                        file_exists: true,
                        servers_to_write: server_names,
                        conflicts,
                        note: "Runs `agy mcp add` for servers agy does not have yet.".into(),
                    });
                }
            }
            "claude_code" | "gemini_cli" | "codex" | "opencode" => {
                let path = match target.as_str() {
                    "claude_code" => {
                        if scope == "project" { base.join(".mcp.json") } else { base.join(".claude.json") }
                    }
                    "gemini_cli" => base.join(".gemini/settings.json"),
                    "codex" => base.join(".codex/config.toml"),
                    "opencode" => {
                        if scope == "project" {
                            base.join("opencode.json")
                        } else {
                            base.join(".config/opencode/opencode.json")
                        }
                    }
                    _ => continue,
                };
                let existing = existing_mcp_names_in_file(&path, target);
                let conflicts: Vec<String> = server_names
                    .iter()
                    .filter(|n| existing.contains(*n))
                    .cloned()
                    .collect();
                let file_exists = path.exists();
                let note = if !file_exists {
                    "Will create a new config file.".into()
                } else if !conflicts.is_empty() {
                    format!("{} already defined there and left as they are.", conflicts.len())
                } else {
                    "Will merge into existing file without altering unrelated settings.".into()
                };
                out.push(McpSyncPreviewItem {
                    target: target.clone(),
                    path: path.to_string_lossy().to_string(),
                    file_exists,
                    servers_to_write: server_names,
                    conflicts,
                    note,
                });
            }
            _ => {}
        }
    }
    Ok(out)
}

/// Explicit user-triggered sync into project-local or global CLI config files.
pub fn sync_to_clis(
    servers: &[McpServer],
    scope: &str,
    project_root: Option<&Path>,
    targets: &[String],
) -> AppResult<Vec<SyncReportItem>> {
    let base: PathBuf = match scope {
        "project" => project_root
            .ok_or_else(|| AppError::Invalid("select a project before syncing project MCP configs".into()))?
            .to_path_buf(),
        "global" => home_dir().ok_or_else(|| AppError::Invalid("home directory not found".into()))?,
        _ => return Err(AppError::Invalid("scope must be 'project' or 'global'".into())),
    };

    let mut report = Vec::new();
    for target in targets {
        let mut matched = for_target(servers, target);
        matched.retain(|s| !is_account_connector(&s.name));
        match target.as_str() {
            "agy" => {
                if scope == "project" {
                    let path = base.join(".agents/mcp_config.json");
                    merge_json_file(&path, "mcpServers", build_agy_mcp_map(&matched))?;
                    report.push(SyncReportItem {
                        target: target.clone(),
                        path: path.to_string_lossy().to_string(),
                        server_count: matched.len(),
                    });
                } else if scope == "global" {
                    let bin = discovery::find_binary(&["agy.exe", "agy.cmd", "agy"])
                        .unwrap_or_else(|| "agy".into());
                    let mut synced_count = 0usize;
                    let existing = existing_mcp_names_in_file(&base.join(".gemini/config/mcp_config.json"), target);
                    for s in matched.iter().filter(|s| !existing.contains(&s.name)) {
                        let mut cmd = std::process::Command::new(&bin);
                        #[cfg(windows)]
                        {
                            use std::os::windows::process::CommandExt;
                            cmd.creation_flags(0x0800_0000);
                        }
                        let agy_type = if s.transport == "stdio" { "stdio" } else { "http" };
                        cmd.args(["mcp", "add", "--type", agy_type]);
                        for (k, v) in &s.env {
                            cmd.args(["--env", &format!("{k}={v}")]);
                        }
                        cmd.arg(&s.name);
                        if s.transport == "stdio" {
                            cmd.arg("--");
                            cmd.arg(&s.command);
                            cmd.args(&s.args);
                        } else {
                            cmd.arg(&s.url);
                        }
                        if cmd.output().is_ok_and(|o| o.status.success()) {
                            synced_count += 1;
                        }
                    }
                    report.push(SyncReportItem {
                        target: target.clone(),
                        path: "agy mcp add (global registry)".into(),
                        server_count: synced_count,
                    });
                }
            }
            "claude_code" => {
                let path = if scope == "project" { base.join(".mcp.json") } else { base.join(".claude.json") };
                merge_json_file(&path, "mcpServers", build_standard_mcp_map(&matched))?;
                report.push(SyncReportItem { target: target.clone(), path: path.to_string_lossy().to_string(), server_count: matched.len() });
            }
            "gemini_cli" => {
                let path = base.join(".gemini/settings.json");
                merge_json_file(&path, "mcpServers", build_standard_mcp_map(&matched))?;
                report.push(SyncReportItem { target: target.clone(), path: path.to_string_lossy().to_string(), server_count: matched.len() });
            }
            "codex" => {
                let path = base.join(".codex/config.toml");
                merge_codex_toml_file(&path, &matched)?;
                report.push(SyncReportItem { target: target.clone(), path: path.to_string_lossy().to_string(), server_count: matched.len() });
            }
            "opencode" => {
                let path = if scope == "project" {
                    base.join("opencode.json")
                } else {
                    base.join(".config/opencode/opencode.json")
                };
                merge_json_file(&path, "mcp", build_opencode_mcp_map(&matched))?;
                report.push(SyncReportItem { target: target.clone(), path: path.to_string_lossy().to_string(), server_count: matched.len() });
            }
            _ => {}
        }
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sync_merges_and_preserves_existing_settings() {
        let dir = std::env::temp_dir().join(format!("ciracli-mcp-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(".mcp.json"), r#"{"otherKey": 123, "mcpServers": {"keep": {"command": "echo"}}}"#).unwrap();

        let server = McpServer {
            id: "1".into(),
            name: "fetch".into(),
            transport: "stdio".into(),
            command: "uvx".into(),
            args: vec!["mcp-server-fetch".into()],
            url: "".into(),
            env: BTreeMap::new(),
            enabled: true,
            blocked_tools: Vec::new(),
            last_check: None,
            targets: vec!["claude_code".into(), "gemini_cli".into(), "codex".into(), "opencode".into()],
            source_cli: "ciracli".into(),
            description: "".into(),
            tools_count: 1,
            created_at: "".into(),
            updated_at: "".into(),
        };

        let rep = sync_to_clis(&[server], "project", Some(&dir), &["claude_code".into(), "codex".into()]).unwrap();
        assert_eq!(rep.len(), 2);

        let claude_json: Value = serde_json::from_str(&std::fs::read_to_string(dir.join(".mcp.json")).unwrap()).unwrap();
        assert_eq!(claude_json["otherKey"], 123);
        assert!(claude_json["mcpServers"]["keep"].is_object());
        assert_eq!(claude_json["mcpServers"]["fetch"]["command"], "uvx");

        let discovered = discover_from_clis(Some(&dir), false);
        assert!(discovered.iter().any(|d| d.name == "fetch" && d.source_cli == "codex"));
    }

    #[test]
    fn leaves_out_servers_that_cannot_start() {
        let server = |command: &str| McpServer {
            id: "1".into(),
            name: "s".into(),
            transport: "stdio".into(),
            command: command.into(),
            args: Vec::new(),
            url: String::new(),
            env: BTreeMap::new(),
            enabled: true,
            blocked_tools: Vec::new(),
            last_check: None,
            targets: Vec::new(),
            source_cli: String::new(),
            description: String::new(),
            tools_count: 0,
            created_at: String::new(),
            updated_at: String::new(),
        };
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        assert!(launchable(&server("uvx"), None).is_some());
        assert!(launchable(&server("bin/missing.exe"), Some(root)).is_none());
        assert!(launchable(&server("src/main.rs"), None).is_none());
        let found = launchable(&server("src/main.rs"), Some(root)).unwrap();
        assert!(Path::new(&found.command).is_absolute());
    }

    #[test]
    fn parses_claude_mcp_list() {
        let sample = "\
Checking MCP server health…

claude.ai Claude Docs: https://api.anthropic.com/v1/pages/mcp - ✔ Connected
blender: C:\\Users\\me\\.local\\bin\\uvx.EXE mcp-for-blender - ✔ Connected
";
        let mut out = Vec::new();
        parse_claude_mcp_list_output(sample, &mut out);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].name, "claude.ai Claude Docs");
        assert_eq!(out[0].transport, "http");
        assert_eq!(out[0].url, "https://api.anthropic.com/v1/pages/mcp");
        assert_eq!(out[1].name, "blender");
        assert_eq!(out[1].transport, "stdio");
        assert_eq!(out[1].args, vec!["mcp-for-blender"]);
    }
}
