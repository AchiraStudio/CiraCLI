use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Mutex, OnceLock};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelOption {
    pub id: String,
    pub label: String,
    pub family: String,
    pub effort: Option<String>,
    pub context_limit: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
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
    pub provider: String,
    pub group: String,
    pub window: String,
    pub remaining_pct: i64,
    pub resets_at: Option<String>,
}

static CACHE: OnceLock<Mutex<Option<Vec<ProviderStatus>>>> = OnceLock::new();

fn cache() -> &'static Mutex<Option<Vec<ProviderStatus>>> {
    CACHE.get_or_init(|| Mutex::new(None))
}

#[cfg(windows)]
fn registry_path_dirs() -> Vec<PathBuf> {
    use std::os::windows::process::CommandExt;
    let mut dirs = Vec::new();
    let keys = [
        r"HKCU\Environment",
        r"HKLM\SYSTEM\CurrentControlSet\Control\Session Manager\Environment",
    ];
    for key in keys {
        let Ok(out) = Command::new("reg")
            .args(["query", key, "/v", "Path"])
            .creation_flags(0x0800_0000)
            .output()
        else {
            continue;
        };
        if !out.status.success() {
            continue;
        }
        let text = String::from_utf8_lossy(&out.stdout);
        for line in text.lines() {
            let trimmed = line.trim();
            if !trimmed.to_ascii_lowercase().starts_with("path") {
                continue;
            }
            // Format: Path    REG_EXPAND_SZ    C:\a;C:\b
            let parts: Vec<&str> = trimmed.splitn(3, "    ").collect();
            let raw = parts.last().map(|s| s.trim()).unwrap_or_default();
            for entry in raw.split(';') {
                let entry = entry.trim().trim_matches('"');
                if entry.is_empty() {
                    continue;
                }
                let expanded = expand_windows_vars(entry);
                if !expanded.is_empty() {
                    dirs.push(PathBuf::from(expanded));
                }
            }
        }
    }
    dirs
}

#[cfg(windows)]
fn expand_windows_vars(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        let Some(end) = after.find('%') else {
            out.push('%');
            out.push_str(after);
            return out;
        };
        let var = &after[..end];
        if let Ok(val) = std::env::var(var) {
            out.push_str(&val);
        } else {
            out.push('%');
            out.push_str(var);
            out.push('%');
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    out
}

fn search_dirs() -> Vec<PathBuf> {
    let path_var = std::env::var_os("PATH").unwrap_or_default();
    let mut dirs: Vec<PathBuf> = std::env::split_paths(&path_var).collect();

    #[cfg(windows)]
    {
        dirs.extend(registry_path_dirs());
        if let Some(home) = std::env::var_os("USERPROFILE").map(PathBuf::from) {
            dirs.push(home.join(".local/bin"));
            dirs.push(home.join(".cargo/bin"));
            dirs.push(home.join(".bun/bin"));
            dirs.push(home.join("scoop/shims"));
            dirs.push(home.join(".volta/bin"));
            dirs.push(home.join(".opencode/bin"));
        }
        if let Some(local) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) {
            dirs.push(local.join("agy/bin"));
            dirs.push(local.join("Microsoft/WinGet/Links"));
            dirs.push(local.join("pnpm"));
        }
        if let Some(appdata) = std::env::var_os("APPDATA").map(PathBuf::from) {
            dirs.push(appdata.join("npm"));
        }
    }

    #[cfg(not(windows))]
    {
        if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
            dirs.push(home.join(".local/bin"));
            dirs.push(home.join(".cargo/bin"));
            dirs.push(home.join(".bun/bin"));
            dirs.push(home.join(".volta/bin"));
            dirs.push(home.join(".opencode/bin"));
            dirs.push(home.join(".local/share/pnpm"));
        }
    }

    let mut seen = HashSet::new();
    dirs.into_iter()
        .filter(|d| {
            let key = d.to_string_lossy().to_ascii_lowercase();
            !key.is_empty() && seen.insert(key)
        })
        .collect()
}

fn find_binary_in(dirs: &[PathBuf], names: &[&str]) -> Option<String> {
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

pub fn find_binary(names: &[&str]) -> Option<String> {
    let dirs = search_dirs();
    find_binary_in(&dirs, names)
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
    let Ok(out) = cmd.output() else { return Vec::new() };
    if !out.status.success() {
        return Vec::new();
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
        parsed.push(ModelOption { id, label, family, effort, context_limit: 1_000_000 });
    }
    parsed
}

pub fn fetch_opencode_models(bin: &str) -> Vec<ModelOption> {
    let mut cmd = Command::new(bin);
    cmd.arg("models");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let Ok(out) = cmd.output() else { return Vec::new() };
    if !out.status.success() {
        return Vec::new();
    }
    let mut parsed = Vec::new();
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.contains(' ') || !trimmed.contains('/') {
            continue;
        }
        let (family, _) = infer_family_and_effort(trimmed, trimmed);
        parsed.push(ModelOption {
            id: trimmed.to_string(),
            label: trimmed.to_string(),
            family,
            effort: None,
            context_limit: 1_000_000,
        });
    }
    parsed
}

fn claude_models() -> Vec<ModelOption> {
    let mut models = Vec::new();
    for (alias, title) in [("fable", "Claude Fable"), ("opus", "Claude Opus"), ("sonnet", "Claude Sonnet")] {
        for (eff_id, eff_label) in [("low", "Low"), ("medium", "Medium"), ("high", "High"), ("max", "Max")] {
            models.push(opt(
                &format!("{alias}:{eff_id}"),
                &format!("{title} ({eff_label})"),
                "Claude",
                Some(eff_label),
                1_000_000,
            ));
        }
    }
    models.push(opt("haiku", "Claude Haiku", "Claude", None, 1_000_000));
    models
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
            provider: "agy".into(),
            group: cols[0].trim().to_string(),
            window: cols[1].trim().to_string(),
            remaining_pct,
            resets_at,
        });
    }
    items
}

fn strip_ansi(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            match chars.peek().copied() {
                Some('[') => {
                    chars.next();
                    while let Some(ch) = chars.next() {
                        if ('@'..='~').contains(&ch) {
                            break;
                        }
                    }
                }
                Some(']') => {
                    chars.next();
                    while let Some(ch) = chars.next() {
                        if ch == '\x07' {
                            break;
                        }
                        if ch == '\x1b' && chars.peek() == Some(&'\\') {
                            chars.next();
                            break;
                        }
                    }
                }
                Some(_) => {
                    chars.next();
                }
                None => {}
            }
        } else if c != '\r' {
            out.push(c);
        }
    }
    out
}

/// The "resets ..." tail of a usage line, without the leading word.
fn reset_note(line: &str) -> Option<String> {
    let at = line.to_ascii_lowercase().find("reset")?;
    let tail = line[at..].split_once(' ').map(|(_, rest)| rest.trim())?;
    (!tail.is_empty()).then(|| tail.to_string())
}

fn extract_pct_remaining(line: &str) -> Option<i64> {
    let pct_idx = line.find('%')?;
    let before = &line[..pct_idx];
    let digits: String = before
        .chars()
        .rev()
        .take_while(|c| c.is_ascii_digit())
        .collect::<String>()
        .chars()
        .rev()
        .collect();
    let val = digits.parse::<i64>().ok()?;
    let after = line[pct_idx + 1..].to_ascii_lowercase();
    if after.contains("left") || after.contains("remaining") {
        Some(val.clamp(0, 100))
    } else {
        Some((100 - val).clamp(0, 100))
    }
}

pub fn parse_claude_usage_output(raw: &str) -> Vec<QuotaUsageItem> {
    let clean = strip_ansi(raw);
    // Everything after this heading is usage advice full of unrelated percentages.
    let clean = clean.split("What's contributing").next().unwrap_or_default();
    let lines: Vec<&str> = clean.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let mut items = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let lower = lines[i].to_ascii_lowercase();
        let label = if lower.contains("current session") || lower.contains("5-hour") || lower.contains("5 hour") {
            Some(("Claude Code", "5-Hour Session"))
        } else if lower.contains("current week") && lower.contains("sonnet") {
            Some(("Claude Sonnet", "Weekly"))
        } else if lower.contains("current week") && lower.contains("opus") {
            Some(("Claude Opus", "Weekly"))
        } else if lower.contains("current week") || lower.contains("7-day") || lower.contains("weekly") {
            Some(("Claude Code", "Weekly"))
        } else {
            None
        };

        if let Some((group, window)) = label {
            let mut remaining = extract_pct_remaining(lines[i]);
            let mut resets_at = reset_note(lines[i]);
            for look in 1..=3 {
                if i + look >= lines.len() {
                    break;
                }
                let next = lines[i + look];
                if remaining.is_none() {
                    remaining = extract_pct_remaining(next);
                }
                if resets_at.is_none() && !next.to_ascii_lowercase().starts_with("current ") {
                    resets_at = reset_note(next);
                }
            }
            if let Some(remaining_pct) = remaining {
                if !items.iter().any(|x: &QuotaUsageItem| x.group == group && x.window == window) {
                    items.push(QuotaUsageItem {
                        provider: "claude_code".into(),
                        group: group.into(),
                        window: window.into(),
                        remaining_pct,
                        resets_at,
                    });
                }
            }
        }
        i += 1;
    }
    items
}

/// `/usage` is answered locally by Claude Code: no model turn and no cost.
pub fn fetch_claude_usage() -> Vec<QuotaUsageItem> {
    let Some(bin) = find_binary(&["claude.exe", "claude.cmd", "claude"]) else {
        return Vec::new();
    };
    let mut cmd = Command::new(bin);
    cmd.args(["-p", "/usage", "--output-format", "json"])
        .current_dir(std::env::temp_dir())
        .env_remove("CLAUDECODE")
        .stdin(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let Ok(out) = cmd.output() else { return Vec::new() };
    let Ok(reply) = serde_json::from_slice::<serde_json::Value>(&out.stdout) else {
        return Vec::new();
    };
    // A build that treats `/usage` as a prompt would run a model turn; ignore its prose.
    if reply.get("num_turns").and_then(serde_json::Value::as_i64) != Some(0) {
        return Vec::new();
    }
    parse_claude_usage_output(reply.get("result").and_then(serde_json::Value::as_str).unwrap_or_default())
}

pub fn fetch_all_usage() -> Vec<QuotaUsageItem> {
    let agy_handle = std::thread::spawn(fetch_agy_usage);
    let claude_handle = std::thread::spawn(fetch_claude_usage);
    let mut all = agy_handle.join().unwrap_or_default();
    all.extend(claude_handle.join().unwrap_or_default());
    all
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

/// Serves the previous launch's result at once, then detects again in the
/// background: asking every CLI for its models takes seconds.
pub fn warm(store: PathBuf, on_fresh: impl FnOnce(Vec<ProviderStatus>) + Send + 'static) {
    let saved = std::fs::read_to_string(&store)
        .ok()
        .and_then(|raw| serde_json::from_str::<Vec<ProviderStatus>>(&raw).ok());
    let had_saved = saved.is_some();
    if had_saved {
        *cache().lock().unwrap() = saved;
    }
    std::thread::spawn(move || {
        let fresh = detect_all();
        let _ = std::fs::write(&store, serde_json::to_string(&fresh).unwrap_or_default());
        if had_saved {
            on_fresh(fresh);
        }
    });
}

pub fn cached_or_detect() -> Vec<ProviderStatus> {
    if let Some(list) = cache().lock().unwrap().clone() {
        return list;
    }
    detect_all()
}

pub fn detect_all() -> Vec<ProviderStatus> {
    let dirs = search_dirs();

    let agy_path = find_binary_in(&dirs, &["agy.exe", "agy.cmd", "agy"]);
    let agy_models = match &agy_path {
        Some(bin) => fetch_agy_models(bin),
        None => Vec::new(),
    };
    let agy_default = agy_models.first().map(|m| m.id.clone()).unwrap_or_default();

    let claude_path = find_binary_in(&dirs, &["claude.exe", "claude.cmd", "claude"]);
    let gemini_path = find_binary_in(&dirs, &["gemini.cmd", "gemini.exe", "gemini"]);
    let codex_path = find_binary_in(&dirs, &["codex.cmd", "codex.exe", "codex"]);
    let opencode_path = find_binary_in(&dirs, &["opencode.exe", "opencode.cmd", "opencode"]);
    let opencode_models = match &opencode_path {
        Some(bin) => fetch_opencode_models(bin),
        None => Vec::new(),
    };
    let opencode_default = opencode_models.first().map(|m| m.id.clone()).unwrap_or_default();

    let list = vec![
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
            default_model: "sonnet:high".into(),
            models: claude_models(),
            context_limit: 1_000_000,
            mcp_format: "mcpServers JSON (--mcp-config)".into(),
            supports_effort: true,
        },
        ProviderStatus {
            id: "gemini_cli".into(),
            name: "Gemini CLI".into(),
            binary: "gemini".into(),
            installed: gemini_path.is_some(),
            path: gemini_path,
            default_model: "auto".into(),
            models: vec![
                opt("auto", "CLI Default", "Gemini", None, 1_000_000),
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
            default_model: "auto".into(),
            models: vec![
                opt("auto", "CLI Default", "Codex / GPT", None, 1_000_000),
                opt("gpt-5-codex", "GPT-5 Codex", "Codex / GPT", None, 1_000_000),
            ],
            context_limit: 1_000_000,
            mcp_format: "config.toml [mcp_servers]".into(),
            supports_effort: false,
        },
        ProviderStatus {
            id: "opencode".into(),
            name: "OpenCode".into(),
            binary: "opencode".into(),
            installed: opencode_path.is_some(),
            path: opencode_path,
            default_model: opencode_default,
            models: opencode_models,
            context_limit: 1_000_000,
            mcp_format: "opencode.json mcp".into(),
            supports_effort: false,
        },
    ];

    *cache().lock().unwrap() = Some(list.clone());
    list
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_claude_usage_screen() {
        let sample = "\
\x1b[1mCurrent session\x1b[0m
████████████████░░░░ 42% used
Resets 11:59pm

Current week (all models)
███████████████████░ 99% used
Resets Dec 15 at 3pm
";
        let items = parse_claude_usage_output(sample);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].provider, "claude_code");
        assert_eq!(items[0].window, "5-Hour Session");
        assert_eq!(items[0].remaining_pct, 58);
        assert_eq!(items[1].window, "Weekly");
        assert_eq!(items[1].remaining_pct, 1);
    }

    #[test]
    fn parses_claude_usage_from_print_mode() {
        let sample = "You are currently using your subscription\n\n\
Current session: 8% used · 15m of 5h · resets Dec 14, 1:40pm (Asia/Jakarta)\n\
Current week (all models): 1% used · day 1 of 7 · resets Dec 21, 5am (Asia/Jakarta)\n\n\
What's contributing to your usage?\n  Last 7d weekly · 93%  Check which models your subagents use";
        let items = parse_claude_usage_output(sample);
        assert_eq!(items.len(), 2);
        assert_eq!((items[0].remaining_pct, items[1].remaining_pct), (92, 99));
        assert_eq!(items[0].resets_at.as_deref(), Some("Dec 14, 1:40pm (Asia/Jakarta)"));
    }
}
