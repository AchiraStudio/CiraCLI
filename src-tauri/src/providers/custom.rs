//! Command-line agents the user describes themselves. CiraCLI runs them and
//! shows what they print; it cannot know more about them than that.

use super::discovery::{self, ModelOption, ProviderStatus};
use crate::app::errors::{AppError, AppResult};
use crate::database::Db;
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};
use std::path::Path;
use tauri::State;

pub const PREFIX: &str = "cli:";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CustomCli {
    pub id: String,
    pub name: String,
    /// Program name on PATH, or the full path to it.
    pub command: String,
    /// Arguments in order. `{model}` and `{prompt}` are filled in; with no
    /// `{prompt}` the prompt is written to the program's input.
    pub args: Vec<String>,
    pub models: Vec<String>,
}

fn map(r: &Row) -> rusqlite::Result<CustomCli> {
    Ok(CustomCli {
        id: r.get(0)?,
        name: r.get(1)?,
        command: r.get(2)?,
        args: serde_json::from_str(&r.get::<_, String>(3)?).unwrap_or_default(),
        models: serde_json::from_str(&r.get::<_, String>(4)?).unwrap_or_default(),
    })
}

const SELECT: &str = "SELECT id, name, command, args_json, models_json FROM custom_clis";

pub fn list(conn: &Connection) -> AppResult<Vec<CustomCli>> {
    let mut stmt = conn.prepare(&format!("{SELECT} ORDER BY name"))?;
    let rows = stmt.query_map([], map)?.collect::<Result<_, _>>()?;
    Ok(rows)
}

pub fn find(conn: &Connection, provider: &str) -> Option<CustomCli> {
    let id = provider.strip_prefix(PREFIX)?;
    conn.query_row(&format!("{SELECT} WHERE id = ?1"), [id], map)
        .optional()
        .ok()
        .flatten()
}

fn locate(command: &str) -> Option<String> {
    if Path::new(command).is_file() {
        return Some(command.to_string());
    }
    discovery::find_binary(&[&format!("{command}.exe"), &format!("{command}.cmd"), command])
}

fn status(cli: CustomCli) -> ProviderStatus {
    let path = locate(&cli.command);
    let names = if cli.models.is_empty() { vec!["default".to_string()] } else { cli.models };
    let models: Vec<ModelOption> = names
        .iter()
        .map(|m| ModelOption {
            id: m.clone(),
            label: m.clone(),
            family: "Custom".into(),
            effort: None,
            context_limit: 1_000_000,
        })
        .collect();
    ProviderStatus {
        id: format!("{PREFIX}{}", cli.id),
        name: cli.name,
        binary: cli.command,
        installed: path.is_some(),
        path,
        default_model: names[0].clone(),
        models,
        context_limit: 1_000_000,
        mcp_format: "none".into(),
        supports_effort: false,
    }
}

/// Custom CLIs shown next to the built-in ones.
pub fn statuses(conn: &Connection) -> Vec<ProviderStatus> {
    list(conn).unwrap_or_default().into_iter().map(status).collect()
}

/// The arguments for one request, and whether the prompt goes in as input.
pub fn arguments(template: &[String], model: &str, prompt: &str) -> (Vec<String>, bool) {
    let model = if model == "default" { "" } else { model };
    let via_stdin = !template.iter().any(|a| a.contains("{prompt}"));
    let args = template
        .iter()
        // A flag whose value would be empty is left out with it.
        .filter(|a| !(model.is_empty() && a.contains("{model}")))
        .map(|a| a.replace("{model}", model).replace("{prompt}", prompt))
        .collect();
    (args, via_stdin)
}

#[tauri::command]
pub async fn custom_cli_list(db: State<'_, Db>) -> AppResult<Vec<CustomCli>> {
    list(&db.0.lock().unwrap())
}

#[tauri::command]
pub async fn custom_cli_save(db: State<'_, Db>, input: CustomCli) -> AppResult<Vec<CustomCli>> {
    let (name, command) = (input.name.trim(), input.command.trim());
    if name.is_empty() || command.is_empty() {
        return Err(AppError::Invalid("a custom CLI needs a name and a command".into()));
    }
    let id = if input.id.is_empty() { uuid::Uuid::new_v4().to_string() } else { input.id.clone() };
    let clean = |list: &[String]| -> Vec<String> {
        list.iter().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()
    };
    let conn = db.0.lock().unwrap();
    conn.execute(
        "INSERT INTO custom_clis (id, name, command, args_json, models_json) VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT(id) DO UPDATE SET name = ?2, command = ?3, args_json = ?4, models_json = ?5",
        params![
            id,
            name,
            command,
            serde_json::to_string(&clean(&input.args)).unwrap_or_default(),
            serde_json::to_string(&clean(&input.models)).unwrap_or_default(),
        ],
    )?;
    crate::settings::log(&conn, None, None, "provider", &format!("Custom CLI saved: {name} ({command})"));
    list(&conn)
}

#[tauri::command]
pub async fn custom_cli_remove(db: State<'_, Db>, id: String) -> AppResult<Vec<CustomCli>> {
    let conn = db.0.lock().unwrap();
    conn.execute("DELETE FROM custom_clis WHERE id = ?1", [id])?;
    list(&conn)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fills_the_argument_template() {
        let template = ["run".to_string(), "--model={model}".into(), "{prompt}".into()];
        assert_eq!(arguments(&template, "m1", "hi"), (vec!["run".into(), "--model=m1".into(), "hi".into()], false));
        assert_eq!(arguments(&template[..2], "default", "hi"), (vec!["run".into()], true));
    }
}
