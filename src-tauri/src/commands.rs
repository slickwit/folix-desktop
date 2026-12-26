use tauri::State;

use crate::db::models::{
    AppBootstrapState, AppointmentFilterInput, AppointmentRecord, AuthSessionInput,
    BootstrapPayload, ClientDetail, ClientRecord, CreateAppointmentInput, CreateClientInput,
    CreatePaymentInput, CreateServiceRecordInput, EnqueueOutboxInput, OutboxItem, PaymentRow,
    ServiceRecordRow, SupportDiagnostics, SyncOperationResult, UpdateAppointmentStatusInput,
    UpdateClientInput, WorkspaceSnapshot,
};
use crate::db::{mutations, queries, reconcile, DbState};

fn lock_db<'a>(
    state: &'a State<'_, DbState>,
) -> Result<std::sync::MutexGuard<'a, rusqlite::Connection>, String> {
    state
        .conn
        .lock()
        .map_err(|_| "Failed to acquire local database lock.".to_string())
}

#[tauri::command]
pub fn get_app_bootstrap_state(state: State<'_, DbState>) -> Result<AppBootstrapState, String> {
    let conn = lock_db(&state)?;
    queries::get_bootstrap_state(&conn)
}

#[tauri::command]
pub fn get_auth_token(state: State<'_, DbState>) -> Result<Option<String>, String> {
    let conn = lock_db(&state)?;
    queries::get_auth_token(&conn)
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
pub fn list_pending_outbox_items(state: State<'_, DbState>) -> Result<Vec<OutboxItem>, String> {
    let conn = lock_db(&state)?;
    queries::list_pending_outbox_chronological(&conn)
}

#[tauri::command]
pub fn enqueue_outbox_item(
    state: State<'_, DbState>,
    input: EnqueueOutboxInput,
) -> Result<OutboxItem, String> {
    let mut conn = lock_db(&state)?;
    queries::enqueue_outbox_item(&mut conn, input)
}

// ---------------------------------------------------------------------------
// Local Device Settings, Backup & Support Diagnostics
// ---------------------------------------------------------------------------

#[tauri::command]
pub fn get_device_settings(state: State<'_, DbState>) -> Result<Option<String>, String> {
    let conn = lock_db(&state)?;
    queries::get_device_settings(&conn)
}

#[tauri::command]
pub fn save_device_settings(
    state: State<'_, DbState>,
    settings_json: String,
) -> Result<(), String> {
    let conn = lock_db(&state)?;
    queries::save_device_settings(&conn, &settings_json)
}

#[tauri::command]
pub fn export_local_backup(state: State<'_, DbState>, dest_path: String) -> Result<String, String> {
    let conn = lock_db(&state)?;
    queries::export_local_backup(&conn, &state.db_path, &dest_path)
}

#[tauri::command]
pub fn get_support_diagnostics(state: State<'_, DbState>) -> Result<SupportDiagnostics, String> {
    let conn = lock_db(&state)?;
    queries::get_support_diagnostics(&conn, &state.db_path)
}

// ---------------------------------------------------------------------------
// Local Front-Desk Reads
// ---------------------------------------------------------------------------

#[tauri::command]
pub fn get_workspace_snapshot(state: State<'_, DbState>) -> Result<WorkspaceSnapshot, String> {
    let conn = lock_db(&state)?;
    queries::get_workspace_snapshot(&conn)
}

#[tauri::command]
pub fn list_appointments(
    state: State<'_, DbState>,
    filter: Option<AppointmentFilterInput>,
) -> Result<Vec<AppointmentRecord>, String> {
    let conn = lock_db(&state)?;
    queries::list_appointments(&conn, filter)
}

#[tauri::command]
pub fn list_clients(
    state: State<'_, DbState>,
    search: Option<String>,
) -> Result<Vec<ClientRecord>, String> {
    let conn = lock_db(&state)?;
    queries::list_clients(&conn, search.as_deref())
}

#[tauri::command]
pub fn get_client_detail(
    state: State<'_, DbState>,
    client_id: String,
) -> Result<ClientDetail, String> {
    let conn = lock_db(&state)?;
    queries::get_client_detail(&conn, &client_id)
}

#[tauri::command]
pub fn list_service_records(
    state: State<'_, DbState>,
    search: Option<String>,
    client_id: Option<String>,
) -> Result<Vec<ServiceRecordRow>, String> {
    let conn = lock_db(&state)?;
    queries::list_service_records(&conn, search.as_deref(), client_id.as_deref())
}

#[tauri::command]
pub fn list_payments(
    state: State<'_, DbState>,
    search: Option<String>,
    client_id: Option<String>,
) -> Result<Vec<PaymentRow>, String> {
    let conn = lock_db(&state)?;
    queries::list_payments(&conn, search.as_deref(), client_id.as_deref())
}

// ---------------------------------------------------------------------------
// Atomic Local-First Mutations
// ---------------------------------------------------------------------------

#[tauri::command]
pub fn create_client_local(
    state: State<'_, DbState>,
    input: CreateClientInput,
) -> Result<ClientRecord, String> {
    let mut conn = lock_db(&state)?;
    mutations::create_client_local(&mut conn, input)
}

#[tauri::command]
pub fn update_client_local(
    state: State<'_, DbState>,
    input: UpdateClientInput,
) -> Result<ClientRecord, String> {
    let mut conn = lock_db(&state)?;
    mutations::update_client_local(&mut conn, input)
}

#[tauri::command]
pub fn create_appointment_local(
    state: State<'_, DbState>,
    input: CreateAppointmentInput,
) -> Result<AppointmentRecord, String> {
    let mut conn = lock_db(&state)?;
    mutations::create_appointment_local(&mut conn, input)
}

#[tauri::command]
pub fn update_appointment_status_local(
    state: State<'_, DbState>,
    input: UpdateAppointmentStatusInput,
) -> Result<AppointmentRecord, String> {
    let mut conn = lock_db(&state)?;
    mutations::update_appointment_status_local(&mut conn, input)
}

#[tauri::command]
pub fn create_service_record_local(
    state: State<'_, DbState>,
    input: CreateServiceRecordInput,
) -> Result<ServiceRecordRow, String> {
    let mut conn = lock_db(&state)?;
    mutations::create_service_record_local(&mut conn, input)
}

#[tauri::command]
pub fn create_payment_local(
    state: State<'_, DbState>,
    input: CreatePaymentInput,
) -> Result<PaymentRow, String> {
    let mut conn = lock_db(&state)?;
    mutations::create_payment_local(&mut conn, input)
}

// ---------------------------------------------------------------------------
// Sync Reconciliation & Outbox Maintenance
// ---------------------------------------------------------------------------

#[tauri::command]
pub fn apply_bootstrap_payload(
    state: State<'_, DbState>,
    payload: BootstrapPayload,
) -> Result<(), String> {
    let mut conn = lock_db(&state)?;
    reconcile::apply_bootstrap_payload(&mut conn, payload)
}

#[tauri::command]
pub fn apply_sync_results(
    state: State<'_, DbState>,
    results: Vec<SyncOperationResult>,
    server_time: Option<String>,
) -> Result<(), String> {
    let mut conn = lock_db(&state)?;
    reconcile::apply_sync_results(&mut conn, results, server_time)
}

#[tauri::command]
pub fn mark_outbox_items_failed(
    state: State<'_, DbState>,
    idempotency_keys: Vec<String>,
    error_message: String,
) -> Result<(), String> {
    let mut conn = lock_db(&state)?;
    reconcile::mark_outbox_items_failed(&mut conn, idempotency_keys, error_message)
}

#[tauri::command]
pub fn retry_outbox_item(state: State<'_, DbState>, outbox_id: String) -> Result<(), String> {
    let conn = lock_db(&state)?;
    reconcile::retry_outbox_item(&conn, &outbox_id)
}

#[tauri::command]
pub fn retry_all_failed_outbox(state: State<'_, DbState>) -> Result<usize, String> {
    let conn = lock_db(&state)?;
    reconcile::retry_all_failed_outbox(&conn)
}

#[tauri::command]
pub fn discard_conflict_item(state: State<'_, DbState>, outbox_id: String) -> Result<(), String> {
    let mut conn = lock_db(&state)?;
    reconcile::discard_conflict_item(&mut conn, &outbox_id)
}
