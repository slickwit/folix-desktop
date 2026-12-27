mod commands;
mod db;
mod receipt;

use std::sync::Mutex;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_thermal_printer::init())
        .setup(|app| {
            #[cfg(desktop)]
            {
                app.handle()
                    .plugin(tauri_plugin_updater::Builder::new().build())?;
            }
            let app_data_dir = app
                .path()
                .app_data_dir()
                .map_err(|err| format!("Failed to resolve app data directory: {err}"))?;
            let (conn, db_path) = db::init_db(&app_data_dir)?;
            app.manage(db::DbState {
                conn: Mutex::new(Some(conn)),
                db_path,
            });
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
            commands::get_device_settings,
            commands::save_device_settings,
            commands::export_local_backup,
            commands::restore_local_backup,
            commands::get_support_diagnostics,
            commands::get_daily_closeout_summary,
            commands::get_workspace_snapshot,
            commands::list_appointments,
            commands::list_clients,
            commands::get_client_detail,
            commands::list_service_records,
            commands::list_payments,
            commands::list_products,
            commands::get_inventory_summary,
            commands::get_product_detail,
            commands::list_counter_sales,
            commands::get_client_unpaid_service_records,
            commands::create_client_local,
            commands::update_client_local,
            commands::create_appointment_local,
            commands::update_appointment_status_local,
            commands::create_service_record_local,
            commands::create_payment_local,
            commands::record_local_inventory_movement,
            commands::create_local_counter_sale,
            commands::void_local_counter_sale,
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
