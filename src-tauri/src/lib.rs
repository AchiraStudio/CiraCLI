mod app;
mod database;
mod projects;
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
            app.manage(database::Db::open(&dir.join("ciracli.db"))?);
            app.manage(terminal::manager::Terminals::default());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            projects::commands::project_list,
            projects::commands::project_register,
            projects::commands::project_open,
            projects::commands::project_update,
            projects::commands::project_remove,
            projects::commands::project_list_dir,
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
