//! Running CiraCode's server, which the window shows in a frame.

use super::install;
use crate::app::errors::{AppError, AppResult};
use serde::{Deserialize, Serialize};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::Path;
use std::process::{Child, Stdio};
use std::time::{Duration, Instant};

/// A subdomain of the window's own address (`tauri.localhost`). Being the same
/// site, the editor's sign-in cookie works inside the frame.
const HOST: &str = "ciracode.tauri.localhost";
const START_WITHIN: Duration = Duration::from_secs(60);

pub struct Server {
    child: Child,
    pub url: String,
}

impl Server {
    pub fn running(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    /// Ends the server with its extension hosts and terminals.
    pub fn stop(mut self) {
        let mut kill = std::process::Command::new("taskkill");
        kill.args(["/T", "/F", "/PID", &self.child.id().to_string()]);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            kill.creation_flags(0x0800_0000);
        }
        let _ = kill.output();
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Kept between runs: the browser files the editor's layout under its address,
/// so a new port would look like a new computer.
#[derive(Serialize, Deserialize)]
struct Address {
    port: u16,
    token: String,
}

fn free(port: u16) -> Option<u16> {
    TcpListener::bind((Ipv4Addr::LOCALHOST, port)).ok()?.local_addr().ok().map(|a| a.port())
}

fn address(root: &Path) -> AppResult<Address> {
    let file = root.join("server.json");
    let saved: Option<Address> = std::fs::read_to_string(&file).ok().and_then(|json| serde_json::from_str(&json).ok());
    let token = match &saved {
        Some(a) => a.token.clone(),
        None => format!("{}{}", uuid::Uuid::new_v4().simple(), uuid::Uuid::new_v4().simple()),
    };
    // A busy port is often a server left by a CiraCLI that was killed. Stand in next
    // to it, and go back to the saved port next time, so the settings come back.
    let kept = saved.map(|a| a.port);
    let port = kept
        .and_then(|p| (p..=p.saturating_add(5)).find_map(free))
        .or_else(|| free(0))
        .ok_or_else(|| AppError::Invalid("No local port is free for CiraCode.".into()))?;
    std::fs::create_dir_all(root)?;
    let save = Address { port: kept.unwrap_or(port), token: token.clone() };
    std::fs::write(&file, serde_json::to_string(&save).map_err(|e| AppError::Internal(e.to_string()))?)?;
    Ok(Address { port, token })
}

/// Starts the server in `dir` and waits until it answers.
pub fn start(root: &Path, dir: &Path) -> AppResult<Server> {
    let Address { port, token } = address(root)?;
    let token_file = root.join("server-token");
    std::fs::write(&token_file, &token)?;
    let log = std::fs::File::create(root.join("server.log"))?;

    let mut command = install::server_command(dir);
    command
        .args(["--host", "127.0.0.1", "--port", &port.to_string()])
        .arg("--connection-token-file")
        .arg(&token_file)
        // Outside the version folders, so settings and extensions survive updates.
        .arg("--server-data-dir")
        .arg(root.join("server-data"))
        .args(["--accept-server-license-terms", "--enable-remote-auto-shutdown"])
        .env("CIRACLI_BRIDGE", root.join("bridge.json"))
        // A CiraCLI started from a VS Code terminal would otherwise pass these on.
        .env_remove("ELECTRON_RUN_AS_NODE")
        .env_remove("VSCODE_AGENT_FOLDER")
        .stdin(Stdio::null())
        .stdout(log.try_clone()?)
        .stderr(log);
    let mut server = Server { child: command.spawn()?, url: format!("http://{HOST}:{port}/?tkn={token}") };

    let begun = Instant::now();
    while TcpStream::connect((Ipv4Addr::LOCALHOST, port)).is_err() {
        if !server.running() || begun.elapsed() > START_WITHIN {
            server.stop();
            return Err(AppError::Invalid("CiraCode did not start. Its server.log says why.".into()));
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    Ok(server)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_its_address_until_the_port_is_taken() {
        let root = std::env::temp_dir().join(format!("ciracli-server-{}", uuid::Uuid::new_v4()));
        let first = address(&root).unwrap();
        let again = address(&root).unwrap();
        assert_eq!((again.port, again.token.as_str()), (first.port, first.token.as_str()));

        let taken = TcpListener::bind((Ipv4Addr::LOCALHOST, first.port)).unwrap();
        let moved = address(&root).unwrap();
        assert_ne!(moved.port, first.port);
        assert_eq!(moved.token, first.token);

        drop(taken);
        assert_eq!(address(&root).unwrap().port, first.port);
        let _ = std::fs::remove_dir_all(root);
    }
}
