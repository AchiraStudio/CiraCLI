use super::service::{McpServer, McpUpsertInput, ALL_TARGETS};
use crate::app::errors::{AppError, AppResult};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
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

fn home_dir() -> Option<PathBuf> {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from)
}

fn for_target<'a>(servers: &'a [McpServer], target: &str) -> Vec<&'a McpServer> {
    servers
        .iter()
        .filter(|s| s.enabled && s.targets.iter().any(|t| t == target))
        .collect()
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

/// Writes CiraCLI's isolated launch-time MCP configs for every CLI inside `app_data_dir/mcp_configs/`.
pub fn write_launch_configs(base_dir: &Path, servers: &[McpServer]) -> AppResult<Vec<SyncReportItem>> {
    let dir = base_dir.join("mcp_configs");
    std::fs::create_dir_all(&dir)?;
    let mut report = Vec::new();

    for target in ALL_TARGETS {
        let matched = for_target(servers, target);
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

fn parse_standard_json(path: &Path, key: &str, source_cli: &str, out: &mut Vec<DiscoveredMcp>) {
    let Ok(raw) = std::fs::read_to_string(path) else { return };
    let Ok(val) = serde_json::from_str::<Value>(&raw) else { return };
    let Some(obj) = val.get(key).and_then(|v| v.as_object()) else { return };
    for (name, cfg) in obj {
        let Some(c) = cfg.as_object() else { continue };
        let url = c.get("url").and_then(|v| v.as_str()).unwrap_or("").to_string();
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
            source_path: path.to_string_lossy().to_string(),
        });
    }
}

fn parse_codex_toml(path: &Path, out: &mut Vec<DiscoveredMcp>) {
    let Ok(raw) = std::fs::read_to_string(path) else { return };
    let Ok(tbl) = raw.parse::<toml::Table>() else { return };
    let Some(servers) = tbl.get("mcp_servers").and_then(|v| v.as_table()) else { return };
    for (name, cfg) in servers {
        let Some(c) = cfg.as_table() else { continue };
        let command = c.get("command").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let url = c.get("url").and_then(|v| v.as_str()).unwrap_or("").to_string();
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
    let mut cmd = std::process::Command::new("agy");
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

/// Read-only scan of existing CLI MCP definitions (global + optional project root).
pub fn discover_from_clis(project_root: Option<&Path>) -> Vec<DiscoveredMcp> {
    let mut out = Vec::new();
    discover_from_agy(&mut out);
    if let Some(home) = home_dir() {
        parse_standard_json(&home.join(".claude.json"), "mcpServers", "claude_code", &mut out);
        parse_standard_json(&home.join(".gemini/settings.json"), "mcpServers", "gemini_cli", &mut out);
        parse_codex_toml(&home.join(".codex/config.toml"), &mut out);
        parse_standard_json(&home.join(".config/opencode/opencode.json"), "mcp", "opencode", &mut out);
    }
    if let Some(root) = project_root {
        parse_standard_json(&root.join(".mcp.json"), "mcpServers", "claude_code", &mut out);
        parse_standard_json(&root.join(".gemini/settings.json"), "mcpServers", "gemini_cli", &mut out);
        parse_codex_toml(&root.join(".codex/config.toml"), &mut out);
        parse_standard_json(&root.join("opencode.json"), "mcp", "opencode", &mut out);
    }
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
    for (k, v) in new_map {
        target_obj.insert(k, v);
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
        target_tbl.insert(k, v);
    }
    std::fs::write(path, toml::to_string_pretty(&root).unwrap_or_default())?;
    Ok(())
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
        let matched = for_target(servers, target);
        match target.as_str() {
            "agy" => {
                if scope == "global" {
                    let mut synced_count = 0usize;
                    for s in &matched {
                        let mut cmd = std::process::Command::new("agy");
                        #[cfg(windows)]
                        {
                            use std::os::windows::process::CommandExt;
                            cmd.creation_flags(0x0800_0000);
                        }
                        cmd.args(["mcp", "add", "--type", &s.transport]);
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

        let discovered = discover_from_clis(Some(&dir));
        assert!(discovered.iter().any(|d| d.name == "fetch" && d.source_cli == "codex"));
    }
}
