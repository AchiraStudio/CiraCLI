use crate::app::errors::{AppError, AppResult};
use crate::mcp::service::ALL_TARGETS;
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Skill {
    pub id: String,
    pub name: String,
    pub description: String,
    pub instructions: String,
    pub tags: Vec<String>,
    pub category: String,
    pub version: String,
    pub scope: String,
    pub project_id: Option<String>,
    pub source_cli: String,
    pub source_path: String,
    pub enabled: bool,
    pub targets: Vec<String>,
    pub supporting_files: Vec<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillDirectory {
    pub id: String,
    pub path: String,
    pub label: String,
    pub scope: String,
    pub project_id: Option<String>,
    pub enabled: bool,
    pub created_at: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillUpsertInput {
    pub id: Option<String>,
    pub name: String,
    pub description: Option<String>,
    pub instructions: Option<String>,
    pub tags: Option<Vec<String>>,
    pub category: Option<String>,
    pub version: Option<String>,
    pub scope: Option<String>,
    pub project_id: Option<String>,
    pub source_cli: Option<String>,
    pub source_path: Option<String>,
    pub enabled: Option<bool>,
    pub targets: Option<Vec<String>>,
}

fn map_skill(row: &Row<'_>) -> rusqlite::Result<Skill> {
    let tags_json: String = row.get(4)?;
    let targets_json: String = row.get(12)?;
    Ok(Skill {
        id: row.get(0)?,
        name: row.get(1)?,
        description: row.get(2)?,
        instructions: row.get(3)?,
        tags: serde_json::from_str(&tags_json).unwrap_or_default(),
        category: row.get(5)?,
        version: row.get(6)?,
        scope: row.get(7)?,
        project_id: row.get(8)?,
        source_cli: row.get(9)?,
        source_path: row.get(10)?,
        enabled: row.get::<_, i64>(11)? != 0,
        targets: serde_json::from_str(&targets_json).unwrap_or_default(),
        supporting_files: Vec::new(),
        created_at: row.get(13)?,
        updated_at: row.get(14)?,
    })
}

const SELECT_SQL: &str = "
SELECT id, name, description, instructions, tags, category, version, scope,
       project_id, source_cli, source_path, enabled, targets, created_at, updated_at
FROM skills";

pub fn list(conn: &Connection, project_id: Option<&str>) -> AppResult<Vec<Skill>> {
    let mut stmt = conn.prepare(&format!(
        "{SELECT_SQL} WHERE scope = 'global' OR (?1 IS NOT NULL AND project_id = ?1) ORDER BY name COLLATE NOCASE ASC"
    ))?;
    let rows = stmt.query_map([project_id], map_skill)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn get(conn: &Connection, id: &str) -> AppResult<Skill> {
    conn.query_row(&format!("{SELECT_SQL} WHERE id = ?1"), [id], map_skill)
        .optional()?
        .ok_or_else(|| AppError::NotFound(format!("skill {id}")))
}

pub fn active_for_run(conn: &Connection, project_id: Option<&str>, provider: &str) -> AppResult<Vec<Skill>> {
    let all = list(conn, project_id)?;
    Ok(all
        .into_iter()
        .filter(|s| s.enabled && s.targets.iter().any(|t| t == provider))
        .collect())
}

/// Raises the last number of a version like `1.0.0`.
fn bump(version: &str) -> String {
    let (head, last) = version.rsplit_once('.').unwrap_or(("", version));
    match last.parse::<u32>() {
        Ok(n) if head.is_empty() => (n + 1).to_string(),
        Ok(n) => format!("{head}.{}", n + 1),
        Err(_) => format!("{version}.1"),
    }
}

pub fn upsert(conn: &Connection, input: SkillUpsertInput) -> AppResult<Skill> {
    let name = input.name.trim().to_string();
    if name.is_empty() {
        return Err(AppError::Invalid("skill name cannot be empty".into()));
    }
    let description = input.description.unwrap_or_default();
    let instructions = input.instructions.unwrap_or_default();
    let tags = input.tags.unwrap_or_default();
    let category = input
        .category
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "general".into());
    let asked_version = input.version.filter(|s| !s.trim().is_empty());
    let scope = match input.scope.as_deref() {
        Some("project") if input.project_id.is_some() => "project".to_string(),
        _ => "global".to_string(),
    };
    let project_id = if scope == "project" { input.project_id } else { None };
    let source_cli = input
        .source_cli
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "ciracli".into());
    let source_path = input.source_path.unwrap_or_default();
    let enabled = input.enabled.unwrap_or(true);
    let targets = input
        .targets
        .unwrap_or_else(|| ALL_TARGETS.iter().map(|s| s.to_string()).collect());

    let tags_json = serde_json::to_string(&tags).unwrap_or_else(|_| "[]".into());
    let targets_json = serde_json::to_string(&targets).unwrap_or_else(|_| "[]".into());

    let existing_id: Option<String> = if let Some(ref id) = input.id {
        Some(id.clone())
    } else {
        conn.query_row("SELECT id FROM skills WHERE name = ?1", [&name], |r| r.get(0))
            .optional()?
    };

    if let Some(id) = existing_id {
        // A changed skill is a new version, unless the user numbered it.
        let version = match get(conn, &id) {
            Ok(old) => match asked_version {
                Some(asked) if asked != old.version => asked,
                _ if old.instructions != instructions => bump(&old.version),
                _ => old.version,
            },
            Err(_) => asked_version.unwrap_or_else(|| "1.0.0".into()),
        };
        conn.execute(
            "UPDATE skills SET name=?2, description=?3, instructions=?4, tags=?5, category=?6,
             version=?7, scope=?8, project_id=?9, source_cli=?10, source_path=?11,
             enabled=?12, targets=?13, updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now')
             WHERE id=?1",
            params![
                id,
                name,
                description,
                instructions,
                tags_json,
                category,
                version,
                scope,
                project_id,
                source_cli,
                source_path,
                enabled as i64,
                targets_json
            ],
        )?;
        get(conn, &id)
    } else {
        let id = uuid::Uuid::new_v4().to_string();
        let version = asked_version.unwrap_or_else(|| "1.0.0".into());
        conn.execute(
            "INSERT INTO skills (id, name, description, instructions, tags, category, version,
             scope, project_id, source_cli, source_path, enabled, targets)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)",
            params![
                id,
                name,
                description,
                instructions,
                tags_json,
                category,
                version,
                scope,
                project_id,
                source_cli,
                source_path,
                enabled as i64,
                targets_json
            ],
        )?;
        get(conn, &id)
    }
}

pub fn set_enabled(conn: &Connection, id: &str, enabled: bool) -> AppResult<Skill> {
    conn.execute(
        "UPDATE skills SET enabled=?2, updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id=?1",
        params![id, enabled as i64],
    )?;
    get(conn, id)
}

pub fn set_targets(conn: &Connection, id: &str, targets: Vec<String>) -> AppResult<Skill> {
    let json = serde_json::to_string(&targets).unwrap_or_else(|_| "[]".into());
    conn.execute(
        "UPDATE skills SET targets=?2, updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id=?1",
        params![id, json],
    )?;
    get(conn, id)
}

pub fn touch(conn: &Connection, id: &str) -> AppResult<Skill> {
    conn.execute(
        "UPDATE skills SET updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id=?1",
        [id],
    )?;
    get(conn, id)
}

pub fn remove(conn: &Connection, id: &str) -> AppResult<()> {
    conn.execute("DELETE FROM skills WHERE id = ?1", [id])?;
    Ok(())
}

fn map_dir(row: &Row<'_>) -> rusqlite::Result<SkillDirectory> {
    Ok(SkillDirectory {
        id: row.get(0)?,
        path: row.get(1)?,
        label: row.get(2)?,
        scope: row.get(3)?,
        project_id: row.get(4)?,
        enabled: row.get::<_, i64>(5)? != 0,
        created_at: row.get(6)?,
    })
}

pub fn list_dirs(conn: &Connection, project_id: Option<&str>) -> AppResult<Vec<SkillDirectory>> {
    let mut stmt = conn.prepare(
        "SELECT id, path, label, scope, project_id, enabled, created_at
         FROM skill_directories
         WHERE scope = 'global' OR (?1 IS NOT NULL AND project_id = ?1)
         ORDER BY created_at DESC",
    )?;
    let rows = stmt.query_map([project_id], map_dir)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn add_dir(
    conn: &Connection,
    path: &str,
    label: Option<&str>,
    scope: Option<&str>,
    project_id: Option<String>,
) -> AppResult<SkillDirectory> {
    let canonical = crate::projects::service::canonical_dir(std::path::Path::new(path))?;
    let path_str = canonical.to_string_lossy().to_string();
    let scope = match scope {
        Some("project") if project_id.is_some() => "project",
        _ => "global",
    };
    let pid = if scope == "project" { project_id } else { None };
    let default_label = canonical
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "Custom skills".into());
    let label = label
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&default_label)
        .to_string();

    let existing: Option<String> = conn
        .query_row("SELECT id FROM skill_directories WHERE path = ?1", [&path_str], |r| r.get(0))
        .optional()?;
    let id = if let Some(eid) = existing {
        conn.execute(
            "UPDATE skill_directories SET label=?2, scope=?3, project_id=?4, enabled=1 WHERE id=?1",
            params![eid, label, scope, pid],
        )?;
        eid
    } else {
        let nid = uuid::Uuid::new_v4().to_string();
        conn.execute(
            "INSERT INTO skill_directories (id, path, label, scope, project_id, enabled)
             VALUES (?1, ?2, ?3, ?4, ?5, 1)",
            params![nid, path_str, label, scope, pid],
        )?;
        nid
    };
    conn.query_row(
        "SELECT id, path, label, scope, project_id, enabled, created_at FROM skill_directories WHERE id = ?1",
        [&id],
        map_dir,
    )
    .map_err(Into::into)
}

pub fn remove_dir(conn: &Connection, id: &str) -> AppResult<()> {
    conn.execute("DELETE FROM skill_directories WHERE id = ?1", [id])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::open_memory;

    #[test]
    fn upsert_and_filter_active_skills() {
        let conn = open_memory();
        let s = upsert(
            &conn,
            SkillUpsertInput {
                id: None,
                name: "rust-review".into(),
                description: Some("Review Rust code".into()),
                instructions: Some("Check ownership and error handling.".into()),
                tags: Some(vec!["rust".into()]),
                category: None,
                version: None,
                scope: None,
                project_id: None,
                source_cli: None,
                source_path: None,
                enabled: Some(true),
                targets: None,
            },
        )
        .unwrap();
        assert_eq!(s.targets.len(), ALL_TARGETS.len());
        assert_eq!(active_for_run(&conn, None, "claude_code").unwrap().len(), 1);
        set_enabled(&conn, &s.id, false).unwrap();
        assert_eq!(active_for_run(&conn, None, "claude_code").unwrap().len(), 0);
    }
}
