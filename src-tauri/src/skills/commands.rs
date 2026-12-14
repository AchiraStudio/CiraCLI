use super::service::{self, Skill, SkillDirectory, SkillUpsertInput};
use super::sync::{self, DiscoveredSkill, SkillSyncPreviewItem, SkillSyncReportItem};
use crate::app::errors::{AppError, AppResult};
use crate::database::Db;
use crate::projects::service as project_service;
use std::path::PathBuf;
use tauri::State;

#[tauri::command]
pub async fn skill_list(db: State<'_, Db>, project_id: Option<String>) -> AppResult<Vec<Skill>> {
    service::list(&db.0.lock().unwrap(), project_id.as_deref())
}

#[tauri::command]
pub async fn skill_upsert(db: State<'_, Db>, input: SkillUpsertInput) -> AppResult<Skill> {
    service::upsert(&db.0.lock().unwrap(), input)
}

#[tauri::command]
pub async fn skill_set_enabled(db: State<'_, Db>, id: String, enabled: bool) -> AppResult<Skill> {
    service::set_enabled(&db.0.lock().unwrap(), &id, enabled)
}

#[tauri::command]
pub async fn skill_set_targets(db: State<'_, Db>, id: String, targets: Vec<String>) -> AppResult<Skill> {
    service::set_targets(&db.0.lock().unwrap(), &id, targets)
}

#[tauri::command]
pub async fn skill_remove(db: State<'_, Db>, id: String) -> AppResult<()> {
    service::remove(&db.0.lock().unwrap(), &id)
}

#[tauri::command]
pub async fn skill_dir_list(db: State<'_, Db>, project_id: Option<String>) -> AppResult<Vec<SkillDirectory>> {
    service::list_dirs(&db.0.lock().unwrap(), project_id.as_deref())
}

#[tauri::command]
pub async fn skill_dir_add(
    db: State<'_, Db>,
    path: String,
    label: Option<String>,
    scope: Option<String>,
    project_id: Option<String>,
) -> AppResult<SkillDirectory> {
    service::add_dir(&db.0.lock().unwrap(), &path, label.as_deref(), scope.as_deref(), project_id)
}

#[tauri::command]
pub async fn skill_dir_remove(db: State<'_, Db>, id: String) -> AppResult<()> {
    service::remove_dir(&db.0.lock().unwrap(), &id)
}

#[tauri::command]
pub async fn skill_discover(db: State<'_, Db>, project_id: Option<String>) -> AppResult<Vec<DiscoveredSkill>> {
    let (root, custom_dirs) = {
        let conn = db.0.lock().unwrap();
        let root = match project_id.as_deref() {
            Some(pid) => Some(PathBuf::from(project_service::get(&conn, pid)?.root)),
            None => None,
        };
        let dirs = service::list_dirs(&conn, project_id.as_deref()).unwrap_or_default();
        (root, dirs)
    };
    tauri::async_runtime::spawn_blocking(move || sync::discover_from_clis(root.as_deref(), &custom_dirs))
        .await
        .map_err(|e| AppError::Internal(e.to_string()))
}

#[tauri::command]
pub async fn skill_import(
    db: State<'_, Db>,
    items: Vec<DiscoveredSkill>,
    scope: Option<String>,
    project_id: Option<String>,
) -> AppResult<Vec<Skill>> {
    let scope = scope.unwrap_or_else(|| "global".into());
    let conn = db.0.lock().unwrap();
    let mut imported = Vec::new();
    for item in items {
        imported.push(service::upsert(&conn, sync::to_upsert(item, &scope, project_id.clone()))?);
    }
    Ok(imported)
}

#[tauri::command]
pub async fn skill_import_path(
    db: State<'_, Db>,
    path: String,
    scope: Option<String>,
    project_id: Option<String>,
) -> AppResult<Vec<Skill>> {
    let p = PathBuf::from(&path);
    let found = tauri::async_runtime::spawn_blocking(move || sync::discover_from_path(&p, "custom"))
        .await
        .map_err(|e| AppError::Internal(e.to_string()))??;
    if found.is_empty() {
        return Err(AppError::Invalid("no SKILL.md or markdown skill files found at that path".into()));
    }
    let scope = scope.unwrap_or_else(|| "global".into());
    let conn = db.0.lock().unwrap();
    let mut imported = Vec::new();
    for item in found {
        imported.push(service::upsert(&conn, sync::to_upsert(item, &scope, project_id.clone()))?);
    }
    Ok(imported)
}

#[tauri::command]
pub async fn skill_sync_preview(
    db: State<'_, Db>,
    scope: String,
    project_id: Option<String>,
    targets: Vec<String>,
) -> AppResult<Vec<SkillSyncPreviewItem>> {
    let (skills, root) = {
        let conn = db.0.lock().unwrap();
        let skills = service::list(&conn, project_id.as_deref())?;
        let root = match project_id {
            Some(pid) => Some(PathBuf::from(project_service::get(&conn, &pid)?.root)),
            None => None,
        };
        (skills, root)
    };
    tauri::async_runtime::spawn_blocking(move || sync::preview_sync_to_clis(&skills, &scope, root.as_deref(), &targets))
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
}

#[tauri::command]
pub async fn skill_sync_to_clis(
    db: State<'_, Db>,
    scope: String,
    project_id: Option<String>,
    targets: Vec<String>,
) -> AppResult<Vec<SkillSyncReportItem>> {
    let (skills, root) = {
        let conn = db.0.lock().unwrap();
        let skills = service::list(&conn, project_id.as_deref())?;
        let root = match project_id {
            Some(pid) => Some(PathBuf::from(project_service::get(&conn, &pid)?.root)),
            None => None,
        };
        (skills, root)
    };
    tauri::async_runtime::spawn_blocking(move || sync::sync_to_clis(&skills, &scope, root.as_deref(), &targets))
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
}

/// Writes one skill out as a `SKILL.md` file.
#[tauri::command]
pub async fn skill_export(db: State<'_, Db>, id: String, path: String) -> AppResult<()> {
    let skill = service::get(&db.0.lock().unwrap(), &id)?;
    std::fs::write(path, sync::render_skill_markdown(&skill))?;
    Ok(())
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillPreview {
    /// How the agent gets it: from its own folders, in the prompt, or not at all.
    pub delivery: &'static str,
    pub text: String,
}

/// What one provider would actually receive for this skill.
#[tauri::command]
pub async fn skill_preview(
    db: State<'_, Db>,
    id: String,
    provider: String,
    project_id: Option<String>,
) -> AppResult<SkillPreview> {
    let (skill, root) = {
        let conn = db.0.lock().unwrap();
        let root = match project_id {
            Some(pid) => Some(crate::projects::service::get(&conn, &pid)?.root),
            None => None,
        };
        (service::get(&conn, &id)?, root)
    };
    if !skill.enabled || !skill.targets.iter().any(|t| t == &provider) {
        return Ok(SkillPreview {
            delivery: "Not delivered: the skill is off, or not assigned to this agent.",
            text: String::new(),
        });
    }
    if sync::is_native_skill(&provider, &skill.source_path, root.as_deref()) {
        return Ok(SkillPreview {
            delivery: "The agent loads this from its own skill folder; CiraCLI does not repeat it.",
            text: sync::render_skill_markdown(&skill),
        });
    }
    Ok(SkillPreview {
        delivery: "Listed in the prompt. The full text is sent when you call it with /name.",
        text: sync::format_skills_prompt(std::slice::from_ref(&skill), &[], None, &[]),
    })
}
