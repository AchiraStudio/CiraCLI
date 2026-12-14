//! Agent tasks: a chat with a role that can work in its own git worktree, so
//! several agents change the same project without touching each other's files.
use super::service::{self, Conversation};
use crate::app::errors::{AppError, AppResult};
use crate::database::Db;
use crate::projects::service as project_service;
use rusqlite::params;
use serde::Serialize;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use tauri::{AppHandle, Manager, State};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskDiff {
    pub files: Vec<String>,
    pub patch: String,
    pub truncated: bool,
}

fn git(dir: &Path, args: &[&str]) -> AppResult<Vec<u8>> {
    git_with_input(dir, args, None)
}

fn git_with_input(dir: &Path, args: &[&str], input: Option<&[u8]>) -> AppResult<Vec<u8>> {
    let mut cmd = Command::new("git");
    cmd.args(args)
        .current_dir(dir)
        .stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let mut child = cmd.spawn()?;
    if let (Some(data), Some(mut pipe)) = (input, child.stdin.take()) {
        pipe.write_all(data)?;
    }
    let out = child.wait_with_output()?;
    if out.status.success() {
        Ok(out.stdout)
    } else {
        Err(AppError::Invalid(String::from_utf8_lossy(&out.stderr).trim().to_string()))
    }
}

pub fn role_instructions(role: &str) -> &'static str {
    match role {
        "research" => "Your role is research: investigate and explain. Do not modify any files.",
        "implement" => "Your role is implementation: make the change completely, then verify it.",
        "review" => "Your role is code review: report concrete problems with file and line. Do not modify any files.",
        "plan" => concat!(
            "Your role is planning: break the goal into small tasks for other agents. Do not modify any files. ",
            "End with a ```json block holding an array of tasks, each ",
            r#"{"title": string, "description": string, "acceptance": string, "role": "implement"|"research"|"review", "#,
            r#""priority": 1|2|3, "dependsOn": [index of an earlier task, from 0]}."#
        ),
        _ => "",
    }
}

/// A commit of the working tree as it stands, made without touching the real index.
fn snapshot(repo: &Path) -> AppResult<String> {
    let dir = String::from_utf8_lossy(&git(repo, &["rev-parse", "--absolute-git-dir"])?).trim().to_string();
    let index = Path::new(&dir).join("ciracli-snapshot-index");
    let with_index = |args: &[&str]| -> AppResult<String> {
        let mut cmd = Command::new("git");
        cmd.args(args).current_dir(repo).env("GIT_INDEX_FILE", &index);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        let out = cmd.output()?;
        if out.status.success() {
            Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
        } else {
            Err(AppError::Invalid(String::from_utf8_lossy(&out.stderr).trim().to_string()))
        }
    };
    let made = (|| -> AppResult<String> {
        with_index(&["read-tree", "HEAD"])?;
        with_index(&["add", "-A"])?;
        let tree = with_index(&["write-tree"])?;
        with_index(&["commit-tree", &tree, "-p", "HEAD", "-m", "CiraCLI task base"])
    })();
    let _ = std::fs::remove_file(&index);
    made
}

/// Adds a worktree on a new branch at the current commit, or at a snapshot that
/// includes uncommitted work. Returns the commit it started from.
fn add_worktree(repo: &Path, target: &Path, branch: &str, uncommitted: bool) -> AppResult<String> {
    let base = if uncommitted {
        snapshot(repo)?
    } else {
        String::from_utf8_lossy(&git(repo, &["rev-parse", "HEAD"])?).trim().to_string()
    };
    let target = target.to_string_lossy().to_string();
    git(repo, &["worktree", "add", "-b", branch, &target, &base])?;
    Ok(base)
}

/// Everything the task changed, committed or not, against where it started.
fn task_patch(worktree: &Path, base: &str) -> AppResult<(Vec<String>, Vec<u8>)> {
    git(worktree, &["add", "-A"])?;
    let names = git(worktree, &["diff", "--cached", "--name-only", base])?;
    let patch = git(worktree, &["diff", "--cached", "--binary", base])?;
    let files = String::from_utf8_lossy(&names).lines().map(String::from).collect();
    Ok((files, patch))
}

struct Workspace {
    repo: PathBuf,
    worktree: PathBuf,
    base: String,
}

fn workspace(db: &Db, conversation_id: &str) -> AppResult<Workspace> {
    let conn = db.0.lock().unwrap();
    let conv = service::get(&conn, conversation_id)?;
    let project = conv
        .project_id
        .ok_or_else(|| AppError::Invalid("this chat has no project".into()))?;
    if conv.workdir.is_empty() {
        return Err(AppError::Invalid("this task works directly in the project folder".into()));
    }
    let base = conn.query_row("SELECT base_ref FROM conversations WHERE id = ?1", [conversation_id], |r| r.get(0))?;
    Ok(Workspace {
        repo: PathBuf::from(project_service::get(&conn, &project)?.root),
        worktree: PathBuf::from(conv.workdir),
        base,
    })
}

#[tauri::command]
pub async fn task_create(
    app: AppHandle,
    db: State<'_, Db>,
    project_id: String,
    title: String,
    role: String,
    isolated: bool,
    provider: String,
    model: String,
    include_uncommitted: Option<bool>,
) -> AppResult<Conversation> {
    if role_instructions(&role).is_empty() {
        return Err(AppError::Invalid("role must be research, implement or review".into()));
    }
    let project = project_service::get(&db.0.lock().unwrap(), &project_id)?;
    let conv = {
        let conn = db.0.lock().unwrap();
        service::create(&conn, Some(&project_id), Some(&title), &provider, &model, "chat", 1_000_000)?
    };
    let (mut workdir, mut base) = (String::new(), String::new());
    if isolated {
        let dir = app
            .path()
            .app_data_dir()
            .map_err(|e| AppError::Internal(e.to_string()))?
            .join("worktrees");
        std::fs::create_dir_all(&dir)?;
        let target = dir.join(&conv.id);
        let branch = format!("ciracli/{role}-{}", &conv.id[..8]);
        match add_worktree(Path::new(&project.root), &target, &branch, include_uncommitted.unwrap_or(false)) {
            Ok(commit) => {
                base = commit;
                workdir = target.to_string_lossy().to_string();
            }
            Err(e) => {
                service::delete(&db.0.lock().unwrap(), &conv.id)?;
                return Err(AppError::Invalid(format!(
                    "Could not create an isolated workspace (the project needs git and one commit): {e}"
                )));
            }
        }
    }
    let conn = db.0.lock().unwrap();
    conn.execute(
        "UPDATE conversations SET role = ?2, workdir = ?3, base_ref = ?4 WHERE id = ?1",
        params![conv.id, role, workdir, base],
    )?;
    service::get(&conn, &conv.id)
}

/// A reviewer chat that looks at another task's workspace.
#[tauri::command]
pub async fn task_review(
    db: State<'_, Db>,
    conversation_id: String,
    provider: String,
    model: String,
) -> AppResult<Conversation> {
    let conn = db.0.lock().unwrap();
    let source = service::get(&conn, &conversation_id)?;
    let project_id = source.project_id.ok_or_else(|| AppError::Invalid("this chat has no project".into()))?;
    let base: String =
        conn.query_row("SELECT base_ref FROM conversations WHERE id = ?1", [&conversation_id], |r| r.get(0))?;
    let title = format!("Review: {}", source.title);
    let conv = service::create(&conn, Some(&project_id), Some(&title), &provider, &model, "chat", 1_000_000)?;
    conn.execute(
        "UPDATE conversations SET role = 'review', workdir = ?2, base_ref = ?3 WHERE id = ?1",
        params![conv.id, source.workdir, base],
    )?;
    service::get(&conn, &conv.id)
}

#[tauri::command]
pub async fn task_diff(db: State<'_, Db>, conversation_id: String) -> AppResult<TaskDiff> {
    let ws = workspace(&db, &conversation_id)?;
    let (files, patch) = task_patch(&ws.worktree, &ws.base)?;
    const LIMIT: usize = 200_000;
    let truncated = patch.len() > LIMIT;
    let patch = String::from_utf8_lossy(&patch[..patch.len().min(LIMIT)]).into_owned();
    Ok(TaskDiff { files, patch, truncated })
}

/// Brings a task's changes into the project as uncommitted edits, to be
/// reviewed there. Nothing is changed if they do not apply cleanly.
#[tauri::command]
pub async fn task_apply(db: State<'_, Db>, conversation_id: String) -> AppResult<usize> {
    let ws = workspace(&db, &conversation_id)?;
    let (files, patch) = task_patch(&ws.worktree, &ws.base)?;
    if patch.is_empty() {
        return Err(AppError::Invalid("this task has not changed anything yet".into()));
    }
    git_with_input(&ws.repo, &["apply", "--check", "--whitespace=nowarn"], Some(&patch)).map_err(|e| {
        AppError::Invalid(format!("The project has moved on and these changes no longer apply cleanly: {e}"))
    })?;
    git_with_input(&ws.repo, &["apply", "--whitespace=nowarn"], Some(&patch))?;
    crate::settings::log(
        &db.0.lock().unwrap(),
        None,
        Some(&conversation_id),
        "task",
        &format!("Brought {} task file(s) into the project", files.len()),
    );
    Ok(files.len())
}

/// Deletes the task's workspace and branch. The chat stays.
#[tauri::command]
pub async fn task_discard(db: State<'_, Db>, conversation_id: String) -> AppResult<()> {
    let ws = workspace(&db, &conversation_id)?;
    let target = ws.worktree.to_string_lossy().to_string();
    let branch = git(&ws.worktree, &["rev-parse", "--abbrev-ref", "HEAD"])
        .map(|b| String::from_utf8_lossy(&b).trim().to_string())
        .unwrap_or_default();
    git(&ws.repo, &["worktree", "remove", "--force", &target])?;
    crate::settings::log(&db.0.lock().unwrap(), None, Some(&conversation_id), "task", "Removed a task workspace");
    // Only ever delete the branches this feature creates.
    if branch.starts_with("ciracli/") {
        let _ = git(&ws.repo, &["branch", "-D", &branch]);
    }
    db.0.lock().unwrap().execute(
        "UPDATE conversations SET workdir = '', base_ref = '' WHERE id = ?1",
        [&conversation_id],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn task_changes_stay_isolated_until_applied() {
        let root = std::env::temp_dir().join(format!("ciracli-task-{}", uuid::Uuid::new_v4()));
        let (repo, work) = (root.join("repo"), root.join("work"));
        std::fs::create_dir_all(&repo).unwrap();
        let run = |args: &[&str]| git(&repo, args).unwrap();
        run(&["init", "-q"]);
        run(&["config", "user.email", "t@t"]);
        run(&["config", "user.name", "t"]);
        run(&["config", "core.autocrlf", "false"]);
        std::fs::write(repo.join("a.txt"), "one\n").unwrap();
        run(&["add", "-A"]);
        run(&["commit", "-qm", "init"]);

        let base = add_worktree(&repo, &work, "ciracli/implement-test", false).unwrap();
        std::fs::write(work.join("a.txt"), "two\n").unwrap();
        std::fs::write(work.join("b.txt"), "new\n").unwrap();
        assert_eq!(std::fs::read_to_string(repo.join("a.txt")).unwrap(), "one\n");

        let (files, patch) = task_patch(&work, &base).unwrap();
        assert_eq!(files, vec!["a.txt", "b.txt"]);
        git_with_input(&repo, &["apply"], Some(&patch)).unwrap();
        assert_eq!(std::fs::read_to_string(repo.join("a.txt")).unwrap(), "two\n");
        assert!(repo.join("b.txt").exists());
        let _ = std::fs::remove_dir_all(&root);
    }
}
