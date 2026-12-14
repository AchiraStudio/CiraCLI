use super::service::{Skill, SkillDirectory, SkillUpsertInput};
use crate::app::errors::{AppError, AppResult};
use crate::mcp::service::ALL_TARGETS;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveredSkill {
    pub name: String,
    pub description: String,
    pub instructions: String,
    pub tags: Vec<String>,
    pub category: String,
    pub version: String,
    pub source_cli: String,
    pub source_path: String,
    #[serde(default)]
    pub supporting_files: Vec<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillSyncReportItem {
    pub target: String,
    pub path: String,
    pub skill_count: usize,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillSyncPreviewItem {
    pub target: String,
    pub path: String,
    pub skill_names: Vec<String>,
    pub existing_count: usize,
}

fn home_dir() -> Option<PathBuf> {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from)
}

/// Parses optional YAML frontmatter (`--- ... ---`) and markdown body from a `SKILL.md` file.
pub fn parse_skill_markdown(raw: &str, fallback_name: &str) -> (String, String, String, Vec<String>, String, String) {
    let trimmed = raw.trim_start_matches('\u{feff}');
    let mut name = fallback_name.to_string();
    let mut description = String::new();
    let mut category = "general".to_string();
    let mut version = "1.0.0".to_string();
    let mut tags: Vec<String> = Vec::new();
    let mut body = trimmed;

    if let Some(rest) = trimmed.strip_prefix("---").and_then(|s| s.strip_prefix("\r\n").or_else(|| s.strip_prefix('\n')))
        && let Some(end_idx) = rest.find("\n---").or_else(|| rest.find("\r\n---"))
    {
        let fm = &rest[..end_idx];
        let after = &rest[end_idx..];
        body = after
            .trim_start_matches(['\r', '\n'])
            .strip_prefix("---")
            .unwrap_or(after)
            .trim();
        for line in fm.lines() {
            let Some((k, v)) = line.split_once(':') else { continue };
            let key = k.trim().to_ascii_lowercase();
            let val = v.trim().trim_matches(['"', '\'']).to_string();
            if val.is_empty() {
                continue;
            }
            match key.as_str() {
                "name" => name = val,
                "description" => description = val,
                "category" => category = val,
                "version" => version = val,
                "tags" => {
                    tags = val
                        .trim_matches(['[', ']'])
                        .split(',')
                        .map(|t| t.trim().trim_matches(['"', '\'']).to_string())
                        .filter(|t| !t.is_empty())
                        .collect();
                }
                _ => {}
            }
        }
    }

    (name, description, body.trim().to_string(), tags, category, version)
}

fn collect_supporting_files(skill_dir: &Path) -> Vec<String> {
    let mut files = Vec::new();
    collect_supporting_inner(skill_dir, skill_dir, 0, &mut files);
    files.sort();
    files.truncate(24);
    files
}

fn collect_supporting_inner(root: &Path, dir: &Path, depth: usize, out: &mut Vec<String>) {
    if depth > 2 || out.len() >= 24 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.filter_map(Result::ok) {
        let p = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') || name == "node_modules" {
            continue;
        }
        if p.is_file() {
            if depth == 0 && name.eq_ignore_ascii_case("SKILL.md") {
                continue;
            }
            if let Ok(rel) = p.strip_prefix(root) {
                out.push(rel.to_string_lossy().replace('\\', "/"));
            }
        } else if p.is_dir() {
            collect_supporting_inner(root, &p, depth + 1, out);
        }
    }
}

fn scan_skills_dir(dir: &Path, source_cli: &str, out: &mut Vec<DiscoveredSkill>) {
    if !dir.is_dir() {
        return;
    }
    // Support passing a folder that directly contains SKILL.md.
    let direct = dir.join("SKILL.md");
    if direct.is_file() {
        let fallback = dir
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "skill".into());
        if let Ok(raw) = std::fs::read_to_string(&direct) {
            let (name, description, instructions, tags, category, version) =
                parse_skill_markdown(&raw, &fallback);
            if !name.trim().is_empty() {
                out.push(DiscoveredSkill {
                    name,
                    description,
                    instructions,
                    tags,
                    category,
                    version,
                    source_cli: source_cli.into(),
                    source_path: direct.to_string_lossy().to_string(),
                    supporting_files: collect_supporting_files(dir),
                });
                return;
            }
        }
    }
    scan_skills_recursive(dir, source_cli, 0, out);
}

fn scan_skills_recursive(dir: &Path, source_cli: &str, depth: usize, out: &mut Vec<DiscoveredSkill>) {
    if depth > 4 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        let fname = entry.file_name().to_string_lossy().to_string();
        if fname.starts_with('.') || fname == "node_modules" || fname == "references" || fname == "docs" {
            if !(fname == "docs" && path.join("SKILL.md").is_file()) {
                continue;
            }
        }
        if path.is_dir() {
            let candidate = path.join("SKILL.md");
            if candidate.is_file() {
                if let Ok(raw) = std::fs::read_to_string(&candidate) {
                    let (name, description, instructions, tags, category, version) =
                        parse_skill_markdown(&raw, &fname);
                    if !name.trim().is_empty() {
                        out.push(DiscoveredSkill {
                            name,
                            description,
                            instructions,
                            tags,
                            category,
                            version,
                            source_cli: source_cli.into(),
                            source_path: candidate.to_string_lossy().to_string(),
                            supporting_files: collect_supporting_files(&path),
                        });
                    }
                }
            } else {
                scan_skills_recursive(&path, source_cli, depth + 1, out);
            }
        } else if depth == 0 && path.extension().is_some_and(|e| e.eq_ignore_ascii_case("md")) {
            let stem = path
                .file_stem()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| "skill".into());
            if let Ok(raw) = std::fs::read_to_string(&path) {
                let (name, description, instructions, tags, category, version) =
                    parse_skill_markdown(&raw, &stem);
                if !name.trim().is_empty() {
                    out.push(DiscoveredSkill {
                        name,
                        description,
                        instructions,
                        tags,
                        category,
                        version,
                        source_cli: source_cli.into(),
                        source_path: path.to_string_lossy().to_string(),
                        supporting_files: Vec::new(),
                    });
                }
            }
        }
    }
}

/// Discovers custom skills from a single `.md` / `SKILL.md` file or a folder tree.
pub fn discover_from_path(path: &Path, source_label: &str) -> AppResult<Vec<DiscoveredSkill>> {
    if !path.exists() {
        return Err(AppError::Invalid(format!("path does not exist: {}", path.display())));
    }
    let mut out = Vec::new();
    if path.is_file() {
        let raw = std::fs::read_to_string(path)?;
        let fname = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let fallback = if fname.eq_ignore_ascii_case("SKILL.md") {
            path.parent()
                .and_then(|p| p.file_name())
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| "custom-skill".into())
        } else {
            path.file_stem()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| "custom-skill".into())
        };
        let (name, description, instructions, tags, category, version) = parse_skill_markdown(&raw, &fallback);
        let supporting_files = if fname.eq_ignore_ascii_case("SKILL.md") {
            path.parent().map(collect_supporting_files).unwrap_or_default()
        } else {
            Vec::new()
        };
        if !name.trim().is_empty() {
            out.push(DiscoveredSkill {
                name,
                description,
                instructions,
                tags,
                category,
                version,
                source_cli: source_label.into(),
                source_path: path.to_string_lossy().to_string(),
                supporting_files,
            });
        }
    } else if path.is_dir() {
        scan_skills_dir(path, source_label, &mut out);
    }
    Ok(out)
}

/// Whether `provider` discovers this skill by itself, without our help.
pub fn is_native_skill(provider: &str, source_path: &str, project_root: Option<&str>) -> bool {
    let folders: &[&str] = match provider {
        "claude_code" => &[".claude/skills", ".claude/commands"],
        "agy" => &[".gemini/antigravity-cli/skills", ".gemini/antigravity-cli/builtin", ".agents/skills"],
        _ => return false,
    };
    let path = source_path.replace('\\', "/").to_ascii_lowercase();
    let roots = [home_dir(), project_root.map(PathBuf::from)];
    roots.iter().flatten().any(|root| {
        let root = root.to_string_lossy().replace('\\', "/").to_ascii_lowercase();
        folders.iter().any(|f| path.starts_with(&format!("{}/{f}/", root.trim_end_matches('/'))))
    })
}

/// Folders of other projects Claude Code has been used in.
fn known_project_dirs() -> Vec<PathBuf> {
    let Some(raw) = home_dir().and_then(|h| std::fs::read_to_string(h.join(".claude.json")).ok()) else {
        return Vec::new();
    };
    let Ok(json) = serde_json::from_str::<serde_json::Value>(&raw) else { return Vec::new() };
    let home = home_dir();
    let mut dirs: Vec<PathBuf> = json
        .get("projects")
        .and_then(|p| p.as_object())
        .map(|p| p.keys().map(PathBuf::from).collect())
        .unwrap_or_default();
    dirs.retain(|d| Some(d) != home.as_ref() && d.is_dir());
    dirs.truncate(60);
    dirs
}

/// Project-local plugins keep their skills one level deeper.
fn scan_plugin_skills(root: &Path, out: &mut Vec<DiscoveredSkill>) {
    let Ok(plugins) = std::fs::read_dir(root.join(".agents/plugins")) else { return };
    for plugin in plugins.filter_map(Result::ok) {
        scan_skills_dir(&plugin.path().join("skills"), "agy", out);
    }
}

/// Scans existing skill directories across installed CLIs, user custom folders, and the active project.
pub fn discover_from_clis(project_root: Option<&Path>, custom_dirs: &[SkillDirectory]) -> Vec<DiscoveredSkill> {
    let mut out = Vec::new();
    // Custom registered directories first so user-authored skills take priority.
    for d in custom_dirs.iter().filter(|d| d.enabled) {
        let label = if d.label.trim().is_empty() { "custom" } else { d.label.as_str() };
        scan_skills_dir(Path::new(&d.path), label, &mut out);
    }
    if let Some(root) = project_root {
        scan_skills_dir(&root.join(".ciracli/skills"), "project", &mut out);
        scan_skills_dir(&root.join(".claude/skills"), "claude_code", &mut out);
        scan_skills_dir(&root.join(".claude/commands"), "claude_code", &mut out);
        scan_skills_dir(&root.join(".agents/skills"), "agy", &mut out);
        scan_skills_dir(&root.join(".gemini/skills"), "gemini_cli", &mut out);
        scan_skills_dir(&root.join(".codex/skills"), "codex", &mut out);
        scan_skills_dir(&root.join(".opencode/skills"), "opencode", &mut out);
        scan_skills_dir(&root.join(".cursor/skills"), "custom", &mut out);
        scan_plugin_skills(root, &mut out);
    }
    if let Some(home) = home_dir() {
        scan_skills_dir(&home.join(".ciracli/skills"), "custom", &mut out);
        scan_skills_dir(&home.join(".agents/skills"), "custom", &mut out);
        scan_skills_dir(&home.join(".claude/skills"), "claude_code", &mut out);
        scan_skills_dir(&home.join(".claude/commands"), "claude_code", &mut out);
        scan_skills_dir(&home.join(".gemini/antigravity-cli/skills"), "agy", &mut out);
        scan_skills_dir(&home.join(".gemini/antigravity-cli/builtin/skills"), "agy", &mut out);
        scan_skills_dir(&home.join(".gemini/antigravity-cli/builtin/contrib/skills"), "agy", &mut out);
        scan_skills_dir(&home.join(".gemini/skills"), "gemini_cli", &mut out);
        scan_skills_dir(&home.join(".codex/skills"), "codex", &mut out);
        scan_skills_dir(&home.join(".config/opencode/skills"), "opencode", &mut out);
        scan_skills_dir(&home.join(".cursor/skills"), "custom", &mut out);
        scan_skills_dir(&home.join(".windsurf/skills"), "custom", &mut out);
    }
    // Last, so the active project and home folder win on duplicate names.
    for dir in known_project_dirs() {
        scan_skills_dir(&dir.join(".claude/skills"), "claude_code", &mut out);
        scan_skills_dir(&dir.join(".agents/skills"), "agy", &mut out);
    }
    let mut seen = HashSet::new();
    out.retain(|s| seen.insert((s.source_cli.clone(), s.name.to_ascii_lowercase())));
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    out
}

/// Extracts explicitly invoked skill names from `/skill-name` at prompt start or `@skill:name` anywhere.
pub fn extract_invoked_skill_names(prompt: &str) -> Vec<String> {
    let mut names = Vec::new();
    let trimmed = prompt.trim();
    if let Some(rest) = trimmed.strip_prefix('/') {
        let token: String = rest
            .chars()
            .take_while(|c| !c.is_whitespace())
            .collect();
        if !token.is_empty() {
            names.push(token.to_ascii_lowercase());
        }
    }
    for word in trimmed.split_whitespace() {
        if let Some(rest) = word.strip_prefix("@skill:") {
            let clean = rest.trim_matches(|c: char| !c.is_alphanumeric() && c != '-' && c != '_');
            if !clean.is_empty() {
                names.push(clean.to_ascii_lowercase());
            }
        }
    }
    names.sort();
    names.dedup();
    names
}

pub fn to_upsert(d: DiscoveredSkill, scope: &str, project_id: Option<String>) -> SkillUpsertInput {
    SkillUpsertInput {
        id: None,
        name: d.name,
        description: Some(d.description),
        instructions: Some(d.instructions),
        tags: Some(d.tags),
        category: Some(d.category),
        version: Some(d.version),
        scope: Some(scope.into()),
        project_id,
        source_cli: Some(d.source_cli),
        source_path: Some(d.source_path),
        enabled: Some(true),
        targets: Some(ALL_TARGETS.iter().map(|s| s.to_string()).collect()),
    }
}

fn slugify(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let trimmed = s.trim_matches('-');
    if trimmed.is_empty() { "skill".into() } else { trimmed.to_string() }
}

pub fn render_skill_markdown(skill: &Skill) -> String {
    let mut out = String::from("---\n");
    out.push_str(&format!("name: {}\n", skill.name));
    if !skill.description.trim().is_empty() {
        out.push_str(&format!("description: {}\n", skill.description.trim()));
    }
    if !skill.category.trim().is_empty() {
        out.push_str(&format!("category: {}\n", skill.category.trim()));
    }
    if !skill.version.trim().is_empty() {
        out.push_str(&format!("version: {}\n", skill.version.trim()));
    }
    if !skill.tags.is_empty() {
        out.push_str(&format!("tags: [{}]\n", skill.tags.join(", ")));
    }
    out.push_str("---\n\n");
    out.push_str(skill.instructions.trim());
    out.push('\n');
    out
}

/// Writes enabled skills into `<base_dir>/managed_skills/<slug>/SKILL.md` so every
/// skill (including custom in-app skills) has a readable path on disk for on-demand loading.
pub fn write_managed_skills(base_dir: &Path, skills: &[Skill]) -> AppResult<PathBuf> {
    let dir = base_dir.join("managed_skills");
    std::fs::create_dir_all(&dir)?;
    for s in skills.iter().filter(|s| s.enabled) {
        if !s.source_path.trim().is_empty() && Path::new(&s.source_path).is_file() {
            continue;
        }
        let skill_dir = dir.join(slugify(&s.name));
        std::fs::create_dir_all(&skill_dir)?;
        std::fs::write(skill_dir.join("SKILL.md"), render_skill_markdown(s))?;
    }
    Ok(dir)
}

fn resolved_skill_path(skill: &Skill, managed_dir: Option<&Path>) -> String {
    let src = skill.source_path.trim();
    if !src.is_empty() && Path::new(src).is_file() {
        return src.to_string();
    }
    if let Some(dir) = managed_dir {
        return dir.join(slugify(&skill.name)).join("SKILL.md").to_string_lossy().to_string();
    }
    String::new()
}

fn one_line(text: &str, max_chars: usize) -> String {
    let clean: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if clean.chars().count() <= max_chars {
        clean
    } else {
        let clipped: String = clean.chars().take(max_chars.saturating_sub(1)).collect();
        format!("{clipped}…")
    }
}

const MAX_INLINE_SKILLS: usize = 3;
const MAX_INLINE_BODY_CHARS: usize = 2_400;
const MAX_CATALOG_CHARS: usize = 3_600;
const MAX_INVOKED_SKILL_CHARS: usize = 12_000;

/// Formats skills using progressive disclosure:
/// - Explicitly invoked skills (`/name` or `@skill:name`) get their full instructions injected.
/// - If <= 3 short skills are enabled, they are injected inline.
/// - Otherwise, a compact on-demand catalog index (name + path + 1-line summary) is included so
///   hundreds of installed skills never blow up token usage or OS command-line limits.
pub fn format_skills_prompt(
    skills: &[Skill],
    invoked_custom: &[DiscoveredSkill],
    managed_dir: Option<&Path>,
    explicit_names: &[String],
) -> String {
    let mut sections = Vec::new();
    let mut full_included = HashSet::new();

    // 1. Explicitly invoked skills from the library get full instructions.
    let mut invoked_blocks = Vec::new();
    for s in skills {
        if !explicit_names.iter().any(|n| n.eq_ignore_ascii_case(&s.name)) {
            continue;
        }
        let body = s.instructions.trim();
        if body.is_empty() {
            continue;
        }
        full_included.insert(s.name.to_ascii_lowercase());
        let path = resolved_skill_path(s, managed_dir);
        let mut header = if s.description.trim().is_empty() {
            format!("### Invoked Skill: {}", s.name)
        } else {
            format!("### Invoked Skill: {} — {}", s.name, s.description.trim())
        };
        if !path.is_empty() {
            header.push_str(&format!("\n(File: {path})"));
        }
        let clipped: String = body.chars().take(MAX_INVOKED_SKILL_CHARS).collect();
        invoked_blocks.push(format!("{header}\n{clipped}"));
    }

    // 2. Explicitly invoked custom skills discovered on disk (not yet in DB) get full instructions.
    for d in invoked_custom {
        if full_included.contains(&d.name.to_ascii_lowercase()) {
            continue;
        }
        let body = d.instructions.trim();
        if body.is_empty() {
            continue;
        }
        full_included.insert(d.name.to_ascii_lowercase());
        let mut header = if d.description.trim().is_empty() {
            format!("### Invoked Custom Skill: {}", d.name)
        } else {
            format!("### Invoked Custom Skill: {} — {}", d.name, d.description.trim())
        };
        if !d.source_path.trim().is_empty() {
            header.push_str(&format!("\n(File: {})", d.source_path.trim()));
        }
        if !d.supporting_files.is_empty() {
            header.push_str(&format!("\n(Supporting files: {})", d.supporting_files.join(", ")));
        }
        let clipped: String = body.chars().take(MAX_INVOKED_SKILL_CHARS).collect();
        invoked_blocks.push(format!("{header}\n{clipped}"));
    }

    if !invoked_blocks.is_empty() {
        sections.push(format!("Invoked skills (follow these instructions):\n\n{}", invoked_blocks.join("\n\n")));
    }

    // 3. Remaining enabled skills: inline only if small set, else compact on-demand catalog.
    let remaining: Vec<&Skill> = skills
        .iter()
        .filter(|s| !full_included.contains(&s.name.to_ascii_lowercase()) && !s.instructions.trim().is_empty())
        .collect();

    if !remaining.is_empty() {
        let total_chars: usize = remaining.iter().map(|s| s.instructions.trim().chars().count()).sum();
        if remaining.len() <= MAX_INLINE_SKILLS && total_chars <= MAX_INLINE_BODY_CHARS {
            let mut inline_blocks = Vec::new();
            for s in &remaining {
                let header = if s.description.trim().is_empty() {
                    format!("### Skill: {}", s.name)
                } else {
                    format!("### Skill: {} — {}", s.name, s.description.trim())
                };
                inline_blocks.push(format!("{header}\n{}", s.instructions.trim()));
            }
            sections.push(format!("Active skills:\n\n{}", inline_blocks.join("\n\n")));
        } else {
            let mut lines = Vec::new();
            let mut used_chars = 0usize;
            let mut shown = 0usize;
            for s in &remaining {
                let path = resolved_skill_path(s, managed_dir);
                let summary = if !s.description.trim().is_empty() {
                    one_line(&s.description, 90)
                } else {
                    one_line(&s.instructions, 70)
                };
                let line = if path.is_empty() {
                    format!("- {}: {}", s.name, summary)
                } else {
                    format!("- {} ({}): {}", s.name, path, summary)
                };
                let len = line.chars().count() + 1;
                if used_chars + len > MAX_CATALOG_CHARS {
                    break;
                }
                used_chars += len;
                shown += 1;
                lines.push(line);
            }
            let omitted = remaining.len().saturating_sub(shown);
            if omitted > 0 {
                if let Some(dir) = managed_dir {
                    lines.push(format!(
                        "- ...and {omitted} more skills available under {} (use /skill-name to load one directly).",
                        dir.display()
                    ));
                } else {
                    lines.push(format!("- ...and {omitted} more skills enabled (use /skill-name to load one directly)."));
                }
            }
            sections.push(format!(
                "Available skills (read a skill's SKILL.md file before using it if relevant to the task):\n{}",
                lines.join("\n")
            ));
        }
    }

    sections.join("\n\n")
}

fn target_skill_dir(base: &Path, scope: &str, target: &str) -> Option<PathBuf> {
    match (scope, target) {
        ("global", "claude_code") => Some(base.join(".claude/skills")),
        ("global", "agy") => Some(base.join(".gemini/antigravity-cli/skills")),
        ("global", "gemini_cli") => Some(base.join(".gemini/skills")),
        ("global", "codex") => Some(base.join(".codex/skills")),
        ("global", "opencode") => Some(base.join(".config/opencode/skills")),
        ("project", "claude_code") => Some(base.join(".claude/skills")),
        ("project", "agy") => Some(base.join(".agents/skills")),
        ("project", "gemini_cli") => Some(base.join(".gemini/skills")),
        ("project", "codex") => Some(base.join(".codex/skills")),
        ("project", "opencode") => Some(base.join(".opencode/skills")),
        _ => None,
    }
}

pub fn preview_sync_to_clis(
    skills: &[Skill],
    scope: &str,
    project_root: Option<&Path>,
    targets: &[String],
) -> AppResult<Vec<SkillSyncPreviewItem>> {
    let base: PathBuf = match scope {
        "project" => project_root
            .ok_or_else(|| AppError::Invalid("select a project before previewing project skills".into()))?
            .to_path_buf(),
        "global" => home_dir().ok_or_else(|| AppError::Invalid("home directory not found".into()))?,
        _ => return Err(AppError::Invalid("scope must be 'project' or 'global'".into())),
    };
    let mut out = Vec::new();
    for target in targets {
        let Some(dir) = target_skill_dir(&base, scope, target) else { continue };
        let matched: Vec<&Skill> = skills
            .iter()
            .filter(|s| s.enabled && s.targets.iter().any(|t| t == target))
            .collect();
        let existing_count = matched
            .iter()
            .filter(|s| dir.join(slugify(&s.name)).join("SKILL.md").exists())
            .count();
        out.push(SkillSyncPreviewItem {
            target: target.clone(),
            path: dir.to_string_lossy().to_string(),
            skill_names: matched.iter().map(|s| s.name.clone()).collect(),
            existing_count,
        });
    }
    Ok(out)
}

/// Exports enabled skills as standard `SKILL.md` files to each selected CLI's skill directory.
pub fn sync_to_clis(
    skills: &[Skill],
    scope: &str,
    project_root: Option<&Path>,
    targets: &[String],
) -> AppResult<Vec<SkillSyncReportItem>> {
    let base: PathBuf = match scope {
        "project" => project_root
            .ok_or_else(|| AppError::Invalid("select a project before syncing project skills".into()))?
            .to_path_buf(),
        "global" => home_dir().ok_or_else(|| AppError::Invalid("home directory not found".into()))?,
        _ => return Err(AppError::Invalid("scope must be 'project' or 'global'".into())),
    };

    let mut report = Vec::new();
    for target in targets {
        let Some(dir) = target_skill_dir(&base, scope, target) else { continue };
        let matched: Vec<&Skill> = skills
            .iter()
            .filter(|s| s.enabled && s.targets.iter().any(|t| t == target))
            .collect();
        std::fs::create_dir_all(&dir)?;
        for s in &matched {
            let skill_dir = dir.join(slugify(&s.name));
            std::fs::create_dir_all(&skill_dir)?;
            std::fs::write(skill_dir.join("SKILL.md"), render_skill_markdown(s))?;
        }
        report.push(SkillSyncReportItem {
            target: target.clone(),
            path: dir.to_string_lossy().to_string(),
            skill_count: matched.len(),
        });
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_skill_frontmatter_and_body() {
        let md = "---\nname: code-review\ndescription: Thorough code review\ntags: [review, quality]\n---\n\nAlways check edge cases.";
        let (name, desc, body, tags, _, _) = parse_skill_markdown(md, "fallback");
        assert_eq!(name, "code-review");
        assert_eq!(desc, "Thorough code review");
        assert_eq!(body, "Always check edge cases.");
        assert_eq!(tags, vec!["review", "quality"]);
    }

    #[test]
    fn extracts_slash_and_mention_skill_names() {
        assert_eq!(extract_invoked_skill_names("/rust-review check main.rs"), vec!["rust-review"]);
        assert_eq!(
            extract_invoked_skill_names("Please apply @skill:ui-polish and @skill:a11y."),
            vec!["a11y", "ui-polish"]
        );
    }

    #[test]
    fn discovers_custom_skill_folder_with_supporting_files() {
        let tmp = std::env::temp_dir().join(format!("ciracli-skill-{}", uuid::Uuid::new_v4()));
        let sk = tmp.join("my-custom");
        std::fs::create_dir_all(sk.join("references")).unwrap();
        std::fs::write(sk.join("SKILL.md"), "---\nname: my-custom\ndescription: Custom test\n---\n\nDo great work.").unwrap();
        std::fs::write(sk.join("references/guide.md"), "Guide content").unwrap();

        let found = discover_from_path(&tmp, "custom").unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name, "my-custom");
        assert_eq!(found[0].supporting_files, vec!["references/guide.md"]);
    }

    #[test]
    fn progressive_disclosure_keeps_many_skills_compact_and_injects_invoked() {
        let skills: Vec<Skill> = (0..128)
            .map(|i| Skill {
                id: format!("id-{i}"),
                name: format!("skill-{i}"),
                description: format!("Helper skill number {i}"),
                instructions: "Long instruction body ".repeat(120),
                tags: vec![],
                category: "general".into(),
                version: "1.0.0".into(),
                scope: "global".into(),
                project_id: None,
                source_cli: "custom".into(),
                source_path: format!("C:/skills/skill-{i}/SKILL.md"),
                enabled: true,
                targets: vec!["agy".into()],
                created_at: String::new(),
                updated_at: String::new(),
            })
            .collect();

        let catalog = format_skills_prompt(&skills, &[], None, &[]);
        assert!(catalog.contains("Available skills"));
        assert!(catalog.chars().count() < 4_500, "catalog too large: {}", catalog.chars().count());

        let with_invoked = format_skills_prompt(&skills, &[], None, &["skill-42".into()]);
        assert!(with_invoked.contains("### Invoked Skill: skill-42"));
        assert!(with_invoked.contains("Long instruction body"));
    }
}
