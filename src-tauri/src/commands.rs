use tauri::State;

use crate::db::models::{AppBootstrapState, AuthSessionInput, EnqueueOutboxInput, OutboxItem};
use crate::db::{queries, DbState};

fn lock_db<'a>(
    state: &'a State<'_, DbState>,
) -> Result<std::sync::MutexGuard<'a, rusqlite::Connection>, String> {
    state
        .0
        .lock()
        .map_err(|_| "Failed to acquire local database lock.".to_string())
}

#[tauri::command]
pub fn get_app_bootstrap_state(state: State<'_, DbState>) -> Result<AppBootstrapState, String> {
    let conn = lock_db(&state)?;
    queries::get_bootstrap_state(&conn)
}

#[tauri::command]
pub fn set_api_base_url(state: State<'_, DbState>, url: String) -> Result<String, String> {
    let conn = lock_db(&state)?;
    queries::set_api_base_url(&conn, &url)
}

#[tauri::command]
pub fn save_auth_session(
    state: State<'_, DbState>,
    input: AuthSessionInput,
) -> Result<AppBootstrapState, String> {
    let mut conn = lock_db(&state)?;
    queries::save_auth_session(&mut conn, input)
}

#[tauri::command]
pub fn clear_auth_session(state: State<'_, DbState>) -> Result<AppBootstrapState, String> {
    let mut conn = lock_db(&state)?;
    queries::clear_auth_session(&mut conn)
}

#[tauri::command]
pub fn list_outbox_items(
    state: State<'_, DbState>,
    status_filter: Option<String>,
) -> Result<Vec<OutboxItem>, String> {
    let conn = lock_db(&state)?;
    queries::list_outbox_items(&conn, status_filter.as_deref())
}

#[tauri::command]
pub fn enqueue_outbox_item(
    state: State<'_, DbState>,
    input: EnqueueOutboxInput,
) -> Result<OutboxItem, String> {
    let mut conn = lock_db(&state)?;
    queries::enqueue_outbox_item(&mut conn, input)
}
