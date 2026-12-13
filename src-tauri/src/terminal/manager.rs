use super::buffer::Buffer;
use crate::app::errors::{AppError, AppResult};
use crate::database::Db;
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use portable_pty::{native_pty_system, ChildKiller, CommandBuilder, MasterPty, PtySize};
use serde::Serialize;
use std::{
    collections::HashMap,
    io::{Read, Write},
    sync::{Arc, Mutex},
};
use tauri::{AppHandle, Emitter, Manager};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalInfo {
    pub id: String,
    pub project_id: Option<String>,
    pub cwd: String,
    pub shell: String,
    pub running: bool,
    pub exit_code: Option<i32>,
}

#[derive(Clone, Serialize)]
struct OutputEvent<'a> {
    id: &'a str,
    seq: u64,
    data: String, // base64: output is bytes and may split UTF-8 sequences
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ExitEvent<'a> {
    id: &'a str,
    exit_code: Option<i32>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Attached {
    pub data: String,
    pub last_seq: u64,
    pub info: TerminalInfo,
}

struct Session {
    info: Arc<Mutex<TerminalInfo>>,
    buffer: Arc<Mutex<Buffer>>,
    writer: Mutex<Box<dyn Write + Send>>,
    master: Mutex<Box<dyn MasterPty + Send>>,
    killer: Mutex<Box<dyn ChildKiller + Send + Sync>>,
    pid: Option<u32>,
}

#[derive(Default)]
pub struct Terminals {
    sessions: Mutex<HashMap<String, Arc<Session>>>,
}

fn default_shell() -> (String, Vec<String>) {
    #[cfg(windows)]
    {
        ("powershell.exe".into(), vec!["-NoLogo".into()])
    }
    #[cfg(not(windows))]
    {
        (std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".into()), vec![])
    }
}

/// Kills the shell and everything it spawned.
fn kill_tree(pid: Option<u32>) {
    let Some(pid) = pid else { return };
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
            .output();
    }
    #[cfg(not(windows))]
    {
        // portable-pty makes the shell a session leader, so its pgid == pid.
        let _ = std::process::Command::new("kill").args(["-KILL", &format!("-{pid}")]).output();
    }
}

impl Terminals {
    pub fn open(
        &self,
        app: &AppHandle,
        project_id: Option<String>,
        cwd: String,
        cols: u16,
        rows: u16,
    ) -> AppResult<TerminalInfo> {
        let pty = native_pty_system()
            .openpty(PtySize { rows: rows.max(1), cols: cols.max(1), pixel_width: 0, pixel_height: 0 })
            .map_err(|e| AppError::Internal(format!("could not open terminal: {e}")))?;
        let (shell, args) = default_shell();
        let mut cmd = CommandBuilder::new(&shell);
        cmd.args(&args);
        cmd.cwd(&cwd);
        cmd.env("TERM", "xterm-256color");
        let mut child = pty
            .slave
            .spawn_command(cmd)
            .map_err(|e| AppError::Internal(format!("could not start {shell}: {e}")))?;
        drop(pty.slave);

        let mut reader = pty.master.try_clone_reader().map_err(|e| AppError::Internal(e.to_string()))?;
        let writer = pty.master.take_writer().map_err(|e| AppError::Internal(e.to_string()))?;

        let id = uuid::Uuid::new_v4().to_string();
        let info = TerminalInfo { id: id.clone(), project_id, cwd, shell, running: true, exit_code: None };
        let session = Arc::new(Session {
            info: Arc::new(Mutex::new(info.clone())),
            buffer: Arc::new(Mutex::new(Buffer::default())),
            writer: Mutex::new(writer),
            master: Mutex::new(pty.master),
            killer: Mutex::new(child.clone_killer()),
            pid: child.process_id(),
        });

        {
            let db = app.state::<Db>();
            db.0.lock().unwrap().execute(
                "INSERT INTO terminal_sessions (id, project_id, cwd, shell) VALUES (?1, ?2, ?3, ?4)",
                rusqlite::params![id, info.project_id, info.cwd, info.shell],
            )?;
        }

        // Output pump.
        {
            let (app, id, buffer) = (app.clone(), id.clone(), session.buffer.clone());
            std::thread::spawn(move || {
                let mut buf = [0u8; 8192];
                while let Ok(n) = reader.read(&mut buf) {
                    if n == 0 {
                        break;
                    }
                    let seq = buffer.lock().unwrap().push(&buf[..n]);
                    let _ = app.emit("terminal:output", OutputEvent { id: &id, seq, data: B64.encode(&buf[..n]) });
                }
            });
        }

        // Exit watcher.
        {
            let (app, id, info) = (app.clone(), id.clone(), session.info.clone());
            std::thread::spawn(move || {
                let code = child.wait().ok().map(|s| s.exit_code() as i32);
                {
                    let mut i = info.lock().unwrap();
                    i.running = false;
                    i.exit_code = code;
                }
                let db = app.state::<Db>();
                let _ = db.0.lock().unwrap().execute(
                    "UPDATE terminal_sessions SET ended_at = strftime('%Y-%m-%dT%H:%M:%fZ','now'), exit_code = ?2 WHERE id = ?1",
                    rusqlite::params![id, code],
                );
                let _ = app.emit("terminal:exit", ExitEvent { id: &id, exit_code: code });
            });
        }

        self.sessions.lock().unwrap().insert(id, session);
        tracing::info!(id = %info.id, cwd = %info.cwd, "terminal opened");
        Ok(info)
    }

    fn get(&self, id: &str) -> AppResult<Arc<Session>> {
        self.sessions.lock().unwrap().get(id).cloned().ok_or_else(|| AppError::NotFound(format!("terminal {id}")))
    }

    pub fn write(&self, id: &str, data: &[u8]) -> AppResult<()> {
        let s = self.get(id)?;
        let mut w = s.writer.lock().unwrap();
        w.write_all(data)?;
        w.flush()?;
        Ok(())
    }

    pub fn resize(&self, id: &str, cols: u16, rows: u16) -> AppResult<()> {
        let s = self.get(id)?;
        s.master
            .lock()
            .unwrap()
            .resize(PtySize { rows: rows.max(1), cols: cols.max(1), pixel_width: 0, pixel_height: 0 })
            .map_err(|e| AppError::Internal(e.to_string()))
    }

    /// Replays output after `after_seq` so reattaching never duplicates text.
    pub fn attach(&self, id: &str, after_seq: u64) -> AppResult<Attached> {
        let s = self.get(id)?;
        let (data, last_seq) = s.buffer.lock().unwrap().since(after_seq);
        let info = s.info.lock().unwrap().clone();
        Ok(Attached { data: B64.encode(data), last_seq, info })
    }

    pub fn list(&self) -> Vec<TerminalInfo> {
        self.sessions.lock().unwrap().values().map(|s| s.info.lock().unwrap().clone()).collect()
    }

    pub fn close(&self, id: &str) -> AppResult<()> {
        let s = self.sessions.lock().unwrap().remove(id).ok_or_else(|| AppError::NotFound(format!("terminal {id}")))?;
        Self::terminate(&s);
        Ok(())
    }

    pub fn close_all(&self) {
        let all: Vec<_> = self.sessions.lock().unwrap().drain().map(|(_, s)| s).collect();
        for s in all {
            Self::terminate(&s);
        }
    }

    fn terminate(s: &Session) {
        kill_tree(s.pid);
        let _ = s.killer.lock().unwrap().kill();
    }
}
