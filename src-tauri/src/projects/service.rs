use crate::app::errors::{AppError, AppResult};
use ignore::WalkBuilder;
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub id: String,
    pub name: String,
    pub root: String,
    pub pinned: bool,
    pub is_git: bool,
    pub instructions: String,
    pub created_at: String,
    pub last_opened_at: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectPatch {
    pub name: Option<String>,
    pub pinned: Option<bool>,
    pub instructions: Option<String>,
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FileEntry {
    pub name: String,
    pub rel_path: String,
    pub is_dir: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FilePreview {
    pub rel_path: String,
    pub content: String,
    pub size_bytes: u64,
    pub truncated: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectStats {
    pub file_count: usize,
    pub dir_count: usize,
    pub git_branch: Option<String>,
    pub total_bytes: u64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitChangeItem {
    pub rel_path: String,
    pub status: String,
    /// Already in the index, so a commit would take it.
    pub staged: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectKnowledge {
    pub id: String,
    pub project_id: String,
    pub kind: String,
    pub title: String,
    pub content: String,
    pub pinned: bool,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectKnowledgeInput {
    pub id: Option<String>,
    pub project_id: String,
    pub kind: Option<String>,
    pub title: String,
    pub content: String,
    pub pinned: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitCheckpoint {
    pub ref_name: String,
    pub label: String,
    pub commit: String,
    pub created_at: String,
}

const COLS: &str = "id, name, root, pinned, is_git, instructions, created_at, last_opened_at";

fn map(r: &Row) -> rusqlite::Result<Project> {
    Ok(Project {
        id: r.get(0)?,
        name: r.get(1)?,
        root: r.get(2)?,
        pinned: r.get(3)?,
        is_git: r.get(4)?,
        instructions: r.get(5)?,
        created_at: r.get(6)?,
        last_opened_at: r.get(7)?,
    })
}

/// Canonicalize and drop the Windows `\\?\` verbatim prefix so paths stay readable.
pub fn canonical_dir(path: &Path) -> AppResult<PathBuf> {
    let p = path
        .canonicalize()
        .map_err(|_| AppError::Invalid(format!("folder does not exist: {}", path.display())))?;
    if !p.is_dir() {
        return Err(AppError::Invalid("path is not a folder".into()));
    }
    let s = p.to_string_lossy();
    Ok(match s.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC\\") => PathBuf::from(rest),
        _ => p,
    })
}

pub fn list(conn: &Connection) -> AppResult<Vec<Project>> {
    let sql = format!(
        "SELECT {COLS} FROM projects ORDER BY pinned DESC, COALESCE(last_opened_at, created_at) DESC"
    );
    let rows = conn.prepare(&sql)?.query_map([], map)?.collect::<Result<_, _>>()?;
    Ok(rows)
}

pub fn get(conn: &Connection, id: &str) -> AppResult<Project> {
    conn.query_row(&format!("SELECT {COLS} FROM projects WHERE id = ?1"), [id], map)
        .optional()?
        .ok_or_else(|| AppError::NotFound(format!("project {id}")))
}

/// Registers an explicit root. Nothing inside the folder is executed.
pub fn register(conn: &Connection, path: &str) -> AppResult<Project> {
    let root = canonical_dir(Path::new(path))?;
    let root_s = root.to_string_lossy().to_string();
    let existing: Option<String> = conn
        .query_row("SELECT id FROM projects WHERE root = ?1", [&root_s], |r| r.get(0))
        .optional()?;
    if let Some(id) = existing {
        return open(conn, &id);
    }
    let name = root
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| root_s.clone());
    let id = uuid::Uuid::new_v4().to_string();
    conn.execute(
        "INSERT INTO projects (id, name, root, is_git, last_opened_at)
         VALUES (?1, ?2, ?3, ?4, strftime('%Y-%m-%dT%H:%M:%fZ','now'))",
        params![id, name, root_s, root.join(".git").exists()],
    )?;
    get(conn, &id)
}

/// Marks a project as recently opened and re-validates its root.
pub fn open(conn: &Connection, id: &str) -> AppResult<Project> {
    let p = get(conn, id)?;
    let root = canonical_dir(Path::new(&p.root))?;
    conn.execute(
        "UPDATE projects SET last_opened_at = strftime('%Y-%m-%dT%H:%M:%fZ','now'), is_git = ?2 WHERE id = ?1",
        params![id, root.join(".git").exists()],
    )?;
    get(conn, id)
}

pub fn update(conn: &Connection, id: &str, patch: ProjectPatch) -> AppResult<Project> {
    get(conn, id)?;
    if let Some(name) = patch.name {
        let name = name.trim();
        if name.is_empty() {
            return Err(AppError::Invalid("name cannot be empty".into()));
        }
        conn.execute("UPDATE projects SET name = ?2 WHERE id = ?1", params![id, name])?;
    }
    if let Some(pinned) = patch.pinned {
        conn.execute("UPDATE projects SET pinned = ?2 WHERE id = ?1", params![id, pinned])?;
    }
    if let Some(ins) = patch.instructions {
        conn.execute("UPDATE projects SET instructions = ?2 WHERE id = ?1", params![id, ins])?;
    }
    get(conn, id)
}

/// Unregisters only; files on disk are never touched.
pub fn remove(conn: &Connection, id: &str) -> AppResult<()> {
    conn.execute("DELETE FROM projects WHERE id = ?1", [id])?;
    Ok(())
}

pub const DENY_DIRS: &[&str] = &[
    ".git", "node_modules", "target", "dist", "build", ".next", ".venv", "venv",
    "__pycache__", ".gradle", ".idea",
];

pub fn is_sensitive(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n == ".env"
        || n.starts_with(".env.")
        || n.starts_with("id_rsa")
        || n.starts_with("id_ed25519")
        || n.ends_with(".pem")
        || n.ends_with(".key")
        || n.ends_with(".pfx")
}

/// One directory level, honouring ignore files and hiding generated/sensitive paths.
pub fn list_dir(root: &Path, rel: &str) -> AppResult<Vec<FileEntry>> {
    let rel_path = Path::new(rel);
    if rel_path.components().any(|c| !matches!(c, Component::Normal(_) | Component::CurDir)) {
        return Err(AppError::Invalid("path must be relative to the project root".into()));
    }
    let root = canonical_dir(root)?;
    let dir = canonical_dir(&root.join(rel_path))?;
    if !dir.starts_with(&root) {
        return Err(AppError::Invalid("path escapes the project root".into()));
    }
    let walker = WalkBuilder::new(&dir)
        .max_depth(Some(1))
        .hidden(false)
        .require_git(false)
        .filter_entry(|e| {
            let name = e.file_name().to_string_lossy();
            let is_dir = e.file_type().is_some_and(|t| t.is_dir());
            !(is_sensitive(&name) || (is_dir && DENY_DIRS.contains(&name.as_ref())))
        })
        .build();
    let mut out = Vec::new();
    for entry in walker.flatten().skip(1) {
        let path = entry.path();
        let Ok(stripped) = path.strip_prefix(&root) else { continue };
        out.push(FileEntry {
            name: entry.file_name().to_string_lossy().to_string(),
            rel_path: stripped.to_string_lossy().replace('\\', "/"),
            is_dir: entry.file_type().is_some_and(|t| t.is_dir()),
        });
    }
    out.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then(a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    Ok(out)
}

fn resolve_rel_file(root: &Path, rel: &str) -> AppResult<(PathBuf, String)> {
    let rel_path = Path::new(rel);
    if rel_path.components().any(|c| !matches!(c, Component::Normal(_))) {
        return Err(AppError::Invalid("path must be a relative file inside the project".into()));
    }
    if rel_path.file_name().is_some_and(|n| is_sensitive(&n.to_string_lossy())) {
        return Err(AppError::Invalid("sensitive credential files are hidden from preview".into()));
    }
    let root = canonical_dir(root)?;
    let full = root
        .join(rel_path)
        .canonicalize()
        .map_err(|_| AppError::NotFound(format!("file {rel}")))?;
    let clean = match full.to_string_lossy().strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC\\") => PathBuf::from(rest),
        _ => full,
    };
    if !clean.starts_with(&root) || !clean.is_file() {
        return Err(AppError::Invalid("path must be a file inside the project".into()));
    }
    let norm = clean.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/");
    Ok((clean, norm))
}

const PREVIEW_MAX_BYTES: usize = 128 * 1024;

pub fn read_file_preview(root: &Path, rel: &str) -> AppResult<FilePreview> {
    let (full, rel_path) = resolve_rel_file(root, rel)?;
    let meta = std::fs::metadata(&full)?;
    let size_bytes = meta.len();
    let bytes = std::fs::read(&full)?;
    let truncated = bytes.len() > PREVIEW_MAX_BYTES;
    let slice = if truncated { &bytes[..PREVIEW_MAX_BYTES] } else { &bytes };
    let content = std::str::from_utf8(slice)
        .map(|s| s.to_string())
        .map_err(|_| AppError::Invalid("binary file cannot be previewed as text".into()))?;
    Ok(FilePreview { rel_path, content, size_bytes, truncated })
}

pub fn git_branch(root: &Path) -> Option<String> {
    let head = std::fs::read_to_string(root.join(".git/HEAD")).ok()?;
    let trimmed = head.trim();
    if let Some(rest) = trimmed.strip_prefix("ref: refs/heads/") {
        Some(rest.to_string())
    } else if !trimmed.is_empty() {
        Some(trimmed.chars().take(8).collect())
    } else {
        None
    }
}

pub fn project_stats(root: &Path) -> AppResult<ProjectStats> {
    let root = canonical_dir(root)?;
    let branch = git_branch(&root);
    let walker = WalkBuilder::new(&root)
        .max_depth(Some(6))
        .hidden(false)
        .require_git(false)
        .filter_entry(|e| {
            let name = e.file_name().to_string_lossy();
            let is_dir = e.file_type().is_some_and(|t| t.is_dir());
            !(is_sensitive(&name) || (is_dir && DENY_DIRS.contains(&name.as_ref())))
        })
        .build();
    let mut file_count = 0usize;
    let mut dir_count = 0usize;
    let mut total_bytes = 0u64;
    for entry in walker.flatten().skip(1).take(4000) {
        if entry.file_type().is_some_and(|t| t.is_dir()) {
            dir_count += 1;
        } else {
            file_count += 1;
            if let Ok(m) = entry.metadata() {
                total_bytes += m.len();
            }
        }
    }
    Ok(ProjectStats { file_count, dir_count, git_branch: branch, total_bytes })
}

/// `git status` with one line per file: new folders are listed out, and
/// non-English names are printed as they are instead of as escapes.
pub fn git_status_command(root: &Path) -> std::process::Command {
    let mut cmd = std::process::Command::new("git");
    cmd.args(["-c", "core.quotePath=false", "status", "--porcelain", "--untracked-files=all"]).current_dir(root);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd
}

pub fn git_status(root: &Path) -> AppResult<Vec<GitChangeItem>> {
    let root = canonical_dir(root)?;
    if !root.join(".git").exists() {
        return Ok(Vec::new());
    }
    let Ok(out) = git_status_command(&root).output() else { return Ok(Vec::new()) };
    if !out.status.success() {
        return Ok(Vec::new());
    }
    let mut items = Vec::new();
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        if line.len() < 4 {
            continue;
        }
        let code = &line[..2];
        let raw_path = line[3..].trim().trim_matches('"');
        if raw_path.is_empty() {
            continue;
        }
        let rel_path = raw_path
            .rsplit_once(" -> ")
            .map(|(_, dst)| dst.trim().trim_matches('"'))
            .unwrap_or(raw_path)
            .replace('\\', "/");
        let status = match code.trim() {
            "??" | "A" | "AM" => "created",
            "D" => "deleted",
            _ => "modified",
        };
        let staged = !line.starts_with([' ', '?']);
        items.push(GitChangeItem { rel_path, status: status.into(), staged });
    }
    Ok(items)
}

pub fn git_diff(root: &Path, rel: Option<&str>) -> AppResult<String> {
    let root = canonical_dir(root)?;
    let mut cmd = std::process::Command::new("git");
    cmd.current_dir(&root);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd.args(["diff", "HEAD", "--"]);
    if let Some(r) = rel.filter(|s| !s.trim().is_empty()) {
        let rp = Path::new(r);
        if rp.components().any(|c| !matches!(c, Component::Normal(_))) {
            return Err(AppError::Invalid("invalid relative path".into()));
        }
        cmd.arg(r);
    }
    let out = cmd.output()?;
    let mut text = String::from_utf8_lossy(&out.stdout).to_string();
    // If untracked file (git diff HEAD returns empty), show file contents as added lines.
    if text.trim().is_empty()
        && let Some(r) = rel.filter(|s| !s.trim().is_empty())
        && let Ok(preview) = read_file_preview(&root, r)
    {
        let mut synthetic = format!("--- /dev/null\n+++ b/{r}\n@@ -0,0 +1,{} @@\n", preview.content.lines().count());
        for line in preview.content.lines() {
            synthetic.push('+');
            synthetic.push_str(line);
            synthetic.push('\n');
        }
        text = synthetic;
    }
    if text.len() > 250_000 {
        text.truncate(250_000);
        text.push_str("\n... [diff truncated]");
    }
    Ok(text)
}

pub fn git_commit(root: &Path, message: &str) -> AppResult<String> {
    let msg = message.trim();
    if msg.is_empty() {
        return Err(AppError::Invalid("commit message cannot be empty".into()));
    }
    let root = canonical_dir(root)?;
    let run_git = |args: &[&str]| -> AppResult<std::process::Output> {
        let mut cmd = std::process::Command::new("git");
        cmd.args(args).current_dir(&root);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        Ok(cmd.output()?)
    };

    // What the user staged is what gets committed; with nothing staged, everything does.
    if run_git(&["diff", "--cached", "--quiet"])?.status.success() {
        let add = run_git(&["add", "-A"])?;
        if !add.status.success() {
            return Err(AppError::Internal(
                String::from_utf8_lossy(&add.stderr).trim().to_string(),
            ));
        }
    }
    let commit = run_git(&["commit", "-m", msg])?;
    if !commit.status.success() {
        let err = String::from_utf8_lossy(&commit.stderr).trim().to_string();
        let out = String::from_utf8_lossy(&commit.stdout).trim().to_string();
        return Err(AppError::Invalid(if err.is_empty() { out } else { err }));
    }
    Ok(String::from_utf8_lossy(&commit.stdout).trim().to_string())
}

fn run_git_cmd(root: &Path, args: &[&str]) -> AppResult<std::process::Output> {
    let mut cmd = std::process::Command::new("git");
    cmd.args(args).current_dir(root);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    Ok(cmd.output()?)
}

fn slugify_label(label: &str) -> String {
    let s: String = label
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' })
        .collect();
    let trimmed = s.trim_matches('-');
    let clipped: String = trimmed.chars().take(36).collect();
    if clipped.is_empty() { "checkpoint".into() } else { clipped }
}

pub fn git_checkpoint_create(root: &Path, label: &str) -> AppResult<GitCheckpoint> {
    let root = canonical_dir(root)?;
    if !root.join(".git").exists() {
        return Err(AppError::Invalid("project is not a git repository".into()));
    }
    let clean_label = if label.trim().is_empty() { "Manual checkpoint" } else { label.trim() };
    let stash_out = run_git_cmd(&root, &["stash", "create", clean_label])?;
    let mut commit = String::from_utf8_lossy(&stash_out.stdout).trim().to_string();
    if commit.is_empty() {
        let head = run_git_cmd(&root, &["rev-parse", "HEAD"])?;
        if !head.status.success() {
            return Err(AppError::Invalid("repository has no commits yet".into()));
        }
        commit = String::from_utf8_lossy(&head.stdout).trim().to_string();
    }
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let ref_name = format!("refs/ciracli/checkpoints/{ts}-{}", slugify_label(clean_label));
    let upd = run_git_cmd(&root, &["update-ref", "-m", clean_label, &ref_name, &commit])?;
    if !upd.status.success() {
        return Err(AppError::Internal(
            String::from_utf8_lossy(&upd.stderr).trim().to_string(),
        ));
    }
    let short: String = commit.chars().take(8).collect();
    Ok(GitCheckpoint {
        ref_name,
        label: clean_label.to_string(),
        commit: short,
        created_at: format!("{ts}"),
    })
}

pub fn git_checkpoint_list(root: &Path) -> AppResult<Vec<GitCheckpoint>> {
    let root = canonical_dir(root)?;
    if !root.join(".git").exists() {
        return Ok(Vec::new());
    }
    let out = run_git_cmd(
        &root,
        &[
            "for-each-ref",
            "--sort=-committerdate",
            "--format=%(refname)\t%(objectname:short)\t%(committerdate:iso8601)",
            "refs/ciracli/checkpoints",
        ],
    )?;
    if !out.status.success() {
        return Ok(Vec::new());
    }
    let mut items = Vec::new();
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let parts: Vec<&str> = line.split('\t').collect();
        if parts.len() < 3 {
            continue;
        }
        let ref_name = parts[0].to_string();
        let tail = ref_name.strip_prefix("refs/ciracli/checkpoints/").unwrap_or(&ref_name);
        let label = tail
            .split_once('-')
            .map(|(_, slug)| slug.replace('-', " "))
            .unwrap_or_else(|| tail.to_string());
        items.push(GitCheckpoint {
            ref_name,
            label,
            commit: parts[1].to_string(),
            created_at: parts[2].to_string(),
        });
    }
    Ok(items)
}

pub fn git_checkpoint_restore(root: &Path, ref_name: &str) -> AppResult<String> {
    if !ref_name.starts_with("refs/ciracli/checkpoints/") || ref_name.contains("..") {
        return Err(AppError::Invalid("invalid checkpoint reference".into()));
    }
    let root = canonical_dir(root)?;
    let out = run_git_cmd(&root, &["checkout", ref_name, "--", "."])?;
    if !out.status.success() {
        return Err(AppError::Internal(
            String::from_utf8_lossy(&out.stderr).trim().to_string(),
        ));
    }
    Ok(format!("Restored working tree files from {ref_name}"))
}

pub fn git_discard_file(root: &Path, rel: &str) -> AppResult<()> {
    let rel_path = Path::new(rel);
    if rel_path.components().any(|c| !matches!(c, Component::Normal(_))) {
        return Err(AppError::Invalid("invalid relative file path".into()));
    }
    let root = canonical_dir(root)?;
    let tracked = run_git_cmd(&root, &["ls-files", "--error-unmatch", "--", rel])?;
    if tracked.status.success() {
        let out = run_git_cmd(&root, &["checkout", "HEAD", "--", rel])?;
        if !out.status.success() {
            return Err(AppError::Internal(
                String::from_utf8_lossy(&out.stderr).trim().to_string(),
            ));
        }
        return Ok(());
    }
    let full = root.join(rel_path);
    if full.is_file() {
        let canon = full.canonicalize()?;
        let clean = match canon.to_string_lossy().strip_prefix(r"\\?\") {
            Some(rest) if !rest.starts_with("UNC\\") => PathBuf::from(rest),
            _ => canon,
        };
        if !clean.starts_with(&root) {
            return Err(AppError::Invalid("path escapes project root".into()));
        }
        std::fs::remove_file(clean)?;
    }
    Ok(())
}

fn map_knowledge(r: &Row<'_>) -> rusqlite::Result<ProjectKnowledge> {
    Ok(ProjectKnowledge {
        id: r.get(0)?,
        project_id: r.get(1)?,
        kind: r.get(2)?,
        title: r.get(3)?,
        content: r.get(4)?,
        pinned: r.get::<_, i64>(5)? != 0,
        created_at: r.get(6)?,
        updated_at: r.get(7)?,
    })
}

pub fn knowledge_list(conn: &Connection, project_id: &str) -> AppResult<Vec<ProjectKnowledge>> {
    let mut stmt = conn.prepare(
        "SELECT id, project_id, kind, title, content, pinned, created_at, updated_at
         FROM project_knowledge
         WHERE project_id = ?1
         ORDER BY pinned DESC, updated_at DESC",
    )?;
    let rows = stmt.query_map([project_id], map_knowledge)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn knowledge_upsert(conn: &Connection, input: ProjectKnowledgeInput) -> AppResult<ProjectKnowledge> {
    get(conn, &input.project_id)?;
    let title = input.title.trim().to_string();
    if title.is_empty() {
        return Err(AppError::Invalid("knowledge note title cannot be empty".into()));
    }
    let kind = match input.kind.as_deref() {
        Some("architecture" | "decision" | "convention" | "note") => input.kind.unwrap(),
        _ => "note".into(),
    };
    let pinned = input.pinned.unwrap_or(true);

    if let Some(id) = input.id {
        conn.execute(
            "UPDATE project_knowledge
             SET kind = ?2, title = ?3, content = ?4, pinned = ?5, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ','now')
             WHERE id = ?1 AND project_id = ?6",
            params![id, kind, title, input.content, pinned as i64, input.project_id],
        )?;
        conn.query_row(
            "SELECT id, project_id, kind, title, content, pinned, created_at, updated_at
             FROM project_knowledge WHERE id = ?1",
            [&id],
            map_knowledge,
        )
        .map_err(Into::into)
    } else {
        let id = uuid::Uuid::new_v4().to_string();
        conn.execute(
            "INSERT INTO project_knowledge (id, project_id, kind, title, content, pinned)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![id, input.project_id, kind, title, input.content, pinned as i64],
        )?;
        conn.query_row(
            "SELECT id, project_id, kind, title, content, pinned, created_at, updated_at
             FROM project_knowledge WHERE id = ?1",
            [&id],
            map_knowledge,
        )
        .map_err(Into::into)
    }
}

pub fn knowledge_remove(conn: &Connection, id: &str) -> AppResult<()> {
    conn.execute("DELETE FROM project_knowledge WHERE id = ?1", [id])?;
    Ok(())
}

pub fn format_knowledge_prompt(items: &[ProjectKnowledge]) -> String {
    let pinned: Vec<&ProjectKnowledge> = items
        .iter()
        .filter(|k| k.pinned && !k.content.trim().is_empty())
        .collect();
    if pinned.is_empty() {
        return String::new();
    }
    let blocks: Vec<String> = pinned
        .iter()
        .map(|k| format!("### [{}] {}\n{}", k.kind, k.title, k.content.trim()))
        .collect();
    format!("Project intelligence:\n\n{}", blocks.join("\n\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::open_memory;
    use std::fs;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ciracli-{name}-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn register_is_idempotent_and_detects_git() {
        let conn = open_memory();
        let d = tmp("reg");
        fs::create_dir(d.join(".git")).unwrap();
        let a = register(&conn, d.to_str().unwrap()).unwrap();
        let b = register(&conn, d.to_str().unwrap()).unwrap();
        assert_eq!(a.id, b.id);
        assert!(a.is_git);
        assert_eq!(list(&conn).unwrap().len(), 1);
    }

    #[test]
    fn register_rejects_missing_and_files() {
        let conn = open_memory();
        assert!(register(&conn, "Z:/definitely/not/here").is_err());
        let d = tmp("file");
        fs::write(d.join("a.txt"), "x").unwrap();
        assert!(register(&conn, d.join("a.txt").to_str().unwrap()).is_err());
    }

    #[test]
    fn list_dir_hides_sensitive_and_generated() {
        let d = tmp("ls");
        fs::create_dir(d.join("src")).unwrap();
        fs::create_dir(d.join("node_modules")).unwrap();
        fs::write(d.join(".env"), "S=1").unwrap();
        fs::write(d.join("main.rs"), "").unwrap();
        fs::write(d.join(".gitignore"), "ignored.txt").unwrap();
        fs::write(d.join("ignored.txt"), "").unwrap();
        let names: Vec<_> = list_dir(&d, "").unwrap().into_iter().map(|e| e.name).collect();
        assert_eq!(names, vec!["src", ".gitignore", "main.rs"]);
    }

    #[test]
    fn git_status_lists_each_new_file_by_its_real_name() {
        let d = tmp("git-status");
        let init = std::process::Command::new("git").args(["init", "-q"]).current_dir(&d).status().unwrap();
        assert!(init.success());
        fs::create_dir(d.join("feature")).unwrap();
        for name in ["feature/one.ts", "feature/two.ts", "caf\u{e9}.txt"] {
            fs::write(d.join(name), "x").unwrap();
        }
        let items = git_status(&d).unwrap();
        let mut paths: Vec<&str> = items.iter().map(|i| i.rel_path.as_str()).collect();
        paths.sort_unstable();
        assert_eq!(paths, ["caf\u{e9}.txt", "feature/one.ts", "feature/two.ts"]);
        assert!(items.iter().all(|i| i.status == "created"));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn list_dir_rejects_escape() {
        let d = tmp("esc");
        assert!(list_dir(&d, "..").is_err());
        assert!(list_dir(&d, "C:/Windows").is_err());
    }
}
