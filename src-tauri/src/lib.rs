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
            commands::get_auth_token,
            commands::set_api_base_url,
            commands::save_auth_session,
            commands::clear_auth_session,
            commands::list_outbox_items,
            commands::list_pending_outbox_items,
            commands::enqueue_outbox_item,
            commands::get_workspace_snapshot,
            commands::list_appointments,
            commands::list_clients,
            commands::get_client_detail,
            commands::list_service_records,
            commands::list_payments,
            commands::create_client_local,
            commands::update_client_local,
            commands::create_appointment_local,
            commands::update_appointment_status_local,
            commands::create_service_record_local,
            commands::create_payment_local,
            commands::apply_bootstrap_payload,
            commands::apply_sync_results,
            commands::mark_outbox_items_failed,
            commands::retry_outbox_item,
            commands::retry_all_failed_outbox,
            commands::discard_conflict_item,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
