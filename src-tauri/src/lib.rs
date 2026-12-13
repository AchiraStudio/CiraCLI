mod app;
mod conversations;
mod database;
mod mcp;
mod projects;
mod providers;
mod terminal;

use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tracing_subscriber::fmt().with_max_level(tracing::Level::INFO).init();

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            let db = database::Db::open(&dir.join("ciracli.db"))?;
            if let Ok(servers) = mcp::service::list(&db.0.lock().unwrap()) {
                let _ = mcp::sync::write_launch_configs(&dir, &servers);
            }
            app.manage(db);
            app.manage(terminal::manager::Terminals::default());
            app.manage(providers::commands::ActiveRuns::default());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            projects::commands::project_list,
            projects::commands::project_register,
            projects::commands::project_open,
            projects::commands::project_update,
            projects::commands::project_remove,
            projects::commands::project_list_dir,
            projects::commands::project_read_file,
            projects::commands::project_stats,
            projects::commands::project_git_status,
            conversations::commands::conversation_list,
            conversations::commands::conversation_create,
            conversations::commands::conversation_get,
            conversations::commands::conversation_update,
            conversations::commands::conversation_delete,
            conversations::commands::conversation_add_message,
            conversations::commands::conversation_track_file,
            conversations::commands::conversation_list_files,
            conversations::commands::workspace_stats,
            mcp::commands::mcp_list,
            mcp::commands::mcp_upsert,
            mcp::commands::mcp_set_enabled,
            mcp::commands::mcp_set_targets,
            mcp::commands::mcp_remove,
            mcp::commands::mcp_discover,
            mcp::commands::mcp_import,
            mcp::commands::mcp_sync_to_clis,
            mcp::commands::mcp_launch_configs,
            providers::commands::provider_detect,
            providers::commands::provider_usage,
            providers::commands::agent_send_prompt,
            providers::commands::agent_run_cancel,
            terminal::commands::terminal_open,
            terminal::commands::terminal_write,
            terminal::commands::terminal_resize,
            terminal::commands::terminal_attach,
            terminal::commands::terminal_list,
            terminal::commands::terminal_close,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application");

    app.run(|handle, event| {
        if let tauri::RunEvent::Exit = event {
            handle.state::<terminal::manager::Terminals>().close_all();
        }
    });
}
