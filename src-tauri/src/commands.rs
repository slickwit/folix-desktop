use tauri::State;

use crate::db::models::{
    AppBootstrapState, AppointmentFilterInput, AppointmentRecord, AuthSessionInput,
    BootstrapPayload, ClientDetail, ClientRecord, CounterSaleRecord, CreateAppointmentInput,
    CreateClientInput, CreateCounterSaleInput, CreatePaymentInput, CreateServiceRecordInput,
    DailyCloseoutSummary, EnqueueOutboxInput, InventoryMovementRecord, InventorySummary,
    OutboxItem, PaymentRow, ProductDetail, ProductFilterInput, ProductRecord,
    RecordInventoryMovementInput, RestoreBackupResult, ServiceRecordRow, SupportDiagnostics,
    SyncOperationResult, UpdateAppointmentStatusInput, UpdateClientInput, VoidCounterSaleInput,
    WorkspaceSnapshot,
};
use crate::db::{mutations, queries, reconcile, DbState};

fn with_db<T>(
    state: &State<'_, DbState>,
    op: impl FnOnce(&rusqlite::Connection) -> Result<T, String>,
) -> Result<T, String> {
    let guard = state
        .conn
        .lock()
        .map_err(|_| "Failed to acquire local database lock.".to_string())?;
    let conn = guard
        .as_ref()
        .ok_or_else(|| "Local database connection is not available.".to_string())?;
    op(conn)
}

fn with_db_mut<T>(
    state: &State<'_, DbState>,
    op: impl FnOnce(&mut rusqlite::Connection) -> Result<T, String>,
) -> Result<T, String> {
    let mut guard = state
        .conn
        .lock()
        .map_err(|_| "Failed to acquire local database lock.".to_string())?;
    let conn = guard
        .as_mut()
        .ok_or_else(|| "Local database connection is not available.".to_string())?;
    op(conn)
}

#[tauri::command]
pub fn get_app_bootstrap_state(state: State<'_, DbState>) -> Result<AppBootstrapState, String> {
    with_db(&state, queries::get_bootstrap_state)
}

#[tauri::command]
pub fn get_auth_token(state: State<'_, DbState>) -> Result<Option<String>, String> {
    with_db(&state, queries::get_auth_token)
}

#[tauri::command]
pub fn set_api_base_url(state: State<'_, DbState>, url: String) -> Result<String, String> {
    with_db(&state, |conn| queries::set_api_base_url(conn, &url))
}

#[tauri::command]
pub fn save_auth_session(
    state: State<'_, DbState>,
    input: AuthSessionInput,
) -> Result<AppBootstrapState, String> {
    with_db_mut(&state, |conn| queries::save_auth_session(conn, input))
}

#[tauri::command]
pub fn clear_auth_session(state: State<'_, DbState>) -> Result<AppBootstrapState, String> {
    with_db_mut(&state, queries::clear_auth_session)
}

#[tauri::command]
pub fn list_outbox_items(
    state: State<'_, DbState>,
    status_filter: Option<String>,
) -> Result<Vec<OutboxItem>, String> {
    with_db(&state, |conn| {
        queries::list_outbox_items(conn, status_filter.as_deref())
    })
}

#[tauri::command]
pub fn list_pending_outbox_items(state: State<'_, DbState>) -> Result<Vec<OutboxItem>, String> {
    with_db(&state, queries::list_pending_outbox_chronological)
}

#[tauri::command]
pub fn enqueue_outbox_item(
    state: State<'_, DbState>,
    input: EnqueueOutboxInput,
) -> Result<OutboxItem, String> {
    with_db_mut(&state, |conn| queries::enqueue_outbox_item(conn, input))
}

// ---------------------------------------------------------------------------
// Local Device Settings, Backup, Restore & Support Diagnostics
// ---------------------------------------------------------------------------

#[tauri::command]
pub fn get_device_settings(state: State<'_, DbState>) -> Result<Option<String>, String> {
    with_db(&state, queries::get_device_settings)
}

#[tauri::command]
pub fn save_device_settings(
    state: State<'_, DbState>,
    settings_json: String,
) -> Result<(), String> {
    with_db(&state, |conn| {
        queries::save_device_settings(conn, &settings_json)
    })
}

#[tauri::command]
pub fn export_local_backup(state: State<'_, DbState>, dest_path: String) -> Result<String, String> {
    with_db(&state, |conn| {
        queries::export_local_backup(conn, &state.db_path, &dest_path)
    })
}

#[tauri::command]
pub fn restore_local_backup(
    state: State<'_, DbState>,
    source_path: String,
) -> Result<RestoreBackupResult, String> {
    let mut guard = state
        .conn
        .lock()
        .map_err(|_| "Failed to acquire local database lock.".to_string())?;
    queries::restore_local_backup(&mut guard, &state.db_path, &source_path)
}

#[tauri::command]
pub fn get_support_diagnostics(state: State<'_, DbState>) -> Result<SupportDiagnostics, String> {
    with_db(&state, |conn| {
        queries::get_support_diagnostics(conn, &state.db_path)
    })
}

#[tauri::command]
pub fn get_daily_closeout_summary(
    state: State<'_, DbState>,
    date_iso: String,
) -> Result<DailyCloseoutSummary, String> {
    with_db(&state, |conn| {
        queries::get_daily_closeout_summary(conn, &date_iso)
    })
}

// ---------------------------------------------------------------------------
// Local Front-Desk Reads
// ---------------------------------------------------------------------------

#[tauri::command]
pub fn get_workspace_snapshot(state: State<'_, DbState>) -> Result<WorkspaceSnapshot, String> {
    with_db(&state, queries::get_workspace_snapshot)
}

#[tauri::command]
pub fn list_appointments(
    state: State<'_, DbState>,
    filter: Option<AppointmentFilterInput>,
) -> Result<Vec<AppointmentRecord>, String> {
    with_db(&state, |conn| queries::list_appointments(conn, filter))
}

#[tauri::command]
pub fn list_clients(
    state: State<'_, DbState>,
    search: Option<String>,
) -> Result<Vec<ClientRecord>, String> {
    with_db(&state, |conn| queries::list_clients(conn, search.as_deref()))
}

#[tauri::command]
pub fn get_client_detail(
    state: State<'_, DbState>,
    client_id: String,
) -> Result<ClientDetail, String> {
    with_db(&state, |conn| queries::get_client_detail(conn, &client_id))
}

#[tauri::command]
pub fn list_service_records(
    state: State<'_, DbState>,
    search: Option<String>,
    client_id: Option<String>,
) -> Result<Vec<ServiceRecordRow>, String> {
    with_db(&state, |conn| {
        queries::list_service_records(conn, search.as_deref(), client_id.as_deref())
    })
}

#[tauri::command]
pub fn list_payments(
    state: State<'_, DbState>,
    search: Option<String>,
    client_id: Option<String>,
) -> Result<Vec<PaymentRow>, String> {
    with_db(&state, |conn| {
        queries::list_payments(conn, search.as_deref(), client_id.as_deref())
    })
}

#[tauri::command]
pub fn list_products(
    state: State<'_, DbState>,
    filter: Option<ProductFilterInput>,
) -> Result<Vec<ProductRecord>, String> {
    with_db(&state, |conn| queries::list_products(conn, filter))
}

#[tauri::command]
pub fn get_inventory_summary(state: State<'_, DbState>) -> Result<InventorySummary, String> {
    with_db(&state, queries::get_inventory_summary)
}

#[tauri::command]
pub fn get_product_detail(
    state: State<'_, DbState>,
    product_id: String,
) -> Result<ProductDetail, String> {
    with_db(&state, |conn| queries::get_product_detail(conn, &product_id))
}

#[tauri::command]
pub fn list_counter_sales(
    state: State<'_, DbState>,
    search: Option<String>,
    status_filter: Option<String>,
) -> Result<Vec<CounterSaleRecord>, String> {
    with_db(&state, |conn| {
        queries::list_counter_sales(conn, search.as_deref(), status_filter.as_deref())
    })
}

#[tauri::command]
pub fn get_client_unpaid_service_records(
    state: State<'_, DbState>,
    client_id: String,
) -> Result<Vec<ServiceRecordRow>, String> {
    with_db(&state, |conn| {
        queries::get_client_unpaid_service_records(conn, &client_id)
    })
}

// ---------------------------------------------------------------------------
// Atomic Local-First Mutations
// ---------------------------------------------------------------------------

#[tauri::command]
pub fn create_client_local(
    state: State<'_, DbState>,
    input: CreateClientInput,
) -> Result<ClientRecord, String> {
    with_db_mut(&state, |conn| mutations::create_client_local(conn, input))
}

#[tauri::command]
pub fn update_client_local(
    state: State<'_, DbState>,
    input: UpdateClientInput,
) -> Result<ClientRecord, String> {
    with_db_mut(&state, |conn| mutations::update_client_local(conn, input))
}

#[tauri::command]
pub fn create_appointment_local(
    state: State<'_, DbState>,
    input: CreateAppointmentInput,
) -> Result<AppointmentRecord, String> {
    with_db_mut(&state, |conn| {
        mutations::create_appointment_local(conn, input)
    })
}

#[tauri::command]
pub fn update_appointment_status_local(
    state: State<'_, DbState>,
    input: UpdateAppointmentStatusInput,
) -> Result<AppointmentRecord, String> {
    with_db_mut(&state, |conn| {
        mutations::update_appointment_status_local(conn, input)
    })
}

#[tauri::command]
pub fn create_service_record_local(
    state: State<'_, DbState>,
    input: CreateServiceRecordInput,
) -> Result<ServiceRecordRow, String> {
    with_db_mut(&state, |conn| {
        mutations::create_service_record_local(conn, input)
    })
}

#[tauri::command]
pub fn create_payment_local(
    state: State<'_, DbState>,
    input: CreatePaymentInput,
) -> Result<PaymentRow, String> {
    with_db_mut(&state, |conn| mutations::create_payment_local(conn, input))
}

#[tauri::command]
pub fn record_local_inventory_movement(
    state: State<'_, DbState>,
    input: RecordInventoryMovementInput,
) -> Result<InventoryMovementRecord, String> {
    with_db_mut(&state, |conn| {
        mutations::record_local_inventory_movement(conn, input)
    })
}

#[tauri::command]
pub fn create_local_counter_sale(
    state: State<'_, DbState>,
    input: CreateCounterSaleInput,
) -> Result<CounterSaleRecord, String> {
    with_db_mut(&state, |conn| {
        mutations::create_local_counter_sale(conn, input)
    })
}

#[tauri::command]
pub fn void_local_counter_sale(
    state: State<'_, DbState>,
    input: VoidCounterSaleInput,
) -> Result<CounterSaleRecord, String> {
    with_db_mut(&state, |conn| {
        mutations::void_local_counter_sale(conn, input)
    })
}

// ---------------------------------------------------------------------------
// Sync Reconciliation & Outbox Maintenance
// ---------------------------------------------------------------------------

#[tauri::command]
pub fn apply_bootstrap_payload(
    state: State<'_, DbState>,
    payload: BootstrapPayload,
) -> Result<(), String> {
    with_db_mut(&state, |conn| {
        reconcile::apply_bootstrap_payload(conn, payload)
    })
}

#[tauri::command]
pub fn apply_sync_results(
    state: State<'_, DbState>,
    results: Vec<SyncOperationResult>,
    server_time: Option<String>,
) -> Result<(), String> {
    with_db_mut(&state, |conn| {
        reconcile::apply_sync_results(conn, results, server_time)
    })
}

#[tauri::command]
pub fn mark_outbox_items_failed(
    state: State<'_, DbState>,
    idempotency_keys: Vec<String>,
    error_message: String,
) -> Result<(), String> {
    with_db_mut(&state, |conn| {
        reconcile::mark_outbox_items_failed(conn, idempotency_keys, error_message)
    })
}

#[tauri::command]
pub fn retry_outbox_item(state: State<'_, DbState>, outbox_id: String) -> Result<(), String> {
    with_db(&state, |conn| {
        reconcile::retry_outbox_item(conn, &outbox_id)
    })
}

#[tauri::command]
pub fn retry_all_failed_outbox(state: State<'_, DbState>) -> Result<usize, String> {
    with_db(&state, reconcile::retry_all_failed_outbox)
}

#[tauri::command]
pub fn discard_conflict_item(state: State<'_, DbState>, outbox_id: String) -> Result<(), String> {
    with_db_mut(&state, |conn| {
        reconcile::discard_conflict_item(conn, &outbox_id)
    })
}
