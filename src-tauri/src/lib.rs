mod app;
mod attachments;
mod ciracode;
mod conversations;
mod database;
mod graph;
mod mcp;
mod projects;
mod providers;
mod remote;
mod settings;
mod skills;
mod terminal;

use tauri::{Emitter, Manager};

/// Where the database and the log are kept.
#[tauri::command]
fn open_data_folder(app: tauri::AppHandle) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    app.opener().reveal_item_in_dir(dir.join(settings::DB_FILE)).map_err(|e| e.to_string())
}

/// Logs go to a file beside the database: a released app has no console.
fn start_logging(dir: &std::path::Path) {
    let path = dir.join("ciracli.log");
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > 2_000_000) {
        let _ = std::fs::rename(&path, dir.join("ciracli.log.old"));
    }
    let builder = tracing_subscriber::fmt().with_max_level(tracing::Level::INFO).with_ansi(false);
    let _ = match std::fs::OpenOptions::new().create(true).append(true).open(path) {
        Ok(file) => builder.with_writer(std::sync::Mutex::new(file)).try_init(),
        Err(_) => builder.try_init(),
    };
}

/// The windowing library (tao 0.38) marks a window as being dragged until
/// Windows reports the move finished, which a plain click on the title bar
/// never does, and then ignores every later drag. This clears the mark.
#[tauri::command]
fn window_drag_reset(window: tauri::Window) {
    #[cfg(windows)]
    if let Ok(hwnd) = window.hwnd() {
        #[link(name = "user32")]
        unsafe extern "system" {
            fn SendMessageW(window: *mut std::ffi::c_void, message: u32, w: usize, l: isize) -> isize;
        }
        const WM_EXITSIZEMOVE: u32 = 0x0232;
        // SAFETY: a plain message with no pointers, to our own live window.
        unsafe { SendMessageW(hwnd.0.cast(), WM_EXITSIZEMOVE, 0, 0) };
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            start_logging(&dir);
            settings::apply_pending_import(&dir);
            let db = database::Db::open(&dir.join(settings::DB_FILE))?;
            {
                let conn = db.0.lock().unwrap();
                let _ = providers::runs_repo::mark_interrupted_on_boot(&conn);
                let _ = conversations::board::mark_stopped_on_boot(&conn);
                if let Ok(servers) = mcp::service::list(&conn) {
                    let _ = mcp::sync::write_launch_configs(&dir, &servers, None);
                }
            }
            app.manage(db);
            app.manage(projects::tools::Checks::default());
            let handle = app.handle().clone();
            providers::discovery::warm(dir.join("providers.json"), move |list| {
                let _ = handle.emit("providers:updated", list);
            });
            app.manage(terminal::manager::Terminals::default());
            app.manage(providers::commands::ActiveRuns::default());
            app.manage(graph::commands::Graphs::default());
            let rc_state = remote::RemoteControlState::default();
            remote::attach_event_bridge(app.handle(), &rc_state);
            app.manage(rc_state);
            app.manage(ciracode::CiraCode::default());
            ciracode::start(app.handle().clone());
            let updates_app = app.handle().clone();
            tauri::async_runtime::spawn(providers::updates::run_schedule(updates_app));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            window_drag_reset,
            projects::commands::project_list,
            projects::commands::project_register,
            projects::commands::project_open,
            projects::commands::project_update,
            projects::commands::project_remove,
            projects::commands::project_list_dir,
            projects::commands::project_read_file,
            projects::commands::project_stats,
            projects::commands::project_git_status,
            projects::commands::project_git_diff,
            projects::commands::project_git_commit,
            projects::commands::project_git_checkpoint_list,
            projects::commands::project_git_checkpoint_create,
            projects::commands::project_git_checkpoint_restore,
            projects::commands::project_git_discard_file,
            projects::commands::project_knowledge_list,
            projects::commands::project_knowledge_upsert,
            projects::commands::project_knowledge_remove,
            conversations::commands::conversation_list,
            conversations::commands::conversation_create,
            conversations::commands::conversation_get,
            conversations::commands::conversation_update,
            conversations::commands::conversation_delete,
            conversations::commands::conversation_fork,
            conversations::commands::conversation_set_summary,
            conversations::commands::conversation_delete_message,
            conversations::commands::conversation_truncate_from,
            conversations::commands::conversation_add_message,
            conversations::commands::conversation_track_file,
            conversations::commands::conversation_list_files,
            conversations::commands::workspace_stats,
            attachments::commands::attachment_add_path,
            attachments::commands::attachment_add_data,
            attachments::commands::attachment_add_url,
            attachments::commands::attachment_capture,
            attachments::commands::attachment_preview,
            attachments::commands::attachment_open,
            attachments::commands::attachment_copy,
            mcp::commands::mcp_list,
            mcp::commands::mcp_upsert,
            mcp::commands::mcp_set_enabled,
            mcp::commands::mcp_set_targets,
            mcp::commands::mcp_remove,
            mcp::commands::mcp_discover,
            providers::commands::conversation_compact,
            conversations::tasks::task_create,
            conversations::tasks::task_review,
            conversations::board::task_list,
            conversations::board::task_save,
            conversations::board::task_set_state,
            conversations::board::task_remove,
            conversations::tasks::task_diff,
            conversations::tasks::task_apply,
            conversations::tasks::task_discard,
            providers::api::api_endpoint_list,
            providers::api::api_endpoint_save,
            providers::api::api_endpoint_remove,
            providers::api::api_endpoint_models,
            providers::info::provider_info,
            providers::custom::custom_cli_list,
            providers::custom::custom_cli_save,
            providers::custom::custom_cli_remove,
            graph::commands::graph_watch,
            graph::commands::graph_get,
            graph::commands::graph_rebuild,
            graph::commands::graph_report,
            mcp::commands::mcp_check,
            mcp::commands::mcp_set_blocked_tools,
            mcp::commands::mcp_import,
            mcp::commands::mcp_sync_preview,
            mcp::commands::mcp_sync_to_clis,
            mcp::commands::mcp_launch_configs,
            skills::commands::skill_list,
            skills::commands::skill_upsert,
            skills::commands::skill_set_enabled,
            skills::commands::skill_set_targets,
            skills::commands::skill_remove,
            skills::commands::skill_dir_list,
            skills::commands::skill_dir_add,
            skills::commands::skill_dir_remove,
            skills::commands::skill_discover,
            skills::commands::skill_import,
            skills::commands::skill_import_path,
            skills::commands::skill_sync_preview,
            skills::commands::skill_sync_to_clis,
            skills::commands::skill_export,
            skills::commands::skill_preview,
            skills::commands::skill_file_read,
            skills::commands::skill_file_write,
            skills::commands::skill_file_delete,
            skills::commands::skill_files_import,
            skills::commands::skill_refresh_source,
            skills::commands::skill_open_folder,
            providers::updates::cli_updates_get,
            providers::updates::cli_updates_check,
            providers::updates::cli_update_now,
            providers::commands::provider_detect,
            providers::commands::provider_usage,
            providers::commands::agent_send_prompt,
            providers::commands::agent_run_list,
            providers::commands::agent_run_cancel,
            providers::commands::agent_run_live,
            providers::commands::agent_run_cancel_all,
            providers::commands::context_preview,
            projects::tools::project_git_stage,
            projects::tools::project_git_branches,
            projects::tools::project_git_switch,
            projects::tools::project_git_sync,
            projects::tools::project_search,
            projects::tools::conversation_search,
            projects::tools::project_checks,
            projects::tools::project_check_run,
            projects::tools::project_check_stop,
            projects::tools::project_reveal,
            projects::tools::project_full_path,
            projects::tools::project_image,
            projects::tools::project_copy_file,
            projects::tools::project_write_file,
            open_data_folder,
            settings::settings_get,
            settings::settings_set,
            settings::project_context_get,
            settings::project_context_set,
            settings::activity_list,
            settings::activity_clear,
            settings::backup_export,
            settings::backup_import,
            terminal::commands::terminal_open,
            terminal::commands::terminal_write,
            terminal::commands::terminal_resize,
            terminal::commands::terminal_attach,
            terminal::commands::terminal_list,
            terminal::commands::terminal_close,
            remote::remote_status,
            remote::remote_start,
            remote::remote_stop,
            remote::remote_regenerate_token,
            remote::remote_install_cloudflared,
            ciracode::ciracode_status,
            ciracode::ciracode_check,
            ciracode::ciracode_install,
            ciracode::ciracode_open,
            ciracode::ciracode_close,
            ciracode::ciracode_rollback,
            ciracode::ciracode_tell,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application");

    app.run(|handle, event| {
        if let tauri::RunEvent::Exit = event {
            handle.state::<terminal::manager::Terminals>().close_all();
            handle.state::<providers::commands::ActiveRuns>().stop_all();
            handle.state::<remote::RemoteControlState>().stop_all();
            remote::stop_assistant_bridge(handle);
            ciracode::stop(handle);
        }
    });
}
