use super::service::{self, Skill, SkillDirectory, SkillUpsertInput};
use super::sync::{self, DiscoveredSkill, SkillFileContent, SkillSyncPreviewItem, SkillSyncReportItem};
use crate::app::errors::{AppError, AppResult};
use crate::database::Db;
use crate::projects::service as project_service;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager, State};
use tauri_plugin_opener::OpenerExt;

fn app_data_dir(app: &AppHandle) -> AppResult<PathBuf> {
    app.path()
        .app_data_dir()
        .map_err(|e| AppError::Internal(e.to_string()))
}

fn attach_files(app_dir: &Path, mut skill: Skill) -> Skill {
    skill.supporting_files = sync::list_skill_files(Some(app_dir), &skill);
    skill
}

#[tauri::command]
pub async fn skill_list(app: AppHandle, db: State<'_, Db>, project_id: Option<String>) -> AppResult<Vec<Skill>> {
    let app_dir = app_data_dir(&app)?;
    let skills = service::list(&db.0.lock().unwrap(), project_id.as_deref())?;
    tauri::async_runtime::spawn_blocking(move || {
        skills.into_iter().map(|s| attach_files(&app_dir, s)).collect()
    })
    .await
    .map_err(|e| AppError::Internal(e.to_string()))
}

#[tauri::command]
pub async fn skill_upsert(app: AppHandle, db: State<'_, Db>, input: SkillUpsertInput) -> AppResult<Skill> {
    let app_dir = app_data_dir(&app)?;
    let skill = service::upsert(&db.0.lock().unwrap(), input)?;
    tauri::async_runtime::spawn_blocking(move || attach_files(&app_dir, skill))
        .await
        .map_err(|e| AppError::Internal(e.to_string()))
}

#[tauri::command]
pub async fn skill_set_enabled(app: AppHandle, db: State<'_, Db>, id: String, enabled: bool) -> AppResult<Skill> {
    let app_dir = app_data_dir(&app)?;
    let skill = service::set_enabled(&db.0.lock().unwrap(), &id, enabled)?;
    tauri::async_runtime::spawn_blocking(move || attach_files(&app_dir, skill))
        .await
        .map_err(|e| AppError::Internal(e.to_string()))
}

#[tauri::command]
pub async fn skill_set_targets(
    app: AppHandle,
    db: State<'_, Db>,
    id: String,
    targets: Vec<String>,
) -> AppResult<Skill> {
    let app_dir = app_data_dir(&app)?;
    let skill = service::set_targets(&db.0.lock().unwrap(), &id, targets)?;
    tauri::async_runtime::spawn_blocking(move || attach_files(&app_dir, skill))
        .await
        .map_err(|e| AppError::Internal(e.to_string()))
}

#[tauri::command]
pub async fn skill_remove(app: AppHandle, db: State<'_, Db>, id: String) -> AppResult<()> {
    let app_dir = app_data_dir(&app)?;
    service::remove(&db.0.lock().unwrap(), &id)?;
    let _ = tauri::async_runtime::spawn_blocking(move || sync::remove_managed_dir(&app_dir, &id)).await;
    Ok(())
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
    app: AppHandle,
    db: State<'_, Db>,
    items: Vec<DiscoveredSkill>,
    scope: Option<String>,
    project_id: Option<String>,
) -> AppResult<Vec<Skill>> {
    let app_dir = app_data_dir(&app)?;
    let scope = scope.unwrap_or_else(|| "global".into());
    let imported: Vec<Skill> = {
        let conn = db.0.lock().unwrap();
        let mut list = Vec::new();
        for item in items {
            list.push(service::upsert(&conn, sync::to_upsert(item, &scope, project_id.clone()))?);
        }
        list
    };
    tauri::async_runtime::spawn_blocking(move || {
        let mut out = Vec::with_capacity(imported.len());
        for s in imported {
            let _ = sync::import_supporting_from_source(&app_dir, &s);
            out.push(attach_files(&app_dir, s));
        }
        out
    })
    .await
    .map_err(|e| AppError::Internal(e.to_string()))
}

#[tauri::command]
pub async fn skill_import_path(
    app: AppHandle,
    db: State<'_, Db>,
    path: String,
    scope: Option<String>,
    project_id: Option<String>,
) -> AppResult<Vec<Skill>> {
    let app_dir = app_data_dir(&app)?;
    let p = PathBuf::from(&path);
    let found = tauri::async_runtime::spawn_blocking(move || sync::discover_from_path(&p, "custom"))
        .await
        .map_err(|e| AppError::Internal(e.to_string()))??;
    if found.is_empty() {
        return Err(AppError::Invalid("no SKILL.md or markdown skill files found at that path".into()));
    }
    let scope = scope.unwrap_or_else(|| "global".into());
    let imported: Vec<Skill> = {
        let conn = db.0.lock().unwrap();
        let mut list = Vec::new();
        for item in found {
            list.push(service::upsert(&conn, sync::to_upsert(item, &scope, project_id.clone()))?);
        }
        list
    };
    tauri::async_runtime::spawn_blocking(move || {
        let mut out = Vec::with_capacity(imported.len());
        for s in imported {
            let _ = sync::import_supporting_from_source(&app_dir, &s);
            out.push(attach_files(&app_dir, s));
        }
        out
    })
    .await
    .map_err(|e| AppError::Internal(e.to_string()))
}

#[tauri::command]
pub async fn skill_sync_preview(
    app: AppHandle,
    db: State<'_, Db>,
    scope: String,
    project_id: Option<String>,
    targets: Vec<String>,
) -> AppResult<Vec<SkillSyncPreviewItem>> {
    let app_dir = app_data_dir(&app)?;
    let (skills, root) = {
        let conn = db.0.lock().unwrap();
        let skills = service::list(&conn, project_id.as_deref())?;
        let root = match project_id {
            Some(pid) => Some(PathBuf::from(project_service::get(&conn, &pid)?.root)),
            None => None,
        };
        (skills, root)
    };
    tauri::async_runtime::spawn_blocking(move || {
        sync::preview_sync_to_clis(&skills, &scope, root.as_deref(), &targets, Some(&app_dir))
    })
    .await
    .map_err(|e| AppError::Internal(e.to_string()))?
}

#[tauri::command]
pub async fn skill_sync_to_clis(
    app: AppHandle,
    db: State<'_, Db>,
    scope: String,
    project_id: Option<String>,
    targets: Vec<String>,
) -> AppResult<Vec<SkillSyncReportItem>> {
    let app_dir = app_data_dir(&app)?;
    let (skills, root) = {
        let conn = db.0.lock().unwrap();
        let skills = service::list(&conn, project_id.as_deref())?;
        let root = match project_id {
            Some(pid) => Some(PathBuf::from(project_service::get(&conn, &pid)?.root)),
            None => None,
        };
        (skills, root)
    };
    tauri::async_runtime::spawn_blocking(move || {
        sync::sync_to_clis(&skills, &scope, root.as_deref(), &targets, Some(&app_dir))
    })
    .await
    .map_err(|e| AppError::Internal(e.to_string()))?
}

/// Writes one skill out as a `SKILL.md` file or as a complete skill folder (with supporting files).
#[tauri::command]
pub async fn skill_export(
    app: AppHandle,
    db: State<'_, Db>,
    id: String,
    path: String,
    as_folder: Option<bool>,
) -> AppResult<String> {
    let app_dir = app_data_dir(&app)?;
    let skill = service::get(&db.0.lock().unwrap(), &id)?;
    let dest = PathBuf::from(path);
    let folder = as_folder.unwrap_or(false);
    let written = tauri::async_runtime::spawn_blocking(move || {
        sync::export_skill(Some(&app_dir), &skill, &dest, folder)
    })
    .await
    .map_err(|e| AppError::Internal(e.to_string()))??;
    Ok(written.to_string_lossy().to_string())
}

#[tauri::command]
pub async fn skill_file_read(
    app: AppHandle,
    db: State<'_, Db>,
    id: String,
    rel_path: String,
) -> AppResult<SkillFileContent> {
    let app_dir = app_data_dir(&app)?;
    let skill = service::get(&db.0.lock().unwrap(), &id)?;
    tauri::async_runtime::spawn_blocking(move || sync::read_skill_file(Some(&app_dir), &skill, &rel_path))
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
}

#[tauri::command]
pub async fn skill_file_write(
    app: AppHandle,
    db: State<'_, Db>,
    id: String,
    rel_path: String,
    content: String,
) -> AppResult<Skill> {
    let app_dir = app_data_dir(&app)?;
    let skill = service::get(&db.0.lock().unwrap(), &id)?;
    let files = tauri::async_runtime::spawn_blocking(move || {
        sync::write_skill_file(&app_dir, &skill, &rel_path, &content)
    })
    .await
    .map_err(|e| AppError::Internal(e.to_string()))??;
    let mut updated = service::touch(&db.0.lock().unwrap(), &id)?;
    updated.supporting_files = files;
    Ok(updated)
}

#[tauri::command]
pub async fn skill_file_delete(
    app: AppHandle,
    db: State<'_, Db>,
    id: String,
    rel_path: String,
) -> AppResult<Skill> {
    let app_dir = app_data_dir(&app)?;
    let skill = service::get(&db.0.lock().unwrap(), &id)?;
    let files = tauri::async_runtime::spawn_blocking(move || sync::delete_skill_file(&app_dir, &skill, &rel_path))
        .await
        .map_err(|e| AppError::Internal(e.to_string()))??;
    let mut updated = service::touch(&db.0.lock().unwrap(), &id)?;
    updated.supporting_files = files;
    Ok(updated)
}

#[tauri::command]
pub async fn skill_files_import(
    app: AppHandle,
    db: State<'_, Db>,
    id: String,
    paths: Vec<String>,
    target_dir: Option<String>,
) -> AppResult<Skill> {
    let app_dir = app_data_dir(&app)?;
    let skill = service::get(&db.0.lock().unwrap(), &id)?;
    let sources: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
    let files = tauri::async_runtime::spawn_blocking(move || {
        sync::import_files_into_skill(&app_dir, &skill, &sources, target_dir.as_deref())
    })
    .await
    .map_err(|e| AppError::Internal(e.to_string()))??;
    let mut updated = service::touch(&db.0.lock().unwrap(), &id)?;
    updated.supporting_files = files;
    Ok(updated)
}

/// Re-reads `SKILL.md` and mirrors all supporting files from `skill.source_path`.
#[tauri::command]
pub async fn skill_refresh_source(app: AppHandle, db: State<'_, Db>, id: String) -> AppResult<Skill> {
    let app_dir = app_data_dir(&app)?;
    let existing = service::get(&db.0.lock().unwrap(), &id)?;
    let src_str = existing.source_path.trim().to_string();
    if src_str.is_empty() {
        return Err(AppError::Invalid("this skill has no source path on disk".into()));
    }
    let src_path = PathBuf::from(&src_str);
    let source_cli = existing.source_cli.clone();
    let discovered = tauri::async_runtime::spawn_blocking(move || sync::discover_from_path(&src_path, &source_cli))
        .await
        .map_err(|e| AppError::Internal(e.to_string()))??;
    let first = discovered
        .into_iter()
        .next()
        .ok_or_else(|| AppError::Invalid("could not read SKILL.md from source path".into()))?;
    let updated = service::upsert(
        &db.0.lock().unwrap(),
        SkillUpsertInput {
            id: Some(existing.id.clone()),
            name: first.name,
            description: Some(first.description),
            instructions: Some(first.instructions),
            tags: Some(first.tags),
            category: Some(first.category),
            version: Some(first.version),
            scope: Some(existing.scope.clone()),
            project_id: existing.project_id.clone(),
            source_cli: Some(existing.source_cli.clone()),
            source_path: Some(existing.source_path.clone()),
            enabled: Some(existing.enabled),
            targets: Some(existing.targets.clone()),
        },
    )?;
    tauri::async_runtime::spawn_blocking(move || {
        sync::import_supporting_from_source(&app_dir, &updated)?;
        Ok(attach_files(&app_dir, updated))
    })
    .await
    .map_err(|e| AppError::Internal(e.to_string()))?
}

#[tauri::command]
pub async fn skill_open_folder(app: AppHandle, db: State<'_, Db>, id: String) -> AppResult<()> {
    let app_dir = app_data_dir(&app)?;
    let skill = service::get(&db.0.lock().unwrap(), &id)?;
    let dir = tauri::async_runtime::spawn_blocking(move || sync::openable_skill_dir(&app_dir, &skill))
        .await
        .map_err(|e| AppError::Internal(e.to_string()))??;
    app.opener()
        .open_path(dir.to_string_lossy().to_string(), None::<&str>)
        .map_err(|e| AppError::Internal(e.to_string()))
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
    app: AppHandle,
    db: State<'_, Db>,
    id: String,
    provider: String,
    project_id: Option<String>,
) -> AppResult<SkillPreview> {
    let app_dir = app_data_dir(&app)?;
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
    let files = tauri::async_runtime::spawn_blocking({
        let skill = skill.clone();
        move || sync::list_skill_files(Some(&app_dir), &skill)
    })
    .await
    .unwrap_or_default();
    let files_note = if files.is_empty() {
        String::new()
    } else {
        format!("\n\nBundled supporting files ({}):\n{}", files.len(), files.join("\n"))
    };
    if sync::is_native_skill(&provider, &skill.source_path, root.as_deref()) {
        return Ok(SkillPreview {
            delivery: "The agent loads this from its own skill folder; CiraCLI does not repeat it.",
            text: format!("{}{files_note}", sync::render_skill_markdown(&skill)),
        });
    }
    Ok(SkillPreview {
        delivery: "Listed in the prompt. The full text and folder files are sent when used or invoked with /name.",
        text: format!("{}{files_note}", sync::format_skills_prompt(std::slice::from_ref(&skill), None)),
    })
}
