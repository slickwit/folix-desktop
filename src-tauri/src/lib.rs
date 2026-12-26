mod commands;
mod db;

use std::sync::Mutex;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let app_data_dir = app
                .path()
                .app_data_dir()
                .map_err(|err| format!("Failed to resolve app data directory: {err}"))?;
            let conn = db::init_db(&app_data_dir)?;
            app.manage(db::DbState(Mutex::new(conn)));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_app_bootstrap_state,
            commands::set_api_base_url,
            commands::save_auth_session,
            commands::clear_auth_session,
            commands::list_outbox_items,
            commands::enqueue_outbox_item,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
