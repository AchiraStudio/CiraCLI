//! Connects to an MCP server the way a CLI would, to report whether it works and
//! which tools it offers.
use super::service::McpServer;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::Path;
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const TIMEOUT: Duration = Duration::from_secs(25);

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpTool {
    pub name: String,
    #[serde(default)]
    pub description: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpCheck {
    pub ok: bool,
    pub server_info: String,
    pub tools: Vec<McpTool>,
    pub error: String,
    /// What the server printed to stderr.
    pub log: String,
    pub checked_at: String,
    pub last_ok_at: Option<String>,
    pub elapsed_ms: u64,
    /// Names of the resources the server offers, when it says it has any.
    #[serde(default)]
    pub resources: Vec<String>,
}

fn request(id: u8, method: &str, params: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })
}

fn hello() -> Value {
    request(1, "initialize", json!({
        "protocolVersion": "2025-06-18",
        "capabilities": {},
        "clientInfo": { "name": "CiraCLI", "version": env!("CARGO_PKG_VERSION") },
    }))
}

fn initialized() -> Value {
    json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })
}

fn server_info(reply: &Value) -> String {
    let info = &reply["result"]["serverInfo"];
    let name = info["name"].as_str().unwrap_or_default();
    let version = info["version"].as_str().unwrap_or_default();
    format!("{name} {version}").trim().to_string()
}

fn tools_of(reply: &Value) -> Vec<McpTool> {
    reply["result"]["tools"]
        .as_array()
        .map(|list| {
            list.iter()
                .filter_map(|t| {
                    Some(McpTool {
                        name: t["name"].as_str()?.to_string(),
                        description: t["description"].as_str().unwrap_or_default().chars().take(240).collect(),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Server name, tools and resource names.
type Answer = (String, Vec<McpTool>, Vec<String>);

fn resources_of(reply: &Value) -> Vec<String> {
    reply["result"]["resources"]
        .as_array()
        .map(|list| {
            list.iter()
                .filter_map(|r| r["name"].as_str().or_else(|| r["uri"].as_str()))
                .map(|n| n.chars().take(120).collect())
                .take(100)
                .collect()
        })
        .unwrap_or_default()
}

fn rpc_error(reply: &Value) -> Result<(), String> {
    match reply.get("error") {
        Some(e) => Err(format!("Server error: {}", e["message"].as_str().unwrap_or("unknown"))),
        None => Ok(()),
    }
}

/// Never returns an error: a failed connection is a result worth showing.
/// `root` is the open project: its `.mcp.json` may name commands relative to it.
pub fn check(server: &McpServer, env_values: &BTreeMap<String, String>, root: Option<&Path>) -> McpCheck {
    let started = Instant::now();
    let log = Arc::new(Mutex::new(String::new()));
    let outcome = if server.transport == "stdio" {
        check_stdio(server, env_values, root, &log)
    } else {
        check_http(&server.url)
    };
    let mut report = McpCheck {
        elapsed_ms: started.elapsed().as_millis() as u64,
        log: log.lock().map(|l| l.clone()).unwrap_or_default(),
        ..Default::default()
    };
    match outcome {
        Ok((info, tools, resources)) => {
            report.ok = true;
            report.server_info = info;
            report.tools = tools;
            report.resources = resources;
        }
        Err(error) => report.error = error,
    }
    report
}

fn read_reply(lines: &Receiver<String>, id: u8, deadline: Instant) -> Result<Value, String> {
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        let line = lines.recv_timeout(left).map_err(|e| match e {
            mpsc::RecvTimeoutError::Timeout => format!("No reply within {}s.", TIMEOUT.as_secs()),
            mpsc::RecvTimeoutError::Disconnected => "The server process exited before replying.".to_string(),
        })?;
        // Servers may print banners or notifications between replies.
        if let Ok(value) = serde_json::from_str::<Value>(line.trim())
            && value["id"] == id
        {
            rpc_error(&value)?;
            return Ok(value);
        }
    }
}

fn kill_tree(child: &mut Child) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = Command::new("taskkill")
            .args(["/PID", &child.id().to_string(), "/T", "/F"])
            .creation_flags(0x0800_0000)
            .output();
    }
    let _ = child.kill();
    let _ = child.wait();
}

fn check_stdio(
    server: &McpServer,
    env_values: &BTreeMap<String, String>,
    root: Option<&Path>,
    log: &Arc<Mutex<String>>,
) -> Result<Answer, String> {
    // Windows resolves a relative program against our own folder, not the child's.
    let in_project = root
        .filter(|_| server.command.contains(['/', '\\']) && Path::new(&server.command).is_relative())
        .map(|r| r.join(&server.command))
        .filter(|p| p.is_file());
    // `npx`, `uvx` and friends are often `.cmd` shims, which need their full path.
    let program = in_project
        .map(|p| p.to_string_lossy().into_owned())
        .or_else(|| {
            crate::providers::discovery::find_binary(&[
                &server.command,
                &format!("{}.exe", server.command),
                &format!("{}.cmd", server.command),
            ])
        })
        .unwrap_or_else(|| server.command.clone());
    let mut cmd = Command::new(program);
    if let Some(root) = root {
        cmd.current_dir(root);
    }
    cmd.args(&server.args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    for (key, value) in &server.env {
        if let Some(real) = value.starts_with("${").then(|| env_values.get(key)).flatten() {
            cmd.env(key, real);
        } else if !value.starts_with("${") {
            cmd.env(key, value);
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let mut child = cmd.spawn().map_err(|e| format!("Could not start `{}`: {e}", server.command))?;

    let (tx, rx) = mpsc::channel();
    if let Some(out) = child.stdout.take() {
        std::thread::spawn(move || {
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
    }
    if let Some(err) = child.stderr.take() {
        let log = log.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(err).lines().map_while(Result::ok) {
                if let Ok(mut buf) = log.lock()
                    && buf.len() < 4_000
                {
                    buf.push_str(&line);
                    buf.push('\n');
                }
            }
        });
    }

    let deadline = Instant::now() + TIMEOUT;
    let result = (|| {
        let mut stdin = child.stdin.take().ok_or("No input pipe.")?;
        let mut send = |message: Value| {
            writeln!(stdin, "{message}").and_then(|_| stdin.flush()).map_err(|e| format!("Server closed its input: {e}"))
        };
        send(hello())?;
        let greeting = read_reply(&rx, 1, deadline)?;
        let info = server_info(&greeting);
        send(initialized())?;
        send(request(2, "tools/list", json!({})))?;
        let tools = tools_of(&read_reply(&rx, 2, deadline)?);
        let mut resources = Vec::new();
        if greeting["result"]["capabilities"]["resources"].is_object() {
            send(request(3, "resources/list", json!({})))?;
            // Listing resources is extra; a server that fails at it still works.
            resources = read_reply(&rx, 3, deadline).map(|r| resources_of(&r)).unwrap_or_default();
        }
        Ok((info, tools, resources))
    })();
    kill_tree(&mut child);
    result
}

/// A streamable HTTP reply is either plain JSON or server-sent events.
fn parse_http_reply(body: &str, id: u8) -> Result<Value, String> {
    let found = serde_json::from_str::<Value>(body.trim()).ok().or_else(|| {
        body.lines()
            .filter_map(|l| l.strip_prefix("data:"))
            .filter_map(|d| serde_json::from_str::<Value>(d.trim()).ok())
            .find(|v| v["id"] == id)
    });
    let value = found.ok_or("The server did not send a JSON-RPC reply.")?;
    rpc_error(&value)?;
    Ok(value)
}

fn check_http(url: &str) -> Result<Answer, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(TIMEOUT))
        .http_status_as_error(false)
        .build()
        .into();
    let mut session: Option<String> = None;
    let mut post = |message: Value| -> Result<String, String> {
        let mut req = agent
            .post(url)
            .header("content-type", "application/json")
            .header("accept", "application/json, text/event-stream");
        if let Some(id) = &session {
            req = req.header("mcp-session-id", id);
        }
        let mut res = req.send(message.to_string()).map_err(|e| format!("Could not connect: {e}"))?;
        let status = res.status().as_u16();
        if status == 401 || status == 403 {
            return Err(format!("The server needs a sign-in (HTTP {status})."));
        }
        if status >= 400 {
            return Err(format!("The server answered HTTP {status}."));
        }
        if let Some(id) = res.headers().get("mcp-session-id").and_then(|v| v.to_str().ok()) {
            session = Some(id.to_string());
        }
        res.body_mut().read_to_string().map_err(|e| format!("Could not read the reply: {e}"))
    };

    let greeting = parse_http_reply(&post(hello())?, 1)?;
    let info = server_info(&greeting);
    post(initialized())?;
    let tools = tools_of(&parse_http_reply(&post(request(2, "tools/list", json!({})))?, 2)?);
    let mut resources = Vec::new();
    if greeting["result"]["capabilities"]["resources"].is_object() {
        resources = post(request(3, "resources/list", json!({})))
            .and_then(|body| parse_http_reply(&body, 3))
            .map(|r| resources_of(&r))
            .unwrap_or_default();
    }
    Ok((info, tools, resources))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_plain_and_event_stream_replies() {
        let plain = r#"{"jsonrpc":"2.0","id":2,"result":{"tools":[{"name":"a","description":"does a"}]}}"#;
        assert_eq!(tools_of(&parse_http_reply(plain, 2).unwrap())[0].name, "a");
        let sse = format!("event: message\ndata: {plain}\n\n");
        assert_eq!(tools_of(&parse_http_reply(&sse, 2).unwrap()).len(), 1);
        assert!(parse_http_reply(r#"{"id":1,"error":{"message":"nope"}}"#, 1).unwrap_err().contains("nope"));
    }
}
