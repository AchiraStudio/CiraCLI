use serde::Serialize;
use std::path::PathBuf;
use std::process::Command;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelOption {
    pub id: String,
    pub label: String,
    pub family: String,
    pub effort: Option<String>,
    pub context_limit: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderStatus {
    pub id: String,
    pub name: String,
    pub binary: String,
    pub installed: bool,
    pub path: Option<String>,
    pub default_model: String,
    pub models: Vec<ModelOption>,
    pub context_limit: i64,
    pub mcp_format: String,
    pub supports_effort: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuotaUsageItem {
    pub group: String,
    pub window: String,
    pub remaining_pct: i64,
    pub resets_at: Option<String>,
}

fn find_binary(names: &[&str]) -> Option<String> {
    let path_var = std::env::var_os("PATH").unwrap_or_default();
    let mut dirs: Vec<PathBuf> = std::env::split_paths(&path_var).collect();

    #[cfg(windows)]
    {
        if let Some(home) = std::env::var_os("USERPROFILE").map(PathBuf::from) {
            dirs.push(home.join(".local/bin"));
            dirs.push(home.join(".cargo/bin"));
        }
        if let Some(local) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) {
            dirs.push(local.join("agy/bin"));
        }
        if let Some(appdata) = std::env::var_os("APPDATA").map(PathBuf::from) {
            dirs.push(appdata.join("npm"));
        }
    }

    for dir in dirs {
        for name in names {
            let cand = dir.join(name);
            if cand.is_file() {
                return Some(cand.to_string_lossy().to_string());
            }
        }
    }
    None
}

fn infer_family_and_effort(id: &str, label: &str) -> (String, Option<String>) {
    let lower = id.to_ascii_lowercase();
    let family = if lower.contains("claude") {
        "Claude".to_string()
    } else if lower.contains("orchestrator") {
        "Orchestrator".to_string()
    } else if lower.contains("gemini") {
        "Gemini".to_string()
    } else if lower.contains("gpt") || lower.starts_with('o') {
        "Codex / GPT".to_string()
    } else {
        "General".to_string()
    };

    let effort = if let Some(start) = label.rfind('(') {
        if let Some(end) = label.rfind(')') {
            if end > start + 1 {
                Some(label[start + 1..end].trim().to_string())
            } else {
                None
            }
        } else {
            None
        }
    } else {
        None
    };

    (family, effort)
}

pub fn fetch_agy_models(bin: &str) -> Vec<ModelOption> {
    let mut cmd = Command::new(bin);
    cmd.arg("models");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let Ok(out) = cmd.output() else { return default_agy_models() };
    if !out.status.success() {
        return default_agy_models();
    }
    let mut parsed = Vec::new();
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with("Fetching") {
            continue;
        }
        let Some((id, label)) = trimmed.split_once('\t') else { continue };
        let id = id.trim().to_string();
        let label = label.trim().to_string();
        if id.is_empty() || label.is_empty() {
            continue;
        }
        let (family, effort) = infer_family_and_effort(&id, &label);
        let context_limit = if id.contains("claude") { 200_000 } else { 1_000_000 };
        parsed.push(ModelOption { id, label, family, effort, context_limit });
    }
    if parsed.is_empty() { default_agy_models() } else { parsed }
}

fn default_agy_models() -> Vec<ModelOption> {
    vec![
        ModelOption { id: "gemini-4-hydrogen-high".into(), label: "Gemini 4 Hydrogen (High)".into(), family: "Gemini".into(), effort: Some("High".into()), context_limit: 1_000_000 },
        ModelOption { id: "gemini-4-neon-high".into(), label: "Gemini 4 Neon (High)".into(), family: "Gemini".into(), effort: Some("High".into()), context_limit: 1_000_000 },
        ModelOption { id: "claude-sonnet-5-5-medium".into(), label: "Claude Sonnet 5.5 (Medium)".into(), family: "Claude".into(), effort: Some("Medium".into()), context_limit: 200_000 },
        ModelOption { id: "claude-opus-5-5-high".into(), label: "Claude Opus 5.5 (High)".into(), family: "Claude".into(), effort: Some("High".into()), context_limit: 200_000 },
    ]
}

pub fn fetch_agy_usage() -> Vec<QuotaUsageItem> {
    let Some(bin) = find_binary(&["agy.exe", "agy.cmd", "agy"]) else { return Vec::new() };
    let mut cmd = Command::new(bin);
    cmd.arg("usage");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let Ok(out) = cmd.output() else { return Vec::new() };
    if !out.status.success() {
        return Vec::new();
    }
    let mut items = Vec::new();
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let cols: Vec<&str> = line.split('\t').collect();
        if cols.len() < 3 {
            continue;
        }
        let pct_str = cols[2].trim().trim_end_matches('%');
        let Ok(remaining_pct) = pct_str.parse::<i64>() else { continue };
        let resets_at = cols
            .get(3)
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .map(String::from);
        items.push(QuotaUsageItem {
            group: cols[0].trim().to_string(),
            window: cols[1].trim().to_string(),
            remaining_pct,
            resets_at,
        });
    }
    items
}

fn opt(id: &str, label: &str, family: &str, effort: Option<&str>, context_limit: i64) -> ModelOption {
    ModelOption {
        id: id.into(),
        label: label.into(),
        family: family.into(),
        effort: effort.map(String::from),
        context_limit,
    }
}

pub fn detect_all() -> Vec<ProviderStatus> {
    let agy_path = find_binary(&["agy.exe", "agy.cmd", "agy"]);
    let agy_models = match &agy_path {
        Some(bin) => fetch_agy_models(bin),
        None => default_agy_models(),
    };
    let agy_default = agy_models
        .first()
        .map(|m| m.id.clone())
        .unwrap_or_else(|| "gemini-4-hydrogen-high".into());

    let claude_path = find_binary(&["claude.exe", "claude.cmd", "claude"]);
    let gemini_path = find_binary(&["gemini.cmd", "gemini.exe", "gemini"]);
    let codex_path = find_binary(&["codex.cmd", "codex.exe", "codex"]);
    let opencode_path = find_binary(&["opencode.exe", "opencode.cmd", "opencode"]);

    vec![
        ProviderStatus {
            id: "agy".into(),
            name: "Antigravity CLI".into(),
            binary: "agy".into(),
            installed: agy_path.is_some(),
            path: agy_path,
            default_model: agy_default,
            models: agy_models,
            context_limit: 1_000_000,
            mcp_format: "agy mcp (unified registry)".into(),
            supports_effort: true,
        },
        ProviderStatus {
            id: "claude_code".into(),
            name: "Claude Code".into(),
            binary: "claude".into(),
            installed: claude_path.is_some(),
            path: claude_path,
            default_model: "sonnet".into(),
            models: vec![
                opt("sonnet", "Claude Sonnet", "Claude", Some("Default"), 200_000),
                opt("opus", "Claude Opus", "Claude", Some("Deep"), 200_000),
                opt("haiku", "Claude Haiku", "Claude", Some("Fast"), 200_000),
            ],
            context_limit: 200_000,
            mcp_format: "mcpServers JSON (--mcp-config)".into(),
            supports_effort: false,
        },
        ProviderStatus {
            id: "gemini_cli".into(),
            name: "Gemini CLI".into(),
            binary: "gemini".into(),
            installed: gemini_path.is_some(),
            path: gemini_path,
            default_model: "gemini-2.5-pro".into(),
            models: vec![
                opt("gemini-2.5-pro", "Gemini 2.5 Pro", "Gemini", None, 1_000_000),
                opt("gemini-2.5-flash", "Gemini 2.5 Flash", "Gemini", None, 1_000_000),
            ],
            context_limit: 1_000_000,
            mcp_format: "settings.json mcpServers".into(),
            supports_effort: false,
        },
        ProviderStatus {
            id: "codex".into(),
            name: "Codex CLI".into(),
            binary: "codex".into(),
            installed: codex_path.is_some(),
            path: codex_path,
            default_model: "gpt-5-codex".into(),
            models: vec![
                opt("gpt-5-codex", "GPT-5 Codex", "Codex / GPT", None, 200_000),
                opt("o3", "o3 Reasoning", "Codex / GPT", None, 200_000),
                opt("o4-mini", "o4-mini", "Codex / GPT", None, 200_000),
            ],
            context_limit: 200_000,
            mcp_format: "config.toml [mcp_servers]".into(),
            supports_effort: false,
        },
        ProviderStatus {
            id: "opencode".into(),
            name: "OpenCode".into(),
            binary: "opencode".into(),
            installed: opencode_path.is_some(),
            path: opencode_path,
            default_model: "auto".into(),
            models: vec![
                opt("auto", "Provider Auto", "General", None, 200_000),
                opt("claude-sonnet-4", "Claude Sonnet 4", "Claude", None, 200_000),
                opt("gpt-5", "GPT-5", "Codex / GPT", None, 200_000),
            ],
            context_limit: 200_000,
            mcp_format: "opencode.json mcp".into(),
            supports_effort: false,
        },
    ]
}
