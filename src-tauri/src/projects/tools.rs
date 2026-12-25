//! Git staging and branches, search, build and test commands, and opening files.

use super::service::{self, FilePreview};
use crate::app::errors::{AppError, AppResult};
use crate::database::Db;
use crate::settings::{self, CheckCommand, ProjectContext};
use base64::Engine;
use rusqlite::params;
use serde::Serialize;
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::Mutex;
use std::time::{Instant, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_opener::OpenerExt;

const INDEXED_FILE_MAX: u64 = 512 * 1024;
const INDEXED_FILES_MAX: usize = 20_000;
const IMAGE_MAX: u64 = 8 * 1024 * 1024;

fn quiet(cmd: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd
}

fn root_of(db: &State<'_, Db>, id: &str) -> AppResult<PathBuf> {
    let project = service::get(&db.0.lock().unwrap(), id)?;
    service::canonical_dir(Path::new(&project.root))
}

fn git(root: &Path, args: &[&str]) -> AppResult<Output> {
    let mut cmd = Command::new("git");
    // Never wait on a password prompt nobody can see.
    cmd.args(args).current_dir(root).env("GIT_TERMINAL_PROMPT", "0").stdin(Stdio::null());
    Ok(quiet(&mut cmd).output()?)
}

/// Runs git and returns what it printed, or its complaint as the error.
fn git_ok(root: &Path, args: &[&str]) -> AppResult<String> {
    let out = git(root, args)?;
    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
    if out.status.success() {
        Ok(if stdout.is_empty() { stderr } else { stdout })
    } else {
        Err(AppError::Invalid(if stderr.is_empty() { stdout } else { stderr }))
    }
}

/// A path that stays inside the project; it need not exist (deleted files).
fn relative(rel: &str) -> AppResult<&Path> {
    let path = Path::new(rel);
    if rel.is_empty() || path.components().any(|c| !matches!(c, Component::Normal(_))) {
        return Err(AppError::Invalid("invalid relative path".into()));
    }
    Ok(path)
}

#[tauri::command]
pub async fn project_git_stage(db: State<'_, Db>, id: String, rel: Option<String>, staged: bool) -> AppResult<()> {
    let root = root_of(&db, &id)?;
    if let Some(rel) = rel.as_deref() {
        relative(rel)?;
    }
    let path = rel.as_deref().unwrap_or(".");
    if staged {
        git_ok(&root, &["add", "-A", "--", path])?;
    } else {
        git_ok(&root, &["reset", "-q", "--", path])?;
    }
    Ok(())
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Branches {
    pub current: String,
    pub all: Vec<String>,
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
}

#[tauri::command]
pub async fn project_git_branches(db: State<'_, Db>, id: String) -> AppResult<Branches> {
    let root = root_of(&db, &id)?;
    let current = service::git_branch(&root).unwrap_or_default();
    let all = git_ok(&root, &["branch", "--format=%(refname:short)"])
        .unwrap_or_default()
        .lines()
        .map(str::to_string)
        .collect();
    let upstream = git_ok(&root, &["rev-parse", "--abbrev-ref", "--symbolic-full-name", "@{u}"]).ok();
    let (mut ahead, mut behind) = (0, 0);
    if upstream.is_some()
        && let Ok(counts) = git_ok(&root, &["rev-list", "--left-right", "--count", "@{u}...HEAD"])
    {
        let mut numbers = counts.split_whitespace().map(|n| n.parse().unwrap_or(0));
        behind = numbers.next().unwrap_or(0);
        ahead = numbers.next().unwrap_or(0);
    }
    Ok(Branches { current, all, upstream, ahead, behind })
}

#[tauri::command]
pub async fn project_git_switch(db: State<'_, Db>, id: String, name: String, create: bool) -> AppResult<()> {
    let root = root_of(&db, &id)?;
    let name = name.trim();
    if name.starts_with('-') || !git(&root, &["check-ref-format", "--branch", name])?.status.success() {
        return Err(AppError::Invalid("that is not a valid branch name".into()));
    }
    if create {
        git_ok(&root, &["switch", "-c", name])?;
    } else {
        git_ok(&root, &["switch", name])?;
    }
    settings::log(&db.0.lock().unwrap(), Some(&id), None, "git", &format!("Switched to branch {name}"));
    Ok(())
}

/// Pull (fast-forward only) or push the current branch.
#[tauri::command]
pub async fn project_git_sync(db: State<'_, Db>, id: String, direction: String) -> AppResult<String> {
    let root = root_of(&db, &id)?;
    let direction_is_push = match direction.as_str() {
        "push" => true,
        "pull" => false,
        _ => return Err(AppError::Invalid("choose pull or push".into())),
    };
    let report = tauri::async_runtime::spawn_blocking(move || {
        if !direction_is_push {
            return git_ok(&root, &["pull", "--ff-only"]);
        }
        let has_upstream = git(&root, &["rev-parse", "--abbrev-ref", "@{u}"])?.status.success();
        if has_upstream {
            git_ok(&root, &["push"])
        } else {
            let branch = service::git_branch(&root).unwrap_or_default();
            git_ok(&root, &["push", "-u", "origin", &branch])
        }
    })
    .await
    .map_err(|e| AppError::Internal(e.to_string()))??;
    settings::log(&db.0.lock().unwrap(), Some(&id), None, "git", &format!("git {direction}"));
    Ok(report)
}

/// Every text file worth searching, with the time it last changed.
fn walk(root: &Path, controls: &ProjectContext) -> Vec<(String, i64)> {
    let mut found = Vec::new();
    let entries = ignore::WalkBuilder::new(root)
        .filter_entry(|e| !service::DENY_DIRS.contains(&e.file_name().to_string_lossy().as_ref()))
        .build();
    for entry in entries.flatten() {
        if found.len() >= INDEXED_FILES_MAX {
            break;
        }
        if !entry.file_type().is_some_and(|t| t.is_file()) || service::is_sensitive(&entry.file_name().to_string_lossy()) {
            continue;
        }
        let Ok(rel) = entry.path().strip_prefix(root) else { continue };
        let rel = rel.to_string_lossy().replace('\\', "/");
        let Ok(meta) = entry.metadata() else { continue };
        if meta.len() > INDEXED_FILE_MAX || controls.is_excluded(&rel) {
            continue;
        }
        let changed = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_millis() as i64);
        found.push((rel, changed));
    }
    found
}

/// Brings the full-text index up to date, reading only files that changed.
fn refresh_index(db: &Db, project_id: &str, root: &Path) -> AppResult<()> {
    let (known, controls) = {
        let conn = db.0.lock().unwrap();
        let mut stmt = conn.prepare("SELECT path, mtime FROM file_search_meta WHERE project_id = ?1")?;
        let known: HashMap<String, i64> = stmt
            .query_map([project_id], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<_, _>>()?;
        (known, settings::project_context(&conn, project_id))
    };
    let files = walk(root, &controls);
    let present: std::collections::HashSet<&str> = files.iter().map(|f| f.0.as_str()).collect();
    let gone: Vec<&String> = known.keys().filter(|path| !present.contains(path.as_str())).collect();
    // Files are read before the database is locked again.
    let fresh: Vec<(&str, i64, String)> = files
        .iter()
        .filter(|(path, changed)| known.get(path) != Some(changed))
        .map(|(path, changed)| {
            (path.as_str(), *changed, std::fs::read_to_string(root.join(path)).unwrap_or_default())
        })
        .collect();
    if gone.is_empty() && fresh.is_empty() {
        return Ok(());
    }
    let mut conn = db.0.lock().unwrap();
    let tx = conn.transaction()?;
    for path in gone {
        tx.execute("DELETE FROM file_search WHERE project_id = ?1 AND path = ?2", params![project_id, path])?;
        tx.execute("DELETE FROM file_search_meta WHERE project_id = ?1 AND path = ?2", params![project_id, path])?;
    }
    for (path, changed, body) in fresh {
        if known.contains_key(path) {
            tx.execute("DELETE FROM file_search WHERE project_id = ?1 AND path = ?2", params![project_id, path])?;
        }
        tx.execute(
            "INSERT INTO file_search (project_id, path, body) VALUES (?1, ?2, ?3)",
            params![project_id, path, body],
        )?;
        tx.execute(
            "INSERT OR REPLACE INTO file_search_meta (project_id, path, mtime) VALUES (?1, ?2, ?3)",
            params![project_id, path, changed],
        )?;
    }
    tx.commit()?;
    Ok(())
}

/// The user's words as an FTS query: each one literal, the last one a prefix.
fn fts_query(query: &str) -> String {
    let words: Vec<String> = query
        .split_whitespace()
        .map(|w| format!("\"{}\"", w.replace('"', "\"\"")))
        .collect();
    if words.is_empty() { String::new() } else { format!("{}*", words.join(" ")) }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileHit {
    pub path: String,
    pub snippet: String,
}

#[tauri::command]
pub async fn project_search(app: AppHandle, db: State<'_, Db>, id: String, query: String) -> AppResult<Vec<FileHit>> {
    let query = fts_query(&query);
    if query.is_empty() {
        return Ok(Vec::new());
    }
    let root = root_of(&db, &id)?;
    let project_id = id.clone();
    tauri::async_runtime::spawn_blocking(move || refresh_index(&app.state::<Db>(), &project_id, &root))
        .await
        .map_err(|e| AppError::Internal(e.to_string()))??;
    let conn = db.0.lock().unwrap();
    let mut stmt = conn.prepare(
        "SELECT path, snippet(file_search, 2, '', '', '…', 14) FROM file_search
         WHERE file_search MATCH ?2 AND project_id = ?1 ORDER BY rank LIMIT 60",
    )?;
    let hits = stmt
        .query_map(params![id, query], |r| Ok(FileHit { path: r.get(0)?, snippet: r.get(1)? }))?
        .collect::<Result<_, _>>()?;
    Ok(hits)
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MessageHit {
    pub conversation_id: String,
    pub title: String,
    pub snippet: String,
}

/// The words around the first match.
fn around(text: &str, needle: &str) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let at = flat.to_lowercase().find(&needle.to_lowercase()).unwrap_or(0);
    let chars = flat.to_lowercase()[..at].chars().count();
    let skip = chars.saturating_sub(40);
    let piece: String = flat.chars().skip(skip).take(120).collect();
    format!("{}{piece}", if skip > 0 { "…" } else { "" })
}

#[tauri::command]
pub async fn conversation_search(
    db: State<'_, Db>,
    project_id: Option<String>,
    query: String,
) -> AppResult<Vec<MessageHit>> {
    let query = query.trim().to_string();
    if query.chars().count() < 2 {
        return Ok(Vec::new());
    }
    let pattern = format!("%{}%", query.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_"));
    let conn = db.0.lock().unwrap();
    let mut stmt = conn.prepare(
        "SELECT m.conversation_id, c.title, m.content FROM messages m
         JOIN conversations c ON c.id = m.conversation_id
         WHERE c.project_id IS ?1 AND m.content LIKE ?2 ESCAPE '\\'
         ORDER BY m.rowid DESC LIMIT 40",
    )?;
    let hits = stmt
        .query_map(params![project_id, pattern], |r| {
            let content: String = r.get(2)?;
            Ok(MessageHit { conversation_id: r.get(0)?, title: r.get(1)?, snippet: around(&content, &query) })
        })?
        .collect::<Result<_, _>>()?;
    Ok(hits)
}

/// Build and test commands this project appears to have. Nothing is run here.
fn detect(root: &Path) -> Vec<CheckCommand> {
    let mut found = Vec::new();
    let mut add = |label: &str, command: String| found.push(CheckCommand { label: label.into(), command });
    let has = |name: &str| root.join(name).is_file();

    if let Ok(text) = std::fs::read_to_string(root.join("package.json"))
        && let Ok(json) = serde_json::from_str::<serde_json::Value>(&text)
    {
        let runner = if has("pnpm-lock.yaml") {
            "pnpm"
        } else if has("yarn.lock") {
            "yarn"
        } else if has("bun.lock") || has("bun.lockb") {
            "bun"
        } else {
            "npm"
        };
        for script in ["build", "test", "lint", "typecheck", "check"] {
            if json["scripts"][script].is_string() {
                add(&format!("{runner} {script}"), format!("{runner} run {script}"));
            }
        }
    }
    for manifest in ["Cargo.toml", "src-tauri/Cargo.toml"] {
        if has(manifest) {
            add("cargo build", format!("cargo build --manifest-path {manifest}"));
            add("cargo test", format!("cargo test --manifest-path {manifest}"));
            break;
        }
    }
    if has("pytest.ini") || has("pyproject.toml") {
        add("pytest", "pytest".into());
    }
    if has("go.mod") {
        add("go build", "go build ./...".into());
        add("go test", "go test ./...".into());
    }
    if std::fs::read_dir(root)
        .is_ok_and(|mut dir| dir.any(|e| e.is_ok_and(|e| e.path().extension().is_some_and(|x| x == "sln"))))
    {
        add("dotnet build", "dotnet build".into());
        add("dotnet test", "dotnet test".into());
    }
    if has("Makefile") {
        add("make", "make".into());
    }
    found
}

fn checks_of(db: &State<'_, Db>, id: &str, root: &Path) -> Vec<CheckCommand> {
    let mut all = settings::project_context(&db.0.lock().unwrap(), id).commands;
    for found in detect(root) {
        if !all.iter().any(|c| c.label == found.label) {
            all.push(found);
        }
    }
    all
}

/// Processes of running checks, by project.
#[derive(Default)]
pub struct Checks(Mutex<HashMap<String, u32>>);

#[tauri::command]
pub async fn project_checks(db: State<'_, Db>, id: String) -> AppResult<Vec<CheckCommand>> {
    let root = root_of(&db, &id)?;
    Ok(checks_of(&db, &id, &root))
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct CheckOutput<'a> {
    project_id: &'a str,
    line: &'a str,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckResult {
    pub label: String,
    pub ok: bool,
    pub code: Option<i32>,
    pub seconds: u64,
}

fn forward(app: AppHandle, project_id: String, pipe: impl Read + Send + 'static) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let mut reader = BufReader::new(pipe);
        let mut buffer = Vec::new();
        // Bytes, not lines of text: build tools print what they like.
        while reader.read_until(b'\n', &mut buffer).is_ok_and(|n| n > 0) {
            let line = String::from_utf8_lossy(&buffer);
            let _ = app.emit("check:output", CheckOutput { project_id: &project_id, line: line.trim_end() });
            buffer.clear();
        }
    })
}

/// Runs one of the project's listed commands, picked by name.
#[tauri::command]
pub async fn project_check_run(
    app: AppHandle,
    db: State<'_, Db>,
    checks: State<'_, Checks>,
    id: String,
    label: String,
) -> AppResult<CheckResult> {
    let root = root_of(&db, &id)?;
    let check = checks_of(&db, &id, &root)
        .into_iter()
        .find(|c| c.label == label)
        .ok_or_else(|| AppError::NotFound("that command is no longer listed".into()))?;
    if checks.0.lock().unwrap().contains_key(&id) {
        return Err(AppError::Invalid("a command is already running for this project".into()));
    }
    let mut cmd = if cfg!(windows) {
        let mut cmd = Command::new("cmd");
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.raw_arg(format!("/S /C \"{}\"", check.command));
        }
        cmd
    } else {
        let mut cmd = Command::new("sh");
        cmd.args(["-c", &check.command]);
        cmd
    };
    cmd.current_dir(&root).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = quiet(&mut cmd).spawn()?;
    checks.0.lock().unwrap().insert(id.clone(), child.id());
    let started = Instant::now();
    let readers = [
        child.stdout.take().map(|p| forward(app.clone(), id.clone(), p)),
        child.stderr.take().map(|p| forward(app.clone(), id.clone(), p)),
    ];
    let status = tauri::async_runtime::spawn_blocking(move || {
        let status = child.wait();
        for reader in readers.into_iter().flatten() {
            let _ = reader.join();
        }
        status
    })
    .await;
    checks.0.lock().unwrap().remove(&id);
    let status = status.map_err(|e| AppError::Internal(e.to_string()))??;
    let result = CheckResult {
        label,
        ok: status.success(),
        code: status.code(),
        seconds: started.elapsed().as_secs(),
    };
    settings::log(
        &db.0.lock().unwrap(),
        Some(&id),
        None,
        "check",
        &format!("{} {}", check.command, if result.ok { "passed" } else { "failed" }),
    );
    Ok(result)
}

#[tauri::command]
pub async fn project_check_stop(checks: State<'_, Checks>, id: String) -> AppResult<()> {
    let pid = checks.0.lock().unwrap().get(&id).copied();
    if let Some(pid) = pid {
        crate::providers::commands::kill_pid_tree(pid);
    }
    Ok(())
}

/// Shows a project file or folder in the system's file manager.
#[tauri::command]
pub async fn project_reveal(app: AppHandle, db: State<'_, Db>, id: String, rel: String) -> AppResult<()> {
    let root = root_of(&db, &id)?;
    let full = if rel.is_empty() { root } else { root.join(relative(&rel)?) };
    app.opener().reveal_item_in_dir(full).map_err(|e| AppError::Internal(e.to_string()))
}

/// The absolute path of a project file, for copying.
#[tauri::command]
pub async fn project_full_path(db: State<'_, Db>, id: String, rel: String) -> AppResult<String> {
    let root = root_of(&db, &id)?;
    Ok(root.join(relative(&rel)?).to_string_lossy().replace('/', std::path::MAIN_SEPARATOR_STR))
}

/// Puts a project file or folder on the clipboard.
#[tauri::command]
pub async fn project_copy_file(db: State<'_, Db>, id: String, rel: String) -> AppResult<()> {
    let root = root_of(&db, &id)?;
    let full = root.join(relative(&rel)?);
    if !std::fs::canonicalize(&full)?.starts_with(std::fs::canonicalize(&root)?) {
        return Err(AppError::Invalid("path must be inside the project".into()));
    }
    // Explorer expects backslashes, and not the `\\?\` form canonicalize returns.
    let full = PathBuf::from(full.to_string_lossy().replace('/', std::path::MAIN_SEPARATOR_STR));
    tauri::async_runtime::spawn_blocking(move || crate::attachments::service::copy_to_clipboard(&full))
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
}

/// An image in the project as a data URL.
#[tauri::command]
pub async fn project_image(db: State<'_, Db>, id: String, rel: String) -> AppResult<String> {
    let root = root_of(&db, &id)?;
    let full = std::fs::canonicalize(root.join(relative(&rel)?))?;
    if !full.starts_with(std::fs::canonicalize(&root)?) {
        return Err(AppError::Invalid("path must be inside the project".into()));
    }
    let mime = crate::attachments::service::mime_of(&rel);
    if !mime.starts_with("image/") || std::fs::metadata(&full)?.len() > IMAGE_MAX {
        return Err(AppError::Invalid("that is not an image that can be previewed".into()));
    }
    let data = base64::engine::general_purpose::STANDARD.encode(std::fs::read(full)?);
    Ok(format!("data:{mime};base64,{data}"))
}

/// Reads one file in full enough detail for the small editor, and writes it back.
#[tauri::command]
pub async fn project_write_file(db: State<'_, Db>, id: String, rel: String, content: String) -> AppResult<FilePreview> {
    let root = root_of(&db, &id)?;
    // The preview refuses paths outside the project, secrets and binaries, so it
    // is also the check for what may be written.
    let current = service::read_file_preview(&root, &rel)?;
    if current.truncated {
        return Err(AppError::Invalid("that file is too large to edit here".into()));
    }
    std::fs::write(root.join(&current.rel_path), content)?;
    settings::log(&db.0.lock().unwrap(), Some(&id), None, "edit", &format!("Edited {}", current.rel_path));
    service::read_file_preview(&root, &rel)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_search_words() {
        assert_eq!(fts_query("foo \"bar"), "\"foo\" \"\"\"bar\"*");
        assert_eq!(fts_query("  "), "");
    }

    #[test]
    fn finds_the_words_around_a_match() {
        assert_eq!(around("alpha   beta gamma", "BETA"), "alpha beta gamma");
    }
}
