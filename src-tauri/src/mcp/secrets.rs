//! Secret environment values of MCP servers live in the system's credential
//! store. The database and the frontend only ever see a marker.

use super::service::McpServer;
use crate::app::errors::{AppError, AppResult};
use crate::app::redact::is_secret_name;
use std::collections::BTreeMap;

const SERVICE: &str = "CiraCLI";
pub const MARKER: &str = "keyring:";

fn entry(server_id: &str, key: &str) -> AppResult<keyring::Entry> {
    keyring::Entry::new(SERVICE, &format!("mcp:{server_id}:{key}"))
        .map_err(|e| AppError::Internal(format!("credential store: {e}")))
}

/// Moves literal secrets out of `env`, leaving the marker in their place.
pub fn protect(server_id: &str, env: &mut BTreeMap<String, String>) -> AppResult<()> {
    for (key, value) in env.iter_mut() {
        // `${NAME}` points elsewhere and is not itself a secret.
        if value.is_empty() || value == MARKER || value.contains("${") || !is_secret_name(key) {
            continue;
        }
        entry(server_id, key)?
            .set_password(value)
            .map_err(|e| AppError::Internal(format!("could not store {key}: {e}")))?;
        *value = MARKER.to_string();
    }
    Ok(())
}

fn stored(server_id: &str, key: &str) -> Option<String> {
    entry(server_id, key).ok()?.get_password().ok()
}

/// The server with its real values, for starting it or writing its config.
pub fn resolve(server: &McpServer) -> McpServer {
    let mut server = server.clone();
    for (key, value) in server.env.iter_mut() {
        if value == MARKER {
            *value = stored(&server.id, key).unwrap_or_default();
        }
    }
    server
}

/// The environment variable a launch config refers to instead of the value.
pub fn variable(server_id: &str, key: &str) -> String {
    let id: String = server_id.chars().filter(char::is_ascii_alphanumeric).take(8).collect();
    format!("CIRACLI_MCP_{id}_{key}").to_ascii_uppercase()
}

/// The server as written to a launch config: placeholders, never values.
pub fn placeholders(server: &McpServer) -> McpServer {
    let mut server = server.clone();
    for (key, value) in server.env.iter_mut() {
        if value == MARKER {
            *value = format!("${{{}}}", variable(&server.id, key));
        }
    }
    server
}

/// The values behind those placeholders, handed to the agent's process.
pub fn env_pairs(servers: &[McpServer]) -> Vec<(String, String)> {
    servers
        .iter()
        .filter(|s| s.enabled)
        .flat_map(|s| {
            s.env.iter().filter(|(_, v)| *v == MARKER).filter_map(|(key, _)| {
                stored(&s.id, key).map(|value| (variable(&s.id, key), value))
            })
        })
        .collect()
}

pub fn forget(server: &McpServer) {
    for (key, value) in &server.env {
        if value == MARKER
            && let Ok(entry) = entry(&server.id, key)
        {
            let _ = entry.delete_credential();
        }
    }
}
