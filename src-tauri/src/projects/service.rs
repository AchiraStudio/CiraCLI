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

const DENY_DIRS: &[&str] = &[
    ".git", "node_modules", "target", "dist", "build", ".next", ".venv", "venv",
    "__pycache__", ".gradle", ".idea",
];

fn is_sensitive(name: &str) -> bool {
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

pub fn git_status(root: &Path) -> AppResult<Vec<GitChangeItem>> {
    let root = canonical_dir(root)?;
    if !root.join(".git").exists() {
        return Ok(Vec::new());
    }
    let mut cmd = std::process::Command::new("git");
    cmd.args(["status", "--porcelain"]).current_dir(&root);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let Ok(out) = cmd.output() else { return Ok(Vec::new()) };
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
        items.push(GitChangeItem { rel_path, status: status.into() });
    }
    Ok(items)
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
    fn list_dir_rejects_escape() {
        let d = tmp("esc");
        assert!(list_dir(&d, "..").is_err());
        assert!(list_dir(&d, "C:/Windows").is_err());
    }
}
