use super::service::{Skill, SkillDirectory, SkillUpsertInput};
use crate::app::errors::{AppError, AppResult};
use crate::mcp::service::ALL_TARGETS;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};

const MAX_SUPPORTING_DEPTH: usize = 8;
const MAX_SUPPORTING_FILES: usize = 500;
const MAX_SUPPORTING_FILE_BYTES: u64 = 50 * 1024 * 1024;
const MAX_READABLE_FILE_BYTES: u64 = 1024 * 1024;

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

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillFileContent {
    pub rel_path: String,
    pub content: String,
    pub size_bytes: u64,
    pub is_binary: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillSyncReportItem {
    pub target: String,
    pub path: String,
    pub skill_count: usize,
    pub supporting_file_count: usize,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillSyncPreviewItem {
    pub target: String,
    pub path: String,
    pub skill_names: Vec<String>,
    pub existing_count: usize,
    pub supporting_file_count: usize,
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

fn is_ignored_dir(name: &str) -> bool {
    name.starts_with('.') || matches!(name, "node_modules" | "__pycache__" | "target" | "venv")
}

fn is_ignored_file(name: &str) -> bool {
    name.starts_with('.')
        || name.eq_ignore_ascii_case("Thumbs.db")
        || name.ends_with(".pyc")
        || name.ends_with(".pyo")
}

pub fn collect_supporting_files(skill_dir: &Path) -> Vec<String> {
    let mut files = Vec::new();
    collect_supporting_inner(skill_dir, skill_dir, 0, &mut files);
    files.sort();
    files
}

fn collect_supporting_inner(root: &Path, dir: &Path, depth: usize, out: &mut Vec<String>) {
    if depth > MAX_SUPPORTING_DEPTH || out.len() >= MAX_SUPPORTING_FILES {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let mut sorted: Vec<_> = entries.filter_map(Result::ok).collect();
    sorted.sort_by_key(|e| e.file_name().to_string_lossy().to_ascii_lowercase());
    for entry in sorted {
        if out.len() >= MAX_SUPPORTING_FILES {
            return;
        }
        let Ok(ft) = entry.file_type() else { continue };
        if ft.is_symlink() {
            continue;
        }
        let p = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if ft.is_dir() {
            if is_ignored_dir(&name) {
                continue;
            }
            collect_supporting_inner(root, &p, depth + 1, out);
        } else if ft.is_file() {
            if is_ignored_file(&name) {
                continue;
            }
            if depth == 0 && name.eq_ignore_ascii_case("SKILL.md") {
                continue;
            }
            if let Ok(rel) = p.strip_prefix(root) {
                out.push(rel.to_string_lossy().replace('\\', "/"));
            }
        }
    }
}

/// Validates a relative path inside a skill folder (blocks traversal and root `SKILL.md`).
pub fn validate_rel_path(rel: &str) -> AppResult<PathBuf> {
    let normalized = rel.trim().replace('\\', "/");
    let trimmed = normalized.trim_start_matches("./").trim_matches('/');
    if trimmed.is_empty() {
        return Err(AppError::Invalid("file path cannot be empty".into()));
    }
    if trimmed.eq_ignore_ascii_case("SKILL.md") {
        return Err(AppError::Invalid(
            "SKILL.md is edited as the skill's main instructions".into(),
        ));
    }
    let mut clean = PathBuf::new();
    for comp in Path::new(trimmed).components() {
        match comp {
            Component::Normal(seg) => {
                let s = seg.to_string_lossy();
                if s.is_empty() || s.contains(':') || s.contains('\0') {
                    return Err(AppError::Invalid(format!("invalid path segment: {s}")));
                }
                clean.push(seg);
            }
            _ => return Err(AppError::Invalid(format!("invalid relative path: {rel}"))),
        }
    }
    if clean.as_os_str().is_empty() {
        return Err(AppError::Invalid("file path cannot be empty".into()));
    }
    Ok(clean)
}

fn validate_subdir_prefix(dir: Option<&str>) -> AppResult<PathBuf> {
    let Some(raw) = dir.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(PathBuf::new());
    };
    let normalized = raw.replace('\\', "/");
    let trimmed = normalized.trim_start_matches("./").trim_matches('/');
    if trimmed.is_empty() {
        return Ok(PathBuf::new());
    }
    let mut clean = PathBuf::new();
    for comp in Path::new(trimmed).components() {
        match comp {
            Component::Normal(seg) => {
                let s = seg.to_string_lossy();
                if s.is_empty() || s.contains(':') || s.contains('\0') {
                    return Err(AppError::Invalid(format!("invalid folder segment: {s}")));
                }
                clean.push(seg);
            }
            _ => return Err(AppError::Invalid(format!("invalid folder path: {raw}"))),
        }
    }
    Ok(clean)
}

/// CiraCLI's managed directory for one skill's supporting files.
pub fn managed_skill_dir(app_dir: &Path, skill_id: &str) -> PathBuf {
    app_dir.join("managed_skills").join(skill_id)
}

/// The folder beside an imported `SKILL.md` on disk, if it still exists.
pub fn source_skill_dir(source_path: &str) -> Option<PathBuf> {
    let p = Path::new(source_path.trim());
    if p.is_file() && p.file_name().is_some_and(|f| f.eq_ignore_ascii_case("SKILL.md")) {
        return p.parent().filter(|d| d.is_dir()).map(Path::to_path_buf);
    }
    None
}

/// Resolves where a skill's supporting files live: managed storage first, then original folder.
pub fn skill_files_root(app_dir: Option<&Path>, skill: &Skill) -> Option<PathBuf> {
    if let Some(app) = app_dir {
        let managed = managed_skill_dir(app, &skill.id);
        if managed.is_dir() {
            return Some(managed);
        }
    }
    source_skill_dir(&skill.source_path)
}

pub fn list_skill_files(app_dir: Option<&Path>, skill: &Skill) -> Vec<String> {
    skill_files_root(app_dir, skill)
        .map(|root| collect_supporting_files(&root))
        .unwrap_or_default()
}

fn clean_stale_files(root: &Path, kept: &HashSet<String>) {
    clean_stale_inner(root, root, 0, kept);
}

fn clean_stale_inner(root: &Path, dir: &Path, depth: usize, kept: &HashSet<String>) {
    if depth > MAX_SUPPORTING_DEPTH + 1 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.filter_map(Result::ok) {
        let p = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if depth == 0 && name.eq_ignore_ascii_case("SKILL.md") {
            continue;
        }
        if p.is_dir() {
            clean_stale_inner(root, &p, depth + 1, kept);
            let is_empty = std::fs::read_dir(&p).map(|mut it| it.next().is_none()).unwrap_or(false);
            if is_empty {
                let _ = std::fs::remove_dir(&p);
            }
        } else if p.is_file() {
            let rel = p
                .strip_prefix(root)
                .map(|r| r.to_string_lossy().replace('\\', "/"))
                .unwrap_or_default();
            if !kept.contains(&rel) {
                let _ = std::fs::remove_file(&p);
            }
        }
    }
}

/// Copies all supporting files from `from_dir` to `to_dir`, optionally pruning removed files.
pub fn copy_supporting_files(from_dir: &Path, to_dir: &Path, clean_stale: bool) -> AppResult<usize> {
    if let (Ok(a), Ok(b)) = (std::fs::canonicalize(from_dir), std::fs::canonicalize(to_dir))
        && a == b
    {
        return Ok(collect_supporting_files(from_dir).len());
    }
    std::fs::create_dir_all(to_dir)?;
    let files = collect_supporting_files(from_dir);
    let mut kept = HashSet::new();
    for rel in &files {
        let src = from_dir.join(rel);
        if std::fs::metadata(&src).is_ok_and(|m| m.len() > MAX_SUPPORTING_FILE_BYTES) {
            continue;
        }
        let dst = to_dir.join(rel);
        if let Some(parent) = dst.parent() {
            std::fs::create_dir_all(parent)?;
        }
        if copy_newer(&src, &dst).is_ok() {
            kept.insert(rel.clone());
        }
    }
    if clean_stale {
        clean_stale_files(to_dir, &kept);
    }
    Ok(kept.len())
}

/// Ensures a skill has a managed directory, seeding it from `source_path` once if needed.
pub fn materialize_managed_dir(app_dir: &Path, skill: &Skill) -> AppResult<PathBuf> {
    let managed = managed_skill_dir(app_dir, &skill.id);
    if !managed.is_dir() {
        std::fs::create_dir_all(&managed)?;
        if let Some(src_dir) = source_skill_dir(&skill.source_path) {
            let _ = copy_supporting_files(&src_dir, &managed, false);
        }
    }
    Ok(managed)
}

/// Copies supporting files from `skill.source_path`'s folder into managed storage.
pub fn import_supporting_from_source(app_dir: &Path, skill: &Skill) -> AppResult<usize> {
    let Some(src_dir) = source_skill_dir(&skill.source_path) else {
        return Ok(0);
    };
    let files = collect_supporting_files(&src_dir);
    let managed = managed_skill_dir(app_dir, &skill.id);
    if files.is_empty() && !managed.is_dir() {
        return Ok(0);
    }
    copy_supporting_files(&src_dir, &managed, true)
}

pub fn remove_managed_dir(app_dir: &Path, skill_id: &str) {
    let managed = managed_skill_dir(app_dir, skill_id);
    if managed.is_dir() {
        let _ = std::fs::remove_dir_all(&managed);
    }
}

pub fn read_skill_file(app_dir: Option<&Path>, skill: &Skill, rel_path: &str) -> AppResult<SkillFileContent> {
    let clean = validate_rel_path(rel_path)?;
    let root = skill_files_root(app_dir, skill)
        .ok_or_else(|| AppError::NotFound(format!("skill file {rel_path}")))?;
    let full = root.join(&clean);
    if !full.is_file() {
        return Err(AppError::NotFound(format!("skill file {rel_path}")));
    }
    let meta = std::fs::metadata(&full)?;
    let size_bytes = meta.len();
    let norm_rel = clean.to_string_lossy().replace('\\', "/");
    if size_bytes > MAX_READABLE_FILE_BYTES {
        return Ok(SkillFileContent {
            rel_path: norm_rel,
            content: String::new(),
            size_bytes,
            is_binary: true,
        });
    }
    let bytes = std::fs::read(&full)?;
    if bytes.contains(&0) {
        return Ok(SkillFileContent {
            rel_path: norm_rel,
            content: String::new(),
            size_bytes,
            is_binary: true,
        });
    }
    match String::from_utf8(bytes) {
        Ok(content) => Ok(SkillFileContent {
            rel_path: norm_rel,
            content,
            size_bytes,
            is_binary: false,
        }),
        Err(_) => Ok(SkillFileContent {
            rel_path: norm_rel,
            content: String::new(),
            size_bytes,
            is_binary: true,
        }),
    }
}

pub fn write_skill_file(app_dir: &Path, skill: &Skill, rel_path: &str, content: &str) -> AppResult<Vec<String>> {
    let clean = validate_rel_path(rel_path)?;
    let managed = materialize_managed_dir(app_dir, skill)?;
    let full = managed.join(&clean);
    if let Some(parent) = full.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&full, content)?;
    Ok(collect_supporting_files(&managed))
}

fn prune_empty_parents(root: &Path, mut dir: Option<&Path>) {
    while let Some(d) = dir {
        if d == root || !d.starts_with(root) {
            break;
        }
        let is_empty = std::fs::read_dir(d).map(|mut it| it.next().is_none()).unwrap_or(false);
        if is_empty {
            let _ = std::fs::remove_dir(d);
            dir = d.parent();
        } else {
            break;
        }
    }
}

pub fn delete_skill_file(app_dir: &Path, skill: &Skill, rel_path: &str) -> AppResult<Vec<String>> {
    let clean = validate_rel_path(rel_path)?;
    let managed = materialize_managed_dir(app_dir, skill)?;
    let full = managed.join(&clean);
    if !full.is_file() {
        return Err(AppError::NotFound(format!("skill file {rel_path}")));
    }
    std::fs::remove_file(&full)?;
    prune_empty_parents(&managed, full.parent());
    Ok(collect_supporting_files(&managed))
}

pub fn import_files_into_skill(
    app_dir: &Path,
    skill: &Skill,
    sources: &[PathBuf],
    target_dir: Option<&str>,
) -> AppResult<Vec<String>> {
    let prefix = validate_subdir_prefix(target_dir)?;
    let managed = materialize_managed_dir(app_dir, skill)?;
    let mut imported_any = false;

    for source in sources {
        if !source.exists() {
            return Err(AppError::Invalid(format!("path does not exist: {}", source.display())));
        }
        let Some(base_name) = source.file_name().map(|n| n.to_string_lossy().to_string()) else {
            continue;
        };
        if source.is_file() {
            let rel_path = if prefix.as_os_str().is_empty() {
                base_name.clone()
            } else {
                format!("{}/{base_name}", prefix.to_string_lossy().replace('\\', "/"))
            };
            let clean = validate_rel_path(&rel_path)?;
            if std::fs::metadata(source).is_ok_and(|m| m.len() > MAX_SUPPORTING_FILE_BYTES) {
                return Err(AppError::Invalid(format!("file is too large (>50 MB): {base_name}")));
            }
            let dst = managed.join(&clean);
            if let Some(parent) = dst.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::copy(source, &dst)?;
            imported_any = true;
        } else if source.is_dir() {
            let files = collect_supporting_files(source);
            let folder_prefix = if prefix.as_os_str().is_empty() {
                PathBuf::from(&base_name)
            } else {
                prefix.join(&base_name)
            };
            for rel in files {
                let rel_full = format!(
                    "{}/{rel}",
                    folder_prefix.to_string_lossy().replace('\\', "/")
                );
                let Ok(clean) = validate_rel_path(&rel_full) else { continue };
                let src = source.join(&rel);
                if std::fs::metadata(&src).is_ok_and(|m| m.len() > MAX_SUPPORTING_FILE_BYTES) {
                    continue;
                }
                let dst = managed.join(&clean);
                if let Some(parent) = dst.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                if std::fs::copy(&src, &dst).is_ok() {
                    imported_any = true;
                }
            }
        }
    }

    if !imported_any {
        return Err(AppError::Invalid("no importable files found in selection".into()));
    }
    Ok(collect_supporting_files(&managed))
}

pub fn openable_skill_dir(app_dir: &Path, skill: &Skill) -> AppResult<PathBuf> {
    if let Some(root) = skill_files_root(Some(app_dir), skill) {
        return Ok(root);
    }
    materialize_managed_dir(app_dir, skill)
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
        if is_ignored_dir(&fname)
            || matches!(fname.as_str(), "references" | "docs" | "scripts" | "assets")
        {
            if !path.join("SKILL.md").is_file() {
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

/// Copies a file unless the copy is already current.
fn copy_newer(from: &Path, to: &Path) -> std::io::Result<()> {
    let source = std::fs::metadata(from)?;
    let current = std::fs::metadata(to).is_ok_and(|copy| {
        copy.len() == source.len() && matches!((copy.modified(), source.modified()), (Ok(c), Ok(s)) if c >= s)
    });
    if !current {
        std::fs::copy(from, to)?;
    }
    Ok(())
}

/// Writes `SKILL.md`, preserving original frontmatter when unedited on disk.
fn write_skill_entry_md(skill: &Skill, entry: &Path) -> std::io::Result<()> {
    let source = Path::new(skill.source_path.trim());
    if source.is_file()
        && let Ok(raw) = std::fs::read_to_string(source)
    {
        let fallback = source
            .parent()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| skill.name.clone());
        let (name, desc, body, tags, category, version) = parse_skill_markdown(&raw, &fallback);
        if name == skill.name
            && desc == skill.description
            && body == skill.instructions.trim()
            && tags == skill.tags
            && category == skill.category
            && version == skill.version
        {
            return copy_newer(source, entry);
        }
    }
    let rendered = render_skill_markdown(skill);
    let unchanged = std::fs::read_to_string(entry).is_ok_and(|existing| existing == rendered);
    if !unchanged {
        std::fs::write(entry, rendered)?;
    }
    Ok(())
}

/// Lays the skills out as a plugin, `<dir>/skills/<name>/SKILL.md`, which is how
/// an agent can list them up front and open one only when it uses it. A skill
/// kept in its own folder is copied with all supporting files beside it.
pub fn write_skill_plugin(dir: &Path, skills: &[Skill], app_dir: Option<&Path>) -> AppResult<()> {
    let manifest = dir.join(".claude-plugin");
    std::fs::create_dir_all(&manifest)?;
    std::fs::write(
        manifest.join("plugin.json"),
        r#"{"name":"ciracli","version":"1.0.0","description":"Skills from CiraCLI"}"#,
    )?;
    let root = dir.join("skills");
    std::fs::create_dir_all(&root)?;
    let mut kept = HashSet::new();
    for (name, skill) in skill_folders(skills) {
        let target = root.join(&name);
        std::fs::create_dir_all(&target)?;
        let entry = target.join("SKILL.md");
        write_skill_entry_md(skill, &entry)?;
        if let Some(files_root) = skill_files_root(app_dir, skill) {
            let _ = copy_supporting_files(&files_root, &target, true);
        } else {
            clean_stale_files(&target, &HashSet::new());
        }
        kept.insert(name);
    }
    // These folders are our own copies, so dropping switched-off ones is safe.
    for old in std::fs::read_dir(&root)?.flatten() {
        if !kept.contains(old.file_name().to_string_lossy().as_ref()) {
            let _ = std::fs::remove_dir_all(old.path());
        }
    }
    Ok(())
}

/// Exports one skill as either a single `SKILL.md` file or a complete skill folder.
pub fn export_skill(app_dir: Option<&Path>, skill: &Skill, path: &Path, as_folder: bool) -> AppResult<PathBuf> {
    if as_folder || path.is_dir() {
        let target = if path.is_dir() {
            path.join(slugify(&skill.name))
        } else {
            path.to_path_buf()
        };
        std::fs::create_dir_all(&target)?;
        write_skill_entry_md(skill, &target.join("SKILL.md"))?;
        if let Some(files_root) = skill_files_root(app_dir, skill) {
            let _ = copy_supporting_files(&files_root, &target, false);
        }
        Ok(target)
    } else {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)?;
        }
        write_skill_entry_md(skill, path)?;
        Ok(path.to_path_buf())
    }
}

/// Each enabled skill with the folder name it gets; equal names are numbered.
fn skill_folders(skills: &[Skill]) -> Vec<(String, &Skill)> {
    let mut taken = HashSet::new();
    skills
        .iter()
        .filter(|s| s.enabled)
        .map(|s| {
            let base = slugify(&s.name);
            let mut name = base.clone();
            let mut n = 1;
            while !taken.insert(name.clone()) {
                n += 1;
                name = format!("{base}-{n}");
            }
            (name, s)
        })
        .collect()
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

const MAX_INLINE_BODY_CHARS: usize = 12_000;
/// Shared by all descriptions in the catalog. Names are never dropped.
const CATALOG_DESCRIPTION_CHARS: usize = 10_000;
const MAX_INVOKED_SKILL_CHARS: usize = 12_000;

/// Full instructions for the skills this message asked for by `/name` or `@skill:name`.
pub fn format_invoked_skills(
    skills: &[Skill],
    invoked_custom: &[DiscoveredSkill],
    explicit_names: &[String],
    skills_dir: Option<&Path>,
) -> String {
    let mut done = HashSet::new();
    let mut blocks = Vec::new();
    let slug_by_id: HashMap<&str, String> = skill_folders(skills)
        .into_iter()
        .map(|(slug, s)| (s.id.as_str(), slug))
        .collect();
    let library = skills
        .iter()
        .filter(|s| explicit_names.iter().any(|n| n.eq_ignore_ascii_case(&s.name)))
        .map(|s| {
            let folder = skills_dir
                .and_then(|dir| slug_by_id.get(s.id.as_str()).map(|slug| dir.join("skills").join(slug)))
                .map(|p| p.to_string_lossy().replace('\\', "/"));
            (&s.name, &s.description, &s.instructions, &s.source_path, folder)
        });
    let custom = invoked_custom
        .iter()
        .map(|d| (&d.name, &d.description, &d.instructions, &d.source_path, None));
    for (name, description, instructions, path, folder) in library.chain(custom) {
        let body = instructions.trim();
        if body.is_empty() || !done.insert(name.to_ascii_lowercase()) {
            continue;
        }
        let mut header = format!("### Invoked Skill: {name}");
        if !description.trim().is_empty() {
            header.push_str(&format!(" — {}", description.trim()));
        }
        if let Some(folder) = folder {
            header.push_str(&format!("\n(Folder: {folder})"));
        } else if !path.trim().is_empty() {
            header.push_str(&format!("\n(File: {})", path.trim()));
        }
        let clipped: String = body.chars().take(MAX_INVOKED_SKILL_CHARS).collect();
        blocks.push(format!("{header}\n{clipped}"));
    }
    if blocks.is_empty() {
        return String::new();
    }
    format!("Invoked skills (follow these instructions):\n\n{}", blocks.join("\n\n"))
}

/// The catalog for an agent that does not load the plugin itself: every skill's
/// name and purpose, with the file to open when one applies. An agent that cannot
/// open files (`dir` is `None`) gets small sets inline instead.
pub fn format_skills_prompt(skills: &[Skill], dir: Option<&Path>) -> String {
    let folders: Vec<(String, &Skill)> = skill_folders(skills)
        .into_iter()
        .filter(|(_, s)| !s.instructions.trim().is_empty())
        .collect();
    if folders.is_empty() {
        return String::new();
    }
    let inline_size: usize = folders.iter().map(|(_, s)| s.instructions.trim().chars().count()).sum();
    if dir.is_none() && inline_size <= MAX_INLINE_BODY_CHARS {
        let blocks: Vec<String> = folders
            .iter()
            .map(|(_, s)| format!("### Skill: {}\n{}", s.name, s.instructions.trim()))
            .collect();
        return format!("Active skills:\n\n{}", blocks.join("\n\n"));
    }
    let room = (CATALOG_DESCRIPTION_CHARS / folders.len()).clamp(30, 200);
    let lines: Vec<String> = folders
        .iter()
        .map(|(name, s)| {
            let about = if s.description.trim().is_empty() { &s.instructions } else { &s.description };
            format!("- {name}: {}", one_line(about, room))
        })
        .collect();
    let how = match dir {
        Some(dir) => format!(
            "When a task matches one, or the user names it, first read {}/<name>/SKILL.md and follow it. Do not read the others.",
            dir.join("skills").to_string_lossy().replace('\\', "/")
        ),
        None => "Their instructions are sent when the user writes /<name> in a message.".to_string(),
    };
    format!("Available skills ({}). {how}\n{}", lines.len(), lines.join("\n"))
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
    app_dir: Option<&Path>,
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
        let supporting_file_count = matched
            .iter()
            .map(|s| list_skill_files(app_dir, s).len())
            .sum();
        out.push(SkillSyncPreviewItem {
            target: target.clone(),
            path: dir.to_string_lossy().to_string(),
            skill_names: matched.iter().map(|s| s.name.clone()).collect(),
            existing_count,
            supporting_file_count,
        });
    }
    Ok(out)
}

/// Exports enabled skills as standard `SKILL.md` folders (including supporting files) to each selected CLI's skill directory.
pub fn sync_to_clis(
    skills: &[Skill],
    scope: &str,
    project_root: Option<&Path>,
    targets: &[String],
    app_dir: Option<&Path>,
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
        let mut supporting_file_count = 0;
        for s in &matched {
            let skill_dir = dir.join(slugify(&s.name));
            std::fs::create_dir_all(&skill_dir)?;
            write_skill_entry_md(s, &skill_dir.join("SKILL.md"))?;
            if let Some(files_root) = skill_files_root(app_dir, s) {
                supporting_file_count += copy_supporting_files(&files_root, &skill_dir, false).unwrap_or(0);
            }
        }
        report.push(SkillSyncReportItem {
            target: target.clone(),
            path: dir.to_string_lossy().to_string(),
            skill_count: matched.len(),
            supporting_file_count,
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
                supporting_files: vec![],
                created_at: String::new(),
                updated_at: String::new(),
            })
            .collect();

        let dir = Path::new("C:/plugin");
        let catalog = format_skills_prompt(&skills, Some(dir));
        // Every skill is listed, with no instructions and one shared folder.
        assert!((0..128).all(|i| catalog.contains(&format!("- skill-{i}: "))));
        assert!(!catalog.contains("Long instruction body"));
        assert!(catalog.chars().count() < 12_000, "catalog too large: {}", catalog.chars().count());

        let invoked = format_invoked_skills(&skills, &[], &["skill-42".into()], Some(dir));
        assert!(invoked.contains("### Invoked Skill: skill-42"));
        assert!(invoked.contains("(Folder: C:/plugin/skills/skill-42)"));
        assert!(invoked.contains("Long instruction body"));
    }

    #[test]
    fn writes_skills_as_a_plugin_with_their_supporting_files() {
        let tmp = std::env::temp_dir().join(format!("ciracli-plugin-{}", uuid::Uuid::new_v4()));
        let source = tmp.join("source");
        std::fs::create_dir_all(source.join("references")).unwrap();
        std::fs::write(source.join("SKILL.md"), "---\nname: a\n---\nBody").unwrap();
        std::fs::write(source.join("references/guide.md"), "Guide").unwrap();
        let mut skill = Skill {
            id: "1".into(),
            name: "My Skill".into(),
            description: "Does things".into(),
            instructions: "Body".into(),
            tags: vec![],
            category: "general".into(),
            version: "1.0.0".into(),
            scope: "global".into(),
            project_id: None,
            source_cli: "custom".into(),
            source_path: source.join("SKILL.md").to_string_lossy().to_string(),
            enabled: true,
            targets: vec![],
            supporting_files: vec![],
            created_at: String::new(),
            updated_at: String::new(),
        };
        let out = tmp.join("plugin");
        write_skill_plugin(&out, std::slice::from_ref(&skill), None).unwrap();
        assert!(out.join(".claude-plugin/plugin.json").is_file());
        assert!(out.join("skills/my-skill/references/guide.md").is_file());

        skill.enabled = false;
        write_skill_plugin(&out, std::slice::from_ref(&skill), None).unwrap();
        assert!(!out.join("skills/my-skill").exists());
        // Only the copy goes, never the user's own files.
        assert!(source.join("references/guide.md").is_file());
        std::fs::remove_dir_all(tmp).unwrap();
    }

    #[test]
    fn collects_more_than_24_nested_supporting_files_and_skips_junk() {
        let tmp = std::env::temp_dir().join(format!("ciracli-deep-skill-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(tmp.join("example/a/b/c")).unwrap();
        std::fs::create_dir_all(tmp.join("references")).unwrap();
        std::fs::create_dir_all(tmp.join("scripts/__pycache__")).unwrap();
        std::fs::create_dir_all(tmp.join(".git")).unwrap();
        std::fs::write(tmp.join("SKILL.md"), "---\nname: deep-skill\n---\nBody").unwrap();
        for i in 0..30 {
            std::fs::write(tmp.join(format!("example/file_{i:02}.py")), "print(1)").unwrap();
        }
        std::fs::write(tmp.join("example/a/b/c/deep.py"), "x = 1").unwrap();
        std::fs::write(tmp.join("references/sculpting.md"), "# Sculpting").unwrap();
        std::fs::write(tmp.join("scripts/stage.py"), "pass").unwrap();
        std::fs::write(tmp.join("scripts/__pycache__/stage.cpython-312.pyc"), [0u8, 1, 2]).unwrap();
        std::fs::write(tmp.join(".git/HEAD"), "ref: refs/heads/main").unwrap();

        let files = collect_supporting_files(&tmp);
        assert_eq!(files.len(), 33);
        assert!(files.contains(&"example/a/b/c/deep.py".to_string()));
        assert!(files.contains(&"references/sculpting.md".to_string()));
        assert!(files.contains(&"scripts/stage.py".to_string()));
        assert!(!files.iter().any(|f| f.contains("__pycache__") || f.contains(".git")));
        std::fs::remove_dir_all(tmp).unwrap();
    }

    #[test]
    fn managed_skill_files_crud_plugin_sync_and_folder_export() {
        let tmp = std::env::temp_dir().join(format!("ciracli-managed-{}", uuid::Uuid::new_v4()));
        let app_dir = tmp.join("app_data");
        let source = tmp.join("source_skill");
        std::fs::create_dir_all(source.join("references")).unwrap();
        std::fs::create_dir_all(source.join("scripts")).unwrap();
        std::fs::write(source.join("SKILL.md"), "---\nname: weapon-kit\ndescription: Weapons\n---\nOriginal body").unwrap();
        std::fs::write(source.join("references/quality.md"), "# Quality bar").unwrap();
        std::fs::write(source.join("scripts/build.py"), "print('hi')").unwrap();

        let mut skill = Skill {
            id: "skill-1".into(),
            name: "weapon-kit".into(),
            description: "Weapons".into(),
            instructions: "Original body".into(),
            tags: vec![],
            category: "general".into(),
            version: "1.0.0".into(),
            scope: "global".into(),
            project_id: None,
            source_cli: "custom".into(),
            source_path: source.join("SKILL.md").to_string_lossy().to_string(),
            enabled: true,
            targets: vec!["claude_code".into()],
            supporting_files: vec![],
            created_at: String::new(),
            updated_at: String::new(),
        };

        // Import copies into managed_skills/<id> so deleting source does not lose files.
        let count = import_supporting_from_source(&app_dir, &skill).unwrap();
        assert_eq!(count, 2);
        std::fs::remove_dir_all(&source).unwrap();

        let listed = list_skill_files(Some(&app_dir), &skill);
        assert_eq!(listed, vec!["references/quality.md", "scripts/build.py"]);

        // Read, write, path validation, and delete.
        let read = read_skill_file(Some(&app_dir), &skill, "references/quality.md").unwrap();
        assert_eq!(read.content, "# Quality bar");
        assert!(!read.is_binary);
        assert!(validate_rel_path("../escape.md").is_err());
        assert!(validate_rel_path("SKILL.md").is_err());

        let after_add = write_skill_file(&app_dir, &skill, "references/notes.md", "Extra notes").unwrap();
        assert_eq!(after_add.len(), 3);

        // Plugin write copies all managed files and reflects edited SKILL.md instructions.
        skill.instructions = "Edited instructions".into();
        let plugin_dir = tmp.join("plugin");
        write_skill_plugin(&plugin_dir, std::slice::from_ref(&skill), Some(&app_dir)).unwrap();
        assert!(plugin_dir.join("skills/weapon-kit/references/notes.md").is_file());
        let plugin_md = std::fs::read_to_string(plugin_dir.join("skills/weapon-kit/SKILL.md")).unwrap();
        assert!(plugin_md.contains("Edited instructions"));

        // Deleting a supporting file also cleans stale copies in plugin dir on next write.
        let after_del = delete_skill_file(&app_dir, &skill, "scripts/build.py").unwrap();
        assert_eq!(after_del, vec!["references/notes.md", "references/quality.md"]);
        write_skill_plugin(&plugin_dir, std::slice::from_ref(&skill), Some(&app_dir)).unwrap();
        assert!(!plugin_dir.join("skills/weapon-kit/scripts/build.py").exists());

        // sync_to_clis copies SKILL.md AND supporting files into project CLI folder.
        let project = tmp.join("project");
        std::fs::create_dir_all(&project).unwrap();
        let rep = sync_to_clis(
            std::slice::from_ref(&skill),
            "project",
            Some(&project),
            &["claude_code".into()],
            Some(&app_dir),
        )
        .unwrap();
        assert_eq!(rep.len(), 1);
        assert_eq!(rep[0].supporting_file_count, 2);
        assert!(project.join(".claude/skills/weapon-kit/SKILL.md").is_file());
        assert!(project.join(".claude/skills/weapon-kit/references/quality.md").is_file());
        assert!(project.join(".claude/skills/weapon-kit/references/notes.md").is_file());

        // Folder export writes a full self-contained folder.
        let export_root = tmp.join("exported");
        std::fs::create_dir_all(&export_root).unwrap();
        let written = export_skill(Some(&app_dir), &skill, &export_root, true).unwrap();
        assert_eq!(written, export_root.join("weapon-kit"));
        assert!(written.join("SKILL.md").is_file());
        assert!(written.join("references/quality.md").is_file());

        // Import extra folder into existing skill.
        let extra = tmp.join("extra_assets");
        std::fs::create_dir_all(extra.join("nested")).unwrap();
        std::fs::write(extra.join("nested/spec.json"), "{}").unwrap();
        let after_import = import_files_into_skill(&app_dir, &skill, &[extra], None).unwrap();
        assert!(after_import.contains(&"extra_assets/nested/spec.json".to_string()));

        std::fs::remove_dir_all(tmp).unwrap();
    }
}
