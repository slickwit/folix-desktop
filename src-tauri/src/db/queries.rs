use chrono::{DateTime, Local, NaiveDate, Utc};
use rusqlite::{params, Connection, OpenFlags, OptionalExtension, Transaction};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use uuid::Uuid;

use super::migrations;
use super::models::{
    AppBootstrapState, AppointmentFilterInput, AppointmentRecord, AuthSessionInput, ClientDetail,
    ClientRecord, CounterSaleItemRecord, CounterSalePaymentRecord, CounterSaleRecord,
    DailyCloseoutSummary, DiscountBreakdown, EnqueueOutboxInput, InventoryMovementRecord,
    InventorySummary, OrganizationRecord, OutboxItem, PaymentMethodBreakdown, PaymentRow,
    ProductDetail, ProductFilterInput, ProductRecord, ProviderRecord, RestoreBackupResult,
    ServiceCatalogRecord, ServiceRecordRow, SupportDiagnostics, WorkspaceSnapshot,
};
use super::open_and_initialize_db;
use super::token_store;

pub const META_DEVICE_ID: &str = "device_id";
pub const META_API_BASE_URL: &str = "api_base_url";
pub const META_LAST_SYNCED_AT: &str = "last_synced_at";
pub const META_ACTIVE_ORG_ID: &str = "active_org_id";
pub const META_CACHED_ORG_ID: &str = "cached_org_id";
pub const META_USER_PROFILE_JSON: &str = "user_profile_json";
pub const META_DEVICE_SETTINGS_JSON: &str = "device_settings_json";

fn default_api_base_url() -> &'static str {
    if cfg!(debug_assertions) {
        "http://localhost:8000"
    } else {
        "https://app.folix.ph"
    }
}

fn get_meta(conn: &Connection, key: &str) -> Result<Option<String>, String> {
    conn.query_row(
        "SELECT value FROM app_meta WHERE key = ?1",
        params![key],
        |row| row.get(0),
    )
    .optional()
    .map_err(|err| format!("Failed reading app_meta[{key}]: {err}"))
}

fn set_meta(conn: &Connection, key: &str, value: &str) -> Result<(), String> {
    conn.execute(
        "INSERT INTO app_meta (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )
    .map_err(|err| format!("Failed writing app_meta[{key}]: {err}"))?;
    Ok(())
}

fn delete_meta(conn: &Connection, key: &str) -> Result<(), String> {
    conn.execute("DELETE FROM app_meta WHERE key = ?1", params![key])
        .map_err(|err| format!("Failed deleting app_meta[{key}]: {err}"))?;
    Ok(())
}

/// Auth token persistence delegated to OS-native keychain via `token_store`.
fn save_auth_token(_conn: &Connection, token: &str) -> Result<(), String> {
    token_store::save_token(token)
}

pub fn get_auth_token(_conn: &Connection) -> Result<Option<String>, String> {
    token_store::get_token()
}

fn has_auth_token(conn: &Connection) -> Result<bool, String> {
    Ok(get_auth_token(conn)?.is_some())
}

fn clear_auth_token(_conn: &Connection) -> Result<(), String> {
    token_store::clear_token()
}

pub fn get_device_settings(conn: &Connection) -> Result<Option<String>, String> {
    get_meta(conn, META_DEVICE_SETTINGS_JSON)
}

pub fn save_device_settings(conn: &Connection, settings_json: &str) -> Result<(), String> {
    let trimmed = settings_json.trim();
    if trimmed.is_empty() {
        return Err("Device settings payload cannot be empty.".to_string());
    }
    serde_json::from_str::<serde_json::Value>(trimmed)
        .map_err(|err| format!("Device settings must be valid JSON: {err}"))?;
    set_meta(conn, META_DEVICE_SETTINGS_JSON, trimmed)
}

fn normalize_path_for_compare(path: &Path) -> PathBuf {
    let canonical = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    #[cfg(target_os = "windows")]
    {
        let s = canonical.to_string_lossy().to_lowercase();
        PathBuf::from(s)
    }
    #[cfg(not(target_os = "windows"))]
    {
        canonical
    }
}

/// Export an atomic, WAL-safe snapshot of the local SQLite database via
/// `VACUUM INTO`, explicitly refusing to overwrite the active database file.
pub fn export_local_backup(
    conn: &Connection,
    active_db_path: &Path,
    dest_path: &str,
) -> Result<String, String> {
    let trimmed = dest_path.trim();
    if trimmed.is_empty() {
        return Err("Backup destination path cannot be empty.".to_string());
    }

    let dest = Path::new(trimmed);
    if normalize_path_for_compare(dest) == normalize_path_for_compare(active_db_path) {
        return Err("Backup destination cannot overwrite the active database file.".to_string());
    }

    if let Some(parent) = dest.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)
            .map_err(|err| format!("Failed creating backup directory: {err}"))?;
    }

    if dest.exists() {
        std::fs::remove_file(dest)
            .map_err(|err| format!("Failed replacing existing backup file: {err}"))?;
    }

    conn.execute("VACUUM INTO ?1", params![trimmed])
        .map_err(|err| format!("Failed exporting SQLite backup: {err}"))?;

    Ok(trimmed.to_string())
}

fn extract_host_only(raw_url: &str) -> String {
    let trimmed = raw_url.trim();
    let (scheme, rest) = match trimmed.split_once("://") {
        Some((s, r)) => (Some(s), r),
        None => (None, trimmed),
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host_port = authority
        .rsplit_once('@')
        .map(|(_, hp)| hp)
        .unwrap_or(authority);

    if host_port.is_empty() {
        return "unconfigured".to_string();
    }

    match scheme {
        Some(s) => format!("{s}://{host_port}"),
        None => host_port.to_string(),
    }
}

/// Return redacted support diagnostics containing zero auth tokens or client PII.
pub fn get_support_diagnostics(
    conn: &Connection,
    active_db_path: &Path,
) -> Result<SupportDiagnostics, String> {
    ensure_initial_meta(conn)?;

    let device_id = get_meta(conn, META_DEVICE_ID)?
        .ok_or_else(|| "Missing device_id in app_meta.".to_string())?;
    let api_base_url = get_meta(conn, META_API_BASE_URL)?
        .unwrap_or_else(|| default_api_base_url().to_string());
    let last_synced_at = get_meta(conn, META_LAST_SYNCED_AT)?;
    let schema_version: i64 = conn
        .query_row(
            "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
            [],
            |row| row.get(0),
        )
        .unwrap_or(0);
    let db_size_bytes = std::fs::metadata(active_db_path)
        .map(|meta| meta.len())
        .unwrap_or(0);
    let pending_outbox_count = count_outbox_by_status(conn, "pending")?;
    let failed_outbox_count = count_outbox_by_status(conn, "failed")?;
    let conflict_outbox_count = count_outbox_by_status(conn, "conflict")?;

    Ok(SupportDiagnostics {
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        os: std::env::consts::OS.to_string(),
        arch: std::env::consts::ARCH.to_string(),
        device_id,
        schema_version,
        db_size_bytes,
        api_host: extract_host_only(&api_base_url),
        last_synced_at,
        pending_outbox_count,
        failed_outbox_count,
        conflict_outbox_count,
    })
}

fn normalize_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return Err("API base URL cannot be empty.".to_string());
    }
    Ok(trimmed.to_string())
}

pub fn ensure_initial_meta(conn: &Connection) -> Result<(), String> {
    if get_meta(conn, META_DEVICE_ID)?.is_none() {
        let device_id = Uuid::new_v4().to_string();
        set_meta(conn, META_DEVICE_ID, &device_id)?;
    }

    if get_meta(conn, META_API_BASE_URL)?.is_none() {
        set_meta(conn, META_API_BASE_URL, default_api_base_url())?;
    }

    Ok(())
}

fn count_outbox_by_status(conn: &Connection, status: &str) -> Result<i64, String> {
    conn.query_row(
        "SELECT COUNT(*) FROM sync_outbox WHERE status = ?1",
        params![status],
        |row| row.get(0),
    )
    .map_err(|err| format!("Failed counting sync_outbox[{status}]: {err}"))
}

pub fn get_bootstrap_state(conn: &Connection) -> Result<AppBootstrapState, String> {
    ensure_initial_meta(conn)?;

    let device_id = get_meta(conn, META_DEVICE_ID)?
        .ok_or_else(|| "Missing device_id in app_meta.".to_string())?;
    let api_base_url = get_meta(conn, META_API_BASE_URL)?
        .unwrap_or_else(|| default_api_base_url().to_string());
    let last_synced_at = get_meta(conn, META_LAST_SYNCED_AT)?;
    let active_org_id = get_meta(conn, META_ACTIVE_ORG_ID)?;
    let user_profile_json = get_meta(conn, META_USER_PROFILE_JSON)?;
    let pending_outbox_count = count_outbox_by_status(conn, "pending")?;
    let failed_outbox_count = count_outbox_by_status(conn, "failed")?;
    let conflict_outbox_count = count_outbox_by_status(conn, "conflict")?;
    let has_session = has_auth_token(conn)?;

    Ok(AppBootstrapState {
        device_id,
        api_base_url,
        last_synced_at,
        active_org_id,
        user_profile_json,
        pending_outbox_count,
        failed_outbox_count,
        conflict_outbox_count,
        has_session,
    })
}

pub fn set_api_base_url(conn: &Connection, url: &str) -> Result<String, String> {
    let normalized = normalize_url(url)?;
    set_meta(conn, META_API_BASE_URL, &normalized)?;
    Ok(normalized)
}

fn clear_workspace_cache_tx(tx: &Transaction<'_>) -> Result<(), String> {
    tx.execute_batch(
        "DELETE FROM counter_sale_payments_cache;
         DELETE FROM counter_sale_items_cache;
         DELETE FROM counter_sales_cache;
         DELETE FROM inventory_movements_cache;
         DELETE FROM products_cache;
         DELETE FROM payments_cache;
         DELETE FROM service_records_cache;
         DELETE FROM appointments_cache;
         DELETE FROM clients_cache;
         DELETE FROM services_cache;
         DELETE FROM providers_cache;
         DELETE FROM organization_cache;
         DELETE FROM sync_outbox;",
    )
    .map_err(|err| format!("Failed clearing cached workspace tables: {err}"))?;

    delete_meta(tx, META_LAST_SYNCED_AT)?;
    delete_meta(tx, META_CACHED_ORG_ID)?;
    Ok(())
}

fn resolve_cached_org_id(conn: &Connection) -> Result<Option<String>, String> {
    if let Some(org_id) = get_meta(conn, META_CACHED_ORG_ID)? {
        let trimmed = org_id.trim();
        if !trimmed.is_empty() {
            return Ok(Some(trimmed.to_string()));
        }
    }

    conn.query_row("SELECT id FROM organization_cache LIMIT 1", [], |row| {
        row.get::<_, String>(0)
    })
    .optional()
    .map_err(|err| format!("Failed reading cached organization id: {err}"))
}

pub fn save_auth_session(
    conn: &mut Connection,
    input: AuthSessionInput,
) -> Result<AppBootstrapState, String> {
    let token = input.token.trim();
    if token.is_empty() {
        return Err("Auth token cannot be empty.".to_string());
    }

    let tx = conn
        .transaction()
        .map_err(|err| format!("Failed starting auth session transaction: {err}"))?;

    let next_org_id = input
        .active_org_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let previous_org_id = resolve_cached_org_id(&tx)?;

    if previous_org_id.as_deref() != next_org_id {
        let has_stale_rows = previous_org_id.is_some();
        if has_stale_rows {
            clear_workspace_cache_tx(&tx)?;
        }
    }

    save_auth_token(&tx, token)?;

    if let Some(url) = input.api_base_url {
        let normalized = normalize_url(&url)?;
        set_meta(&tx, META_API_BASE_URL, &normalized)?;
    }

    match next_org_id {
        Some(org_id) => {
            set_meta(&tx, META_ACTIVE_ORG_ID, org_id)?;
            set_meta(&tx, META_CACHED_ORG_ID, org_id)?;
        }
        None => {
            delete_meta(&tx, META_ACTIVE_ORG_ID)?;
        }
    }

    match input.user_profile_json {
        Some(profile) if !profile.trim().is_empty() => {
            set_meta(&tx, META_USER_PROFILE_JSON, profile.trim())?;
        }
        _ => {
            delete_meta(&tx, META_USER_PROFILE_JSON)?;
        }
    }

    tx.commit()
        .map_err(|err| format!("Failed committing auth session transaction: {err}"))?;

    get_bootstrap_state(conn)
}

pub fn clear_auth_session(conn: &mut Connection) -> Result<AppBootstrapState, String> {
    let tx = conn
        .transaction()
        .map_err(|err| format!("Failed starting sign-out transaction: {err}"))?;

    clear_auth_token(&tx)?;
    delete_meta(&tx, META_ACTIVE_ORG_ID)?;
    delete_meta(&tx, META_USER_PROFILE_JSON)?;

    let unsynced_count: i64 = tx
        .query_row(
            "SELECT COUNT(*) FROM sync_outbox WHERE status IN ('pending', 'failed', 'conflict')",
            [],
            |row| row.get(0),
        )
        .map_err(|err| format!("Failed counting unsynced outbox rows on sign-out: {err}"))?;

    if unsynced_count == 0 {
        clear_workspace_cache_tx(&tx)?;
    } else if let Some(cached_org_id) = resolve_cached_org_id(&tx)? {
        set_meta(&tx, META_CACHED_ORG_ID, &cached_org_id)?;
    }

    tx.commit()
        .map_err(|err| format!("Failed committing sign-out transaction: {err}"))?;

    get_bootstrap_state(conn)
}

fn map_outbox_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<OutboxItem> {
    Ok(OutboxItem {
        id: row.get(0)?,
        idempotency_key: row.get(1)?,
        entity_type: row.get(2)?,
        entity_id: row.get(3)?,
        action: row.get(4)?,
        payload_json: row.get(5)?,
        status: row.get(6)?,
        retry_count: row.get(7)?,
        error_code: row.get(8)?,
        last_error: row.get(9)?,
        conflict_payload_json: row.get(10)?,
        created_at: row.get(11)?,
        updated_at: row.get(12)?,
    })
}

pub fn list_outbox_items(
    conn: &Connection,
    status_filter: Option<&str>,
) -> Result<Vec<OutboxItem>, String> {
    let clean_filter = status_filter
        .map(str::trim)
        .filter(|value| !value.is_empty() && *value != "all");

    if let Some(status) = clean_filter {
        let mut stmt = conn
            .prepare(
                "SELECT id, idempotency_key, entity_type, entity_id, action,
                        payload_json, status, retry_count, error_code, last_error,
                        conflict_payload_json, created_at, updated_at
                 FROM sync_outbox
                 WHERE status = ?1
                 ORDER BY created_at DESC",
            )
            .map_err(|err| format!("Failed preparing filtered outbox query: {err}"))?;

        let rows = stmt
            .query_map(params![status], map_outbox_row)
            .map_err(|err| format!("Failed querying filtered outbox items: {err}"))?;

        return rows
            .collect::<Result<Vec<_>, _>>()
            .map_err(|err| format!("Failed reading filtered outbox row: {err}"));
    }

    let mut stmt = conn
        .prepare(
            "SELECT id, idempotency_key, entity_type, entity_id, action,
                    payload_json, status, retry_count, error_code, last_error,
                    conflict_payload_json, created_at, updated_at
             FROM sync_outbox
             ORDER BY created_at DESC",
        )
        .map_err(|err| format!("Failed preparing outbox query: {err}"))?;

    let rows = stmt
        .query_map([], map_outbox_row)
        .map_err(|err| format!("Failed querying outbox items: {err}"))?;

    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|err| format!("Failed reading outbox row: {err}"))
}

pub fn list_pending_outbox_chronological(conn: &Connection) -> Result<Vec<OutboxItem>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT id, idempotency_key, entity_type, entity_id, action,
                    payload_json, status, retry_count, error_code, last_error,
                    conflict_payload_json, created_at, updated_at
             FROM sync_outbox
             WHERE status = 'pending'
             ORDER BY created_at ASC, rowid ASC",
        )
        .map_err(|err| format!("Failed preparing pending outbox query: {err}"))?;

    let rows = stmt
        .query_map([], map_outbox_row)
        .map_err(|err| format!("Failed querying pending outbox items: {err}"))?;

    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|err| format!("Failed reading pending outbox row: {err}"))
}

pub fn enqueue_outbox_item(
    conn: &mut Connection,
    input: EnqueueOutboxInput,
) -> Result<OutboxItem, String> {
    let entity_type = input.entity_type.trim();
    let entity_id = input.entity_id.trim();
    let action = input.action.trim();
    let payload_json = input.payload_json.trim();

    if entity_type.is_empty() || entity_id.is_empty() || action.is_empty() {
        return Err("entity_type, entity_id, and action are required.".to_string());
    }

    let id = Uuid::new_v4().to_string();
    let idempotency_key = input
        .idempotency_key
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| Uuid::new_v4().to_string());
    let now = Utc::now().to_rfc3339();

    let tx = conn
        .transaction()
        .map_err(|err| format!("Failed starting outbox transaction: {err}"))?;

    tx.execute(
        "INSERT INTO sync_outbox (
            id, idempotency_key, entity_type, entity_id, action,
            payload_json, status, retry_count, error_code, last_error,
            conflict_payload_json, created_at, updated_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'pending', 0, NULL, NULL, NULL, ?7, ?7)",
        params![
            id,
            idempotency_key,
            entity_type,
            entity_id,
            action,
            payload_json,
            now
        ],
    )
    .map_err(|err| format!("Failed inserting outbox item: {err}"))?;

    tx.commit()
        .map_err(|err| format!("Failed committing outbox item: {err}"))?;

    Ok(OutboxItem {
        id,
        idempotency_key,
        entity_type: entity_type.to_string(),
        entity_id: entity_id.to_string(),
        action: action.to_string(),
        payload_json: payload_json.to_string(),
        status: "pending".to_string(),
        retry_count: 0,
        error_code: None,
        last_error: None,
        conflict_payload_json: None,
        created_at: now.clone(),
        updated_at: now,
    })
}

// ---------------------------------------------------------------------------
// Local Front-Desk Read Queries
// ---------------------------------------------------------------------------

pub fn get_workspace_snapshot(conn: &Connection) -> Result<WorkspaceSnapshot, String> {
    let organization = conn
        .query_row(
            "SELECT id, name, slogan, address, contact_email, phone, timezone,
                    default_currency, tax_status, terminology_json,
                    enabled_modules_json, payment_methods_json, updated_at
             FROM organization_cache
             LIMIT 1",
            [],
            |row| {
                Ok(OrganizationRecord {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    slogan: row.get(2)?,
                    address: row.get(3)?,
                    contact_email: row.get(4)?,
                    phone: row.get(5)?,
                    timezone: row.get(6)?,
                    default_currency: row.get(7)?,
                    tax_status: row.get(8)?,
                    terminology_json: row.get(9)?,
                    enabled_modules_json: row.get(10)?,
                    payment_methods_json: row.get(11)?,
                    updated_at: row.get(12)?,
                })
            },
        )
        .optional()
        .map_err(|err| format!("Failed reading organization_cache: {err}"))?;

    let mut provider_stmt = conn
        .prepare(
            "SELECT id, name, role, is_active, updated_at
             FROM providers_cache
             WHERE is_active = 1
             ORDER BY name ASC",
        )
        .map_err(|err| format!("Failed preparing providers query: {err}"))?;

    let providers = provider_stmt
        .query_map([], |row| {
            Ok(ProviderRecord {
                id: row.get(0)?,
                name: row.get(1)?,
                role: row.get(2)?,
                is_active: row.get::<_, i64>(3)? != 0,
                updated_at: row.get(4)?,
            })
        })
        .map_err(|err| format!("Failed querying providers: {err}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|err| format!("Failed reading provider row: {err}"))?;

    let mut service_stmt = conn
        .prepare(
            "SELECT id, name, category, default_fee_centavos, default_summary,
                    default_notes, default_followup_days, is_active, updated_at
             FROM services_cache
             WHERE is_active = 1
             ORDER BY name ASC",
        )
        .map_err(|err| format!("Failed preparing services query: {err}"))?;

    let services = service_stmt
        .query_map([], |row| {
            Ok(ServiceCatalogRecord {
                id: row.get(0)?,
                name: row.get(1)?,
                category: row.get(2)?,
                default_fee_centavos: row.get(3)?,
                default_summary: row.get(4)?,
                default_notes: row.get(5)?,
                default_followup_days: row.get(6)?,
                is_active: row.get::<_, i64>(7)? != 0,
                updated_at: row.get(8)?,
            })
        })
        .map_err(|err| format!("Failed querying services: {err}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|err| format!("Failed reading service row: {err}"))?;

    Ok(WorkspaceSnapshot {
        organization,
        providers,
        services,
    })
}

pub fn list_appointments(
    conn: &Connection,
    filter: Option<AppointmentFilterInput>,
) -> Result<Vec<AppointmentRecord>, String> {
    let date_prefix = filter
        .as_ref()
        .and_then(|f| f.date_prefix.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| format!("{s}%"));
    let status = filter
        .as_ref()
        .and_then(|f| f.status.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "all")
        .map(ToOwned::to_owned);
    let search = filter
        .as_ref()
        .and_then(|f| f.search.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| format!("%{}%", s.to_lowercase()));

    let mut stmt = conn
        .prepare(
            "SELECT a.id, a.client_id, COALESCE(NULLIF(a.client_name, ''), c.full_name, ''),
                    COALESCE(a.client_phone, c.phone), a.provider_id, p.name,
                    a.service_id, s.name, a.service_record_id, a.title,
                    a.scheduled_at, a.scheduled_end_at, a.status, a.appointment_type,
                    a.notes, a.sync_state, a.updated_at
             FROM appointments_cache a
             LEFT JOIN clients_cache c ON c.id = a.client_id
             LEFT JOIN providers_cache p ON p.id = a.provider_id
             LEFT JOIN services_cache s ON s.id = a.service_id
             WHERE (?1 IS NULL OR a.scheduled_at LIKE ?1)
               AND (?2 IS NULL OR a.status = ?2)
               AND (?3 IS NULL OR LOWER(COALESCE(NULLIF(a.client_name, ''), c.full_name, '')) LIKE ?3
                    OR LOWER(COALESCE(a.client_phone, c.phone, '')) LIKE ?3
                    OR LOWER(a.title) LIKE ?3)
             ORDER BY a.scheduled_at ASC",
        )
        .map_err(|err| format!("Failed preparing appointments query: {err}"))?;

    let rows = stmt
        .query_map(params![date_prefix, status, search], |row| {
            Ok(AppointmentRecord {
                id: row.get(0)?,
                client_id: row.get(1)?,
                client_name: row.get(2)?,
                client_phone: row.get(3)?,
                provider_id: row.get(4)?,
                provider_name: row.get(5)?,
                service_id: row.get(6)?,
                service_name: row.get(7)?,
                service_record_id: row.get(8)?,
                title: row.get(9)?,
                scheduled_at: row.get(10)?,
                scheduled_end_at: row.get(11)?,
                status: row.get(12)?,
                appointment_type: row.get(13)?,
                notes: row.get(14)?,
                sync_state: row.get(15)?,
                updated_at: row.get(16)?,
            })
        })
        .map_err(|err| format!("Failed querying appointments: {err}"))?;

    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|err| format!("Failed reading appointment row: {err}"))
}

pub fn list_clients(conn: &Connection, search: Option<&str>) -> Result<Vec<ClientRecord>, String> {
    let like = search
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| format!("%{}%", s.to_lowercase()));

    let mut stmt = conn
        .prepare(
            "SELECT c.id, c.full_name, c.phone, c.email, c.pinned_alert,
                    c.metadata_json, c.sync_state, c.updated_at,
                    COALESCE((
                        SELECT SUM(CASE WHEN sr.net_payable_centavos > COALESCE(paid.total_paid, 0)
                            THEN sr.net_payable_centavos - COALESCE(paid.total_paid, 0) ELSE 0 END)
                        FROM service_records_cache sr
                        LEFT JOIN (
                            SELECT service_record_id, SUM(amount_centavos) AS total_paid
                            FROM payments_cache
                            WHERE status != 'voided'
                            GROUP BY service_record_id
                        ) paid ON paid.service_record_id = sr.id
                        WHERE sr.client_id = c.id
                    ), 0) AS balance_due,
                    (SELECT COUNT(*) FROM service_records_cache sr WHERE sr.client_id = c.id) AS sr_count
             FROM clients_cache c
             WHERE (?1 IS NULL
                    OR LOWER(c.full_name) LIKE ?1
                    OR LOWER(COALESCE(c.phone, '')) LIKE ?1
                    OR LOWER(COALESCE(c.email, '')) LIKE ?1)
             ORDER BY c.full_name ASC",
        )
        .map_err(|err| format!("Failed preparing clients query: {err}"))?;

    let rows = stmt
        .query_map(params![like], |row| {
            Ok(ClientRecord {
                id: row.get(0)?,
                full_name: row.get(1)?,
                phone: row.get(2)?,
                email: row.get(3)?,
                pinned_alert: row.get(4)?,
                metadata_json: row.get(5)?,
                sync_state: row.get(6)?,
                updated_at: row.get(7)?,
                balance_due_centavos: row.get(8)?,
                service_records_count: row.get(9)?,
            })
        })
        .map_err(|err| format!("Failed querying clients: {err}"))?;

    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|err| format!("Failed reading client row: {err}"))
}

pub fn list_service_records(
    conn: &Connection,
    search: Option<&str>,
    client_id: Option<&str>,
) -> Result<Vec<ServiceRecordRow>, String> {
    let like = search
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| format!("%{}%", s.to_lowercase()));
    let cid = client_id
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);

    let mut stmt = conn
        .prepare(
            "SELECT sr.id, sr.client_id, COALESCE(c.full_name, ''), sr.appointment_id,
                    sr.provider_id, p.name, sr.service_id, sr.service_name,
                    sr.gross_fee_centavos, sr.vat_exempt_centavos, sr.discount_type,
                    sr.discount_value, sr.discount_amount_centavos, sr.net_payable_centavos,
                    sr.is_vat_exempt_applied, sr.osca_pwd_id, sr.discount_reason,
                    sr.summary, sr.notes, sr.dental_data_json, sr.recorded_at,
                    COALESCE(paid.total_paid, 0),
                    CASE WHEN sr.net_payable_centavos > COALESCE(paid.total_paid, 0)
                        THEN sr.net_payable_centavos - COALESCE(paid.total_paid, 0) ELSE 0 END,
                    sr.sync_state, sr.updated_at
             FROM service_records_cache sr
             LEFT JOIN clients_cache c ON c.id = sr.client_id
             LEFT JOIN providers_cache p ON p.id = sr.provider_id
             LEFT JOIN (
                 SELECT service_record_id, SUM(amount_centavos) AS total_paid
                 FROM payments_cache
                 WHERE status != 'voided'
                 GROUP BY service_record_id
             ) paid ON paid.service_record_id = sr.id
             WHERE (?1 IS NULL OR sr.client_id = ?1)
               AND (?2 IS NULL
                    OR LOWER(sr.service_name) LIKE ?2
                    OR LOWER(COALESCE(c.full_name, '')) LIKE ?2
                    OR LOWER(COALESCE(sr.summary, '')) LIKE ?2)
             ORDER BY sr.recorded_at DESC",
        )
        .map_err(|err| format!("Failed preparing service_records query: {err}"))?;

    let rows = stmt
        .query_map(params![cid, like], |row| {
            Ok(ServiceRecordRow {
                id: row.get(0)?,
                client_id: row.get(1)?,
                client_name: row.get(2)?,
                appointment_id: row.get(3)?,
                provider_id: row.get(4)?,
                provider_name: row.get(5)?,
                service_id: row.get(6)?,
                service_name: row.get(7)?,
                gross_fee_centavos: row.get(8)?,
                vat_exempt_centavos: row.get(9)?,
                discount_type: row.get(10)?,
                discount_value: row.get(11)?,
                discount_amount_centavos: row.get(12)?,
                net_payable_centavos: row.get(13)?,
                is_vat_exempt_applied: row.get::<_, i64>(14)? != 0,
                osca_pwd_id: row.get(15)?,
                discount_reason: row.get(16)?,
                summary: row.get(17)?,
                notes: row.get(18)?,
                dental_data_json: row.get(19)?,
                recorded_at: row.get(20)?,
                confirmed_paid_centavos: row.get(21)?,
                remaining_balance_centavos: row.get(22)?,
                sync_state: row.get(23)?,
                updated_at: row.get(24)?,
            })
        })
        .map_err(|err| format!("Failed querying service_records: {err}"))?;

    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|err| format!("Failed reading service_record row: {err}"))
}

pub fn list_payments(
    conn: &Connection,
    search: Option<&str>,
    client_id: Option<&str>,
) -> Result<Vec<PaymentRow>, String> {
    let like = search
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| format!("%{}%", s.to_lowercase()));
    let cid = client_id
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);

    let mut stmt = conn
        .prepare(
            "SELECT pay.id, pay.service_record_id, pay.counter_sale_id,
                    COALESCE(NULLIF(cs.slip_number, ''), cs.provisional_slip_number),
                    pay.client_id, COALESCE(c.full_name, ''),
                    sr.service_name, pay.amount_centavos, pay.currency, pay.method,
                    pay.status, pay.payer_type, pay.payer_name, pay.provider_reference,
                    pay.provisional_receipt_no, pay.official_receipt_no, pay.paid_at,
                    pay.sync_state, pay.updated_at,
                    sr.gross_fee_centavos, sr.vat_exempt_centavos, sr.discount_type,
                    sr.discount_amount_centavos, sr.net_payable_centavos, sr.osca_pwd_id,
                    sr.is_vat_exempt_applied,
                    CASE WHEN sr.id IS NOT NULL THEN
                        CASE WHEN sr.net_payable_centavos > COALESCE(paid.total_paid, 0)
                            THEN sr.net_payable_centavos - COALESCE(paid.total_paid, 0) ELSE 0 END
                        ELSE NULL END
             FROM payments_cache pay
             LEFT JOIN clients_cache c ON c.id = pay.client_id
             LEFT JOIN service_records_cache sr ON sr.id = pay.service_record_id
             LEFT JOIN counter_sales_cache cs ON cs.id = pay.counter_sale_id
             LEFT JOIN (
                 SELECT service_record_id, SUM(amount_centavos) AS total_paid
                 FROM payments_cache
                 WHERE status != 'voided'
                 GROUP BY service_record_id
             ) paid ON paid.service_record_id = pay.service_record_id
             WHERE (?1 IS NULL OR pay.client_id = ?1)
               AND (?2 IS NULL
                    OR LOWER(COALESCE(c.full_name, '')) LIKE ?2
                    OR LOWER(COALESCE(pay.official_receipt_no, '')) LIKE ?2
                    OR LOWER(COALESCE(pay.provisional_receipt_no, '')) LIKE ?2
                    OR LOWER(COALESCE(cs.slip_number, '')) LIKE ?2
                    OR LOWER(COALESCE(cs.provisional_slip_number, '')) LIKE ?2
                    OR LOWER(COALESCE(sr.service_name, '')) LIKE ?2
                    OR LOWER(pay.method) LIKE ?2)
             ORDER BY pay.paid_at DESC",
        )
        .map_err(|err| format!("Failed preparing payments query: {err}"))?;

    let rows = stmt
        .query_map(params![cid, like], |row| {
            let is_vat_raw: Option<i64> = row.get(25)?;
            Ok(PaymentRow {
                id: row.get(0)?,
                service_record_id: row.get(1)?,
                counter_sale_id: row.get(2)?,
                counter_sale_slip_number: row.get(3)?,
                client_id: row.get(4)?,
                client_name: row.get(5)?,
                service_name: row.get(6)?,
                amount_centavos: row.get(7)?,
                currency: row.get(8)?,
                method: row.get(9)?,
                status: row.get(10)?,
                payer_type: row.get(11)?,
                payer_name: row.get(12)?,
                provider_reference: row.get(13)?,
                provisional_receipt_no: row.get(14)?,
                official_receipt_no: row.get(15)?,
                paid_at: row.get(16)?,
                sync_state: row.get(17)?,
                updated_at: row.get(18)?,
                gross_fee_centavos: row.get(19)?,
                vat_exempt_centavos: row.get(20)?,
                discount_type: row.get(21)?,
                discount_amount_centavos: row.get(22)?,
                net_payable_centavos: row.get(23)?,
                osca_pwd_id: row.get(24)?,
                is_vat_exempt_applied: is_vat_raw.map(|v| v != 0),
                remaining_balance_centavos: row.get(26)?,
            })
        })
        .map_err(|err| format!("Failed querying payments: {err}"))?;

    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|err| format!("Failed reading payment row: {err}"))
}

fn map_product_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<ProductRecord> {
    Ok(ProductRecord {
        id: row.get(0)?,
        organization_id: row.get(1)?,
        name: row.get(2)?,
        sku: row.get(3)?,
        barcode: row.get(4)?,
        category: row.get(5)?,
        unit: row.get(6)?,
        cost_price_centavos: row.get(7)?,
        selling_price_centavos: row.get(8)?,
        track_inventory: row.get::<_, i64>(9)? != 0,
        stock_on_hand: row.get(10)?,
        low_stock_threshold: row.get(11)?,
        is_active: row.get::<_, i64>(12)? != 0,
        notes: row.get(13)?,
        updated_at: row.get(14)?,
    })
}

pub fn list_products(
    conn: &Connection,
    filter: Option<ProductFilterInput>,
) -> Result<Vec<ProductRecord>, String> {
    let search = filter
        .as_ref()
        .and_then(|f| f.search.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| format!("%{}%", s.to_lowercase()));
    let category = filter
        .as_ref()
        .and_then(|f| f.category.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "all")
        .map(ToOwned::to_owned);
    let status = filter
        .as_ref()
        .and_then(|f| f.status.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "all")
        .map(ToOwned::to_owned);

    let mut stmt = conn
        .prepare(
            "SELECT id, organization_id, name, sku, barcode, category, unit,
                    cost_price_centavos, selling_price_centavos, track_inventory,
                    stock_on_hand, low_stock_threshold, is_active, notes, updated_at
             FROM products_cache
             WHERE is_active = 1
               AND (?1 IS NULL
                    OR LOWER(name) LIKE ?1
                    OR LOWER(COALESCE(sku, '')) LIKE ?1
                    OR LOWER(COALESCE(barcode, '')) LIKE ?1
                    OR LOWER(COALESCE(category, '')) LIKE ?1)
               AND (?2 IS NULL OR category = ?2)
               AND (
                    ?3 IS NULL
                    OR (?3 = 'low_stock' AND track_inventory = 1 AND stock_on_hand > 0 AND stock_on_hand <= low_stock_threshold)
                    OR (?3 = 'out_of_stock' AND track_inventory = 1 AND stock_on_hand <= 0)
                    OR (?3 = 'untracked' AND track_inventory = 0)
               )
             ORDER BY LOWER(name) ASC",
        )
        .map_err(|err| format!("Failed preparing products query: {err}"))?;

    let rows = stmt
        .query_map(params![search, category, status], map_product_row)
        .map_err(|err| format!("Failed querying products: {err}"))?;

    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|err| format!("Failed reading product row: {err}"))
}

pub fn get_inventory_summary(conn: &Connection) -> Result<InventorySummary, String> {
    let (active_products_count, low_stock_count, out_of_stock_count): (i64, i64, i64) = conn
        .query_row(
            "SELECT
                COUNT(*),
                COALESCE(SUM(CASE WHEN track_inventory = 1 AND stock_on_hand > 0 AND stock_on_hand <= low_stock_threshold THEN 1 ELSE 0 END), 0),
                COALESCE(SUM(CASE WHEN track_inventory = 1 AND stock_on_hand <= 0 THEN 1 ELSE 0 END), 0)
             FROM products_cache
             WHERE is_active = 1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .map_err(|err| format!("Failed computing inventory KPIs: {err}"))?;

    let pending_movements_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM inventory_movements_cache WHERE sync_status = 'pending'",
            [],
            |row| row.get(0),
        )
        .map_err(|err| format!("Failed counting pending inventory movements: {err}"))?;

    let mut cat_stmt = conn
        .prepare(
            "SELECT DISTINCT category
             FROM products_cache
             WHERE is_active = 1 AND category IS NOT NULL AND TRIM(category) != ''
             ORDER BY LOWER(category) ASC",
        )
        .map_err(|err| format!("Failed preparing product categories query: {err}"))?;

    let categories = cat_stmt
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(|err| format!("Failed querying product categories: {err}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|err| format!("Failed reading product category: {err}"))?;

    Ok(InventorySummary {
        active_products_count,
        low_stock_count,
        out_of_stock_count,
        pending_movements_count,
        categories,
    })
}

pub fn get_product_detail(conn: &Connection, product_id: &str) -> Result<ProductDetail, String> {
    let product = conn
        .query_row(
            "SELECT id, organization_id, name, sku, barcode, category, unit,
                    cost_price_centavos, selling_price_centavos, track_inventory,
                    stock_on_hand, low_stock_threshold, is_active, notes, updated_at
             FROM products_cache
             WHERE id = ?1",
            params![product_id],
            map_product_row,
        )
        .optional()
        .map_err(|err| format!("Failed loading product detail: {err}"))?
        .ok_or_else(|| "Product not found in local catalog.".to_string())?;

    let mut stmt = conn
        .prepare(
            "SELECT id, server_id, organization_id, product_id, user_id, actor_name,
                    idempotency_key, type, quantity_delta, balance_after,
                    unit_cost_centavos, reference_type, reference_id, notes,
                    occurred_at, sync_status
             FROM inventory_movements_cache
             WHERE product_id = ?1
             ORDER BY occurred_at DESC, rowid DESC
             LIMIT 100",
        )
        .map_err(|err| format!("Failed preparing inventory movements query: {err}"))?;

    let movements = stmt
        .query_map(params![product_id], |row| {
            Ok(InventoryMovementRecord {
                id: row.get(0)?,
                server_id: row.get(1)?,
                organization_id: row.get(2)?,
                product_id: row.get(3)?,
                user_id: row.get(4)?,
                actor_name: row.get(5)?,
                idempotency_key: row.get(6)?,
                movement_type: row.get(7)?,
                quantity_delta: row.get(8)?,
                balance_after: row.get(9)?,
                unit_cost_centavos: row.get(10)?,
                reference_type: row.get(11)?,
                reference_id: row.get(12)?,
                notes: row.get(13)?,
                occurred_at: row.get(14)?,
                sync_status: row.get(15)?,
            })
        })
        .map_err(|err| format!("Failed querying inventory movements: {err}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|err| format!("Failed reading inventory movement row: {err}"))?;

    Ok(ProductDetail { product, movements })
}

pub fn list_counter_sales(
    conn: &Connection,
    search: Option<&str>,
    status_filter: Option<&str>,
) -> Result<Vec<CounterSaleRecord>, String> {
    let like = search
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| format!("%{}%", s.to_lowercase()));
    let status = status_filter
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "all")
        .map(ToOwned::to_owned);

    let mut stmt = conn
        .prepare(
            "SELECT cs.id, cs.server_id, cs.organization_id, cs.client_id,
                    c.full_name, c.phone, cs.user_id, p.name,
                    cs.idempotency_key, cs.slip_number, cs.provisional_slip_number,
                    cs.status, cs.retail_gross_centavos, cs.retail_vat_exempt_centavos,
                    cs.retail_discount_centavos, cs.retail_net_centavos,
                    cs.service_settlement_centavos, cs.grand_total_centavos,
                    cs.total_paid_centavos, cs.change_centavos,
                    cs.discount_type, cs.discount_value, cs.osca_pwd_id,
                    cs.tax_status_snapshot, cs.notes, cs.completed_at,
                    cs.voided_at, cs.voided_by, cs.void_reason,
                    cs.sync_status, cs.updated_at
             FROM counter_sales_cache cs
             LEFT JOIN clients_cache c ON c.id = cs.client_id
             LEFT JOIN providers_cache p ON p.id = cs.user_id
             WHERE (?1 IS NULL OR cs.status = ?1)
               AND (?2 IS NULL
                    OR LOWER(COALESCE(cs.slip_number, '')) LIKE ?2
                    OR LOWER(COALESCE(cs.provisional_slip_number, '')) LIKE ?2
                    OR LOWER(COALESCE(c.full_name, '')) LIKE ?2
                    OR LOWER(COALESCE(cs.notes, '')) LIKE ?2)
             ORDER BY cs.completed_at DESC, cs.rowid DESC
             LIMIT 200",
        )
        .map_err(|err| format!("Failed preparing counter_sales query: {err}"))?;

    let mut sales = stmt
        .query_map(params![status, like], |row| {
            Ok(CounterSaleRecord {
                id: row.get(0)?,
                server_id: row.get(1)?,
                organization_id: row.get(2)?,
                client_id: row.get(3)?,
                client_name: row.get(4)?,
                client_phone: row.get(5)?,
                user_id: row.get(6)?,
                cashier_name: row.get(7)?,
                idempotency_key: row.get(8)?,
                slip_number: row.get(9)?,
                provisional_slip_number: row.get(10)?,
                status: row.get(11)?,
                retail_gross_centavos: row.get(12)?,
                retail_vat_exempt_centavos: row.get(13)?,
                retail_discount_centavos: row.get(14)?,
                retail_net_centavos: row.get(15)?,
                service_settlement_centavos: row.get(16)?,
                grand_total_centavos: row.get(17)?,
                total_paid_centavos: row.get(18)?,
                change_centavos: row.get(19)?,
                discount_type: row.get(20)?,
                discount_value: row.get(21)?,
                osca_pwd_id: row.get(22)?,
                tax_status_snapshot: row.get(23)?,
                notes: row.get(24)?,
                completed_at: row.get(25)?,
                voided_at: row.get(26)?,
                voided_by: row.get(27)?,
                void_reason: row.get(28)?,
                sync_status: row.get(29)?,
                updated_at: row.get(30)?,
                items: Vec::new(),
                payments: Vec::new(),
            })
        })
        .map_err(|err| format!("Failed querying counter_sales: {err}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|err| format!("Failed reading counter_sale row: {err}"))?;

    let mut item_stmt = conn
        .prepare(
            "SELECT id, counter_sale_id, item_type, product_id, service_record_id,
                    description, sku_snapshot, unit_snapshot, quantity,
                    unit_price_centavos, unit_cost_centavos, line_total_centavos
             FROM counter_sale_items_cache
             WHERE counter_sale_id = ?1
             ORDER BY rowid ASC",
        )
        .map_err(|err| format!("Failed preparing counter_sale_items query: {err}"))?;

    let mut pay_stmt = conn
        .prepare(
            "SELECT id, counter_sale_id, method, amount_centavos,
                    tendered_centavos, change_centavos, reference_no
             FROM counter_sale_payments_cache
             WHERE counter_sale_id = ?1
             ORDER BY rowid ASC",
        )
        .map_err(|err| format!("Failed preparing counter_sale_payments query: {err}"))?;

    for sale in &mut sales {
        sale.items = item_stmt
            .query_map(params![sale.id], |row| {
                Ok(CounterSaleItemRecord {
                    id: row.get(0)?,
                    counter_sale_id: row.get(1)?,
                    item_type: row.get(2)?,
                    product_id: row.get(3)?,
                    service_record_id: row.get(4)?,
                    description: row.get(5)?,
                    sku_snapshot: row.get(6)?,
                    unit_snapshot: row.get(7)?,
                    quantity: row.get(8)?,
                    unit_price_centavos: row.get(9)?,
                    unit_cost_centavos: row.get(10)?,
                    line_total_centavos: row.get(11)?,
                })
            })
            .map_err(|err| format!("Failed querying counter_sale_items: {err}"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|err| format!("Failed reading counter_sale_item: {err}"))?;

        sale.payments = pay_stmt
            .query_map(params![sale.id], |row| {
                Ok(CounterSalePaymentRecord {
                    id: row.get(0)?,
                    counter_sale_id: row.get(1)?,
                    method: row.get(2)?,
                    amount_centavos: row.get(3)?,
                    tendered_centavos: row.get(4)?,
                    change_centavos: row.get(5)?,
                    reference_no: row.get(6)?,
                })
            })
            .map_err(|err| format!("Failed querying counter_sale_payments: {err}"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|err| format!("Failed reading counter_sale_payment: {err}"))?;
    }

    Ok(sales)
}

pub fn get_client_unpaid_service_records(
    conn: &Connection,
    client_id: &str,
) -> Result<Vec<ServiceRecordRow>, String> {
    let trimmed = client_id.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let records = list_service_records(conn, None, Some(trimmed))?;
    Ok(records
        .into_iter()
        .filter(|sr| sr.remaining_balance_centavos > 0)
        .collect())
}

pub fn get_client_detail(conn: &Connection, client_id: &str) -> Result<ClientDetail, String> {
    let client = conn
        .query_row(
            "SELECT c.id, c.full_name, c.phone, c.email, c.pinned_alert,
                    c.metadata_json, c.sync_state, c.updated_at, 0, 0
             FROM clients_cache c
             WHERE c.id = ?1",
            params![client_id],
            |row| {
                Ok(ClientRecord {
                    id: row.get(0)?,
                    full_name: row.get(1)?,
                    phone: row.get(2)?,
                    email: row.get(3)?,
                    pinned_alert: row.get(4)?,
                    metadata_json: row.get(5)?,
                    sync_state: row.get(6)?,
                    updated_at: row.get(7)?,
                    balance_due_centavos: row.get(8)?,
                    service_records_count: row.get(9)?,
                })
            },
        )
        .optional()
        .map_err(|err| format!("Failed loading client detail: {err}"))?
        .ok_or_else(|| "Client not found.".to_string())?;

    let service_records = list_service_records(conn, None, Some(client_id))?;
    let payments = list_payments(conn, None, Some(client_id))?;
    let balance_due_centavos: i64 = service_records
        .iter()
        .map(|sr| sr.remaining_balance_centavos)
        .sum();
    let service_records_count = service_records.len() as i64;

    Ok(ClientDetail {
        client: ClientRecord {
            balance_due_centavos,
            service_records_count,
            ..client
        },
        service_records,
        payments,
        balance_due_centavos,
    })
}

fn matches_local_date(ts: &str, target_date: &str) -> bool {
    let trimmed = ts.trim();
    if let Ok(dt) = DateTime::parse_from_rfc3339(trimmed) {
        return dt.with_timezone(&Local).format("%Y-%m-%d").to_string() == target_date;
    }
    trimmed.len() >= 10 && &trimmed[..10] == target_date
}

/// Compute end-of-day front-desk closeout totals from local SQLite caches for
/// a specific local calendar date (`YYYY-MM-DD`).
pub fn get_daily_closeout_summary(
    conn: &Connection,
    date_iso: &str,
) -> Result<DailyCloseoutSummary, String> {
    let target = date_iso.trim();
    if target.len() != 10 || NaiveDate::parse_from_str(target, "%Y-%m-%d").is_err() {
        return Err("Date must be in YYYY-MM-DD format.".to_string());
    }

    let currency: String = conn
        .query_row(
            "SELECT default_currency FROM organization_cache LIMIT 1",
            [],
            |row| row.get(0),
        )
        .optional()
        .unwrap_or(None)
        .unwrap_or_else(|| "PHP".to_string());

    let mut total_collected_centavos: i64 = 0;
    let mut service_revenue_centavos: i64 = 0;
    let mut retail_revenue_centavos: i64 = 0;
    let mut payment_count: i64 = 0;
    let mut synced_payment_count: i64 = 0;
    let mut pending_payment_count: i64 = 0;
    let mut provisional_payment_count: i64 = 0;
    let mut completed_slips_count: i64 = 0;
    let mut voided_slips_count: i64 = 0;
    let mut pending_counter_sales_count: i64 = 0;
    let mut method_totals: BTreeMap<String, (i64, i64)> = BTreeMap::new();

    // 1. Standalone confirmed service payments (exclude counter-sale linked rows to avoid double counting).
    let mut pay_stmt = conn
        .prepare(
            "SELECT method, amount_centavos, paid_at, sync_state, official_receipt_no
             FROM payments_cache
             WHERE status != 'voided' AND counter_sale_id IS NULL",
        )
        .map_err(|err| format!("Failed preparing daily closeout payments query: {err}"))?;

    let pay_rows = pay_stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, Option<String>>(4)?,
            ))
        })
        .map_err(|err| format!("Failed querying daily closeout payments: {err}"))?;

    for row in pay_rows {
        let (method, amount, paid_at, sync_state, official_receipt_no) =
            row.map_err(|err| format!("Failed reading closeout payment row: {err}"))?;
        if !matches_local_date(&paid_at, target) {
            continue;
        }
        total_collected_centavos += amount;
        service_revenue_centavos += amount;
        payment_count += 1;
        if sync_state == "synced" {
            synced_payment_count += 1;
        } else {
            pending_payment_count += 1;
        }
        if official_receipt_no
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .is_none()
        {
            provisional_payment_count += 1;
        }

        let key = method.trim().to_lowercase();
        let entry = method_totals.entry(key).or_insert((0, 0));
        entry.0 += 1;
        entry.1 += amount;
    }

    // 2. Counter Checkout slips & split tenders (single source of truth for retail + linked settlements).
    let mut sale_stmt = conn
        .prepare(
            "SELECT id, status, retail_net_centavos, service_settlement_centavos,
                    grand_total_centavos, completed_at, sync_status, slip_number
             FROM counter_sales_cache",
        )
        .map_err(|err| format!("Failed preparing daily closeout counter_sales query: {err}"))?;

    let sale_rows = sale_stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, i64>(3)?,
                row.get::<_, i64>(4)?,
                row.get::<_, String>(5)?,
                row.get::<_, String>(6)?,
                row.get::<_, Option<String>>(7)?,
            ))
        })
        .map_err(|err| format!("Failed querying daily closeout counter_sales: {err}"))?;

    let mut sale_pay_stmt = conn
        .prepare(
            "SELECT method, amount_centavos
             FROM counter_sale_payments_cache
             WHERE counter_sale_id = ?1",
        )
        .map_err(|err| format!("Failed preparing closeout counter_sale_payments query: {err}"))?;

    for row in sale_rows {
        let (
            sale_id,
            status,
            retail_net,
            service_settlement,
            grand_total,
            completed_at,
            sync_status,
            slip_number,
        ) = row.map_err(|err| format!("Failed reading closeout counter_sale row: {err}"))?;
        if !matches_local_date(&completed_at, target) {
            continue;
        }
        if sync_status != "synced" {
            pending_counter_sales_count += 1;
        }
        if status == "voided" {
            voided_slips_count += 1;
            continue;
        }
        completed_slips_count += 1;
        retail_revenue_centavos += retail_net;
        service_revenue_centavos += service_settlement;
        total_collected_centavos += grand_total;

        let is_synced = sync_status == "synced";
        let has_official_slip = slip_number
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .is_some();

        let sp_rows = sale_pay_stmt
            .query_map(params![sale_id], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
            })
            .map_err(|err| format!("Failed querying closeout sale payments: {err}"))?;

        for sp in sp_rows {
            let (method, amount) =
                sp.map_err(|err| format!("Failed reading closeout sale payment: {err}"))?;
            payment_count += 1;
            if is_synced {
                synced_payment_count += 1;
            } else {
                pending_payment_count += 1;
            }
            if !has_official_slip {
                provisional_payment_count += 1;
            }
            let key = method.trim().to_lowercase();
            let entry = method_totals.entry(key).or_insert((0, 0));
            entry.0 += 1;
            entry.1 += amount;
        }
    }

    let method_order = ["cash", "gcash", "card", "bank_transfer", "hmo", "other"];
    let mut by_method = Vec::new();
    for key in method_order {
        if let Some((count, total_centavos)) = method_totals.remove(key) {
            by_method.push(PaymentMethodBreakdown {
                method: key.to_string(),
                count,
                total_centavos,
            });
        }
    }
    for (method, (count, total_centavos)) in method_totals {
        by_method.push(PaymentMethodBreakdown {
            method,
            count,
            total_centavos,
        });
    }

    let mut service_record_count: i64 = 0;
    let mut total_gross_centavos: i64 = 0;
    let mut total_vat_exempt_centavos: i64 = 0;
    let mut total_discount_centavos: i64 = 0;
    let mut total_net_billed_centavos: i64 = 0;
    let mut discount_totals: BTreeMap<String, (i64, i64)> = BTreeMap::new();

    let mut sr_stmt = conn
        .prepare(
            "SELECT gross_fee_centavos, vat_exempt_centavos, discount_type,
                    discount_amount_centavos, net_payable_centavos, recorded_at
             FROM service_records_cache",
        )
        .map_err(|err| format!("Failed preparing daily closeout service records query: {err}"))?;

    let sr_rows = sr_stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, i64>(3)?,
                row.get::<_, i64>(4)?,
                row.get::<_, String>(5)?,
            ))
        })
        .map_err(|err| format!("Failed querying daily closeout service records: {err}"))?;

    for row in sr_rows {
        let (gross, vat_exempt, discount_type, discount_amount, net_payable, recorded_at) =
            row.map_err(|err| format!("Failed reading closeout service record row: {err}"))?;
        if !matches_local_date(&recorded_at, target) {
            continue;
        }
        service_record_count += 1;
        total_gross_centavos += gross;
        total_vat_exempt_centavos += vat_exempt;
        total_discount_centavos += discount_amount;
        total_net_billed_centavos += net_payable;

        let dtype = discount_type.trim().to_lowercase();
        if dtype != "none" && discount_amount > 0 {
            let entry = discount_totals.entry(dtype).or_insert((0, 0));
            entry.0 += 1;
            entry.1 += discount_amount;
        }
    }

    let discount_order = ["senior_citizen", "pwd", "percentage", "fixed"];
    let mut discounts_by_type = Vec::new();
    for key in discount_order {
        if let Some((count, total_centavos)) = discount_totals.remove(key) {
            discounts_by_type.push(DiscountBreakdown {
                discount_type: key.to_string(),
                count,
                total_centavos,
            });
        }
    }
    for (discount_type, (count, total_centavos)) in discount_totals {
        discounts_by_type.push(DiscountBreakdown {
            discount_type,
            count,
            total_centavos,
        });
    }

    Ok(DailyCloseoutSummary {
        date_iso: target.to_string(),
        currency,
        total_collected_centavos,
        payment_count,
        by_method,
        service_record_count,
        total_gross_centavos,
        total_vat_exempt_centavos,
        total_discount_centavos,
        discounts_by_type,
        total_net_billed_centavos,
        synced_payment_count,
        pending_payment_count,
        provisional_payment_count,
        service_revenue_centavos,
        retail_revenue_centavos,
        completed_slips_count,
        voided_slips_count,
        pending_counter_sales_count,
    })
}

fn remove_file_if_exists(path: &Path) -> Result<(), String> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(format!("Failed removing {}: {err}", path.display())),
    }
}

fn sidecar_path(db_path: &Path, suffix: &str) -> PathBuf {
    let mut os = db_path.as_os_str().to_os_string();
    os.push(suffix);
    PathBuf::from(os)
}

fn validate_backup_candidate(source: &Path) -> Result<i64, String> {
    let ro = Connection::open_with_flags(
        source,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|err| format!("Selected file is not a readable SQLite database: {err}"))?;

    let mut check_stmt = ro
        .prepare("PRAGMA quick_check;")
        .map_err(|err| format!("Selected file failed integrity check: {err}"))?;
    let check_rows = check_stmt
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(|err| format!("Selected file failed integrity check: {err}"))?;

    for row in check_rows {
        let status = row.map_err(|err| format!("Failed reading integrity check result: {err}"))?;
        if status.trim().to_lowercase() != "ok" {
            return Err(format!(
                "Selected backup failed SQLite integrity check: {status}"
            ));
        }
    }
    drop(check_stmt);

    let required_tables = [
        "schema_migrations",
        "app_meta",
        "sync_outbox",
        "clients_cache",
        "service_records_cache",
        "payments_cache",
    ];
    for table in required_tables {
        let exists: bool = ro
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1)",
                params![table],
                |row| row.get(0),
            )
            .map_err(|err| format!("Failed verifying backup table '{table}': {err}"))?;
        if !exists {
            return Err(format!(
                "Selected file is not a valid Folix Desktop backup (missing table '{table}')."
            ));
        }
    }

    let schema_version: i64 = ro
        .query_row(
            "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
            [],
            |row| row.get(0),
        )
        .map_err(|err| format!("Failed reading backup schema version: {err}"))?;

    if schema_version <= 0 {
        return Err("Selected backup contains no valid schema migrations.".to_string());
    }
    if schema_version > migrations::LATEST_SCHEMA_VERSION {
        return Err(format!(
            "Selected backup uses newer schema v{schema_version} (this app supports up to v{}). Update Folix Desktop before restoring.",
            migrations::LATEST_SCHEMA_VERSION
        ));
    }

    drop(ro);
    Ok(schema_version)
}

/// Safely restore a validated Folix Desktop `.db` snapshot while handling WAL
/// checkpointing, sidecar cleanup, automatic pre-restore safety backup, and
/// rollback on failure.
pub fn restore_local_backup(
    conn_slot: &mut Option<Connection>,
    active_db_path: &Path,
    source_path: &str,
) -> Result<RestoreBackupResult, String> {
    let trimmed = source_path.trim();
    if trimmed.is_empty() {
        return Err("Backup source path cannot be empty.".to_string());
    }

    let source = Path::new(trimmed);
    if !source.exists() || !source.is_file() {
        return Err("Selected backup file does not exist.".to_string());
    }

    if normalize_path_for_compare(source) == normalize_path_for_compare(active_db_path) {
        return Err("Cannot restore directly from the active database file.".to_string());
    }

    let schema_version = validate_backup_candidate(source)?;

    let backups_dir = active_db_path
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join("backups");
    std::fs::create_dir_all(&backups_dir)
        .map_err(|err| format!("Failed creating safety backups directory: {err}"))?;

    let stamp = Local::now().format("%Y%m%d-%H%M%S");
    let mut safety_backup_path = backups_dir.join(format!("pre-restore-{stamp}.db"));
    if safety_backup_path.exists() {
        let short_id = Uuid::new_v4()
            .to_string()
            .chars()
            .take(6)
            .collect::<String>();
        safety_backup_path = backups_dir.join(format!("pre-restore-{stamp}-{short_id}.db"));
    }
    let safety_backup_str = safety_backup_path.to_string_lossy().to_string();

    {
        let current = conn_slot
            .as_ref()
            .ok_or_else(|| "Active database connection is not available.".to_string())?;
        export_local_backup(current, active_db_path, &safety_backup_str)?;
    }

    let active_conn = conn_slot
        .take()
        .ok_or_else(|| "Active database connection is not available.".to_string())?;
    let _ = active_conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
    drop(active_conn);

    let wal_path = sidecar_path(active_db_path, "-wal");
    let shm_path = sidecar_path(active_db_path, "-shm");
    let temp_restore_path = sidecar_path(active_db_path, ".restore.tmp");

    let replace_result = (|| -> Result<Connection, String> {
        remove_file_if_exists(&wal_path)?;
        remove_file_if_exists(&shm_path)?;
        remove_file_if_exists(&temp_restore_path)?;

        std::fs::copy(source, &temp_restore_path)
            .map_err(|err| format!("Failed staging backup file: {err}"))?;

        remove_file_if_exists(active_db_path)?;
        std::fs::rename(&temp_restore_path, active_db_path)
            .map_err(|err| format!("Failed replacing active database file: {err}"))?;

        open_and_initialize_db(active_db_path)
    })();

    match replace_result {
        Ok(reopened) => {
            *conn_slot = Some(reopened);
            Ok(RestoreBackupResult {
                restored_from: trimmed.to_string(),
                safety_backup_path: safety_backup_str,
                schema_version,
            })
        }
        Err(orig_err) => {
            let _ = remove_file_if_exists(&temp_restore_path);
            let _ = remove_file_if_exists(&wal_path);
            let _ = remove_file_if_exists(&shm_path);
            let _ = std::fs::copy(&safety_backup_path, active_db_path);
            if let Ok(recovered) = open_and_initialize_db(active_db_path) {
                *conn_slot = Some(recovered);
            }
            Err(orig_err)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::migrations::run_migrations;

    fn setup_in_memory_db() -> Connection {
        let mut conn = Connection::open_in_memory().expect("open in-memory db");
        run_migrations(&mut conn).expect("run migrations");
        ensure_initial_meta(&conn).expect("seed initial meta");
        conn
    }

    #[test]
    fn migrations_are_idempotent_and_seed_device_id() {
        let mut conn = setup_in_memory_db();
        let initial_state = get_bootstrap_state(&conn).expect("bootstrap state");
        assert!(!initial_state.device_id.is_empty());
        assert!(Uuid::parse_str(&initial_state.device_id).is_ok());
        assert!(!initial_state.has_session);

        run_migrations(&mut conn).expect("re-run migrations");
        ensure_initial_meta(&conn).expect("re-seed meta");

        let second_state = get_bootstrap_state(&conn).expect("second bootstrap state");
        assert_eq!(initial_state.device_id, second_state.device_id);
    }

    #[test]
    fn api_base_url_trims_trailing_slash() {
        let conn = setup_in_memory_db();
        let saved = set_api_base_url(&conn, "https://clinic.folix.ph/  ").expect("save url");
        assert_eq!(saved, "https://clinic.folix.ph");
        assert!(set_api_base_url(&conn, "   ").is_err());
    }

    #[test]
    fn auth_session_save_and_clear_preserves_device_and_url() {
        let mut conn = setup_in_memory_db();
        let initial = get_bootstrap_state(&conn).expect("initial state");

        let signed_in = save_auth_session(
            &mut conn,
            AuthSessionInput {
                token: "sanctum-token-123".to_string(),
                api_base_url: Some("https://demo.folix.ph/".to_string()),
                active_org_id: Some("org-1".to_string()),
                user_profile_json: Some(r#"{"id":"u-1","name":"Front Desk"}"#.to_string()),
            },
        )
        .expect("save session");

        assert!(signed_in.has_session);
        assert_eq!(
            get_auth_token(&conn).expect("token").as_deref(),
            Some("sanctum-token-123")
        );
        assert_eq!(signed_in.device_id, initial.device_id);
        assert_eq!(signed_in.api_base_url, "https://demo.folix.ph");
        assert_eq!(signed_in.active_org_id.as_deref(), Some("org-1"));
        assert!(signed_in.user_profile_json.is_some());

        let signed_out = clear_auth_session(&mut conn).expect("clear session");
        assert!(!signed_out.has_session);
        assert!(get_auth_token(&conn).expect("cleared token").is_none());
        assert_eq!(signed_out.device_id, initial.device_id);
        assert_eq!(signed_out.api_base_url, "https://demo.folix.ph");
        assert!(signed_out.active_org_id.is_none());
        assert!(signed_out.user_profile_json.is_none());
    }

    #[test]
    fn outbox_enqueue_list_and_counts_work() {
        let mut conn = setup_in_memory_db();

        let item = enqueue_outbox_item(
            &mut conn,
            EnqueueOutboxInput {
                idempotency_key: None,
                entity_type: "client".to_string(),
                entity_id: "client-001".to_string(),
                action: "create".to_string(),
                payload_json: r#"{"full_name":"Maria Santos"}"#.to_string(),
            },
        )
        .expect("enqueue item");

        assert_eq!(item.status, "pending");
        assert!(Uuid::parse_str(&item.idempotency_key).is_ok());

        let all_items = list_outbox_items(&conn, None).expect("list all");
        assert_eq!(all_items.len(), 1);
        assert_eq!(all_items[0].id, item.id);

        let pending_items = list_outbox_items(&conn, Some("pending")).expect("list pending");
        assert_eq!(pending_items.len(), 1);

        let failed_items = list_outbox_items(&conn, Some("failed")).expect("list failed");
        assert!(failed_items.is_empty());

        let state = get_bootstrap_state(&conn).expect("bootstrap state");
        assert_eq!(state.pending_outbox_count, 1);
        assert_eq!(state.failed_outbox_count, 0);
        assert_eq!(state.conflict_outbox_count, 0);
    }

    #[test]
    fn legacy_plaintext_token_migrates_to_keychain_and_deletes_meta_row() {
        let conn = setup_in_memory_db();
        clear_auth_token(&conn).expect("reset test token");
        set_meta(&conn, "auth_token", "legacy-secret-token").expect("seed legacy token");

        token_store::migrate_legacy_token_from_meta(&conn).expect("migrate legacy token");

        assert_eq!(
            get_meta(&conn, "auth_token").expect("check meta deleted"),
            None
        );
        assert_eq!(
            get_auth_token(&conn).expect("read migrated token").as_deref(),
            Some("legacy-secret-token")
        );
        clear_auth_token(&conn).expect("cleanup");
    }

    #[test]
    fn backup_uses_vacuum_into_and_blocks_active_db_overwrite() {
        let temp_dir = std::env::temp_dir().join(format!("folix-backup-test-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&temp_dir).expect("create temp dir");
        let db_path = temp_dir.join("folix-desktop.db");
        let backup_path = temp_dir.join("backup.db");

        let mut conn = Connection::open(&db_path).expect("open file db");
        run_migrations(&mut conn).expect("run migrations");
        ensure_initial_meta(&conn).expect("seed meta");

        let overwrite_err =
            export_local_backup(&conn, &db_path, db_path.to_str().expect("db path str"));
        assert!(overwrite_err.is_err());

        let exported =
            export_local_backup(&conn, &db_path, backup_path.to_str().expect("backup path str"))
                .expect("export backup");
        assert_eq!(exported, backup_path.to_str().unwrap());
        assert!(backup_path.exists());
        assert!(std::fs::metadata(&backup_path).expect("backup meta").len() > 0);

        let backup_conn = Connection::open(&backup_path).expect("open backup");
        let schema_v: i64 = backup_conn
            .query_row("SELECT MAX(version) FROM schema_migrations", [], |r| {
                r.get(0)
            })
            .expect("backup schema version");
        assert_eq!(schema_v, migrations::LATEST_SCHEMA_VERSION);

        drop(backup_conn);
        drop(conn);
        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn support_diagnostics_redacts_tokens_url_credentials_and_pii() {
        let mut conn = setup_in_memory_db();
        save_auth_session(
            &mut conn,
            AuthSessionInput {
                token: "super-secret-sanctum-token".to_string(),
                api_base_url: Some(
                    "https://user:pass@clinic.folix.ph:8443/api/v1?secret=xyz".to_string(),
                ),
                active_org_id: Some("org-secret".to_string()),
                user_profile_json: Some(r#"{"name":"Sensitive User","email":"a@b.com"}"#.to_string()),
            },
        )
        .expect("save session");

        let diag = get_support_diagnostics(&conn, Path::new("nonexistent.db")).expect("diagnostics");
        let serialized = serde_json::to_string(&diag).expect("serialize diagnostics");

        assert_eq!(diag.api_host, "https://clinic.folix.ph:8443");
        assert_eq!(diag.schema_version, migrations::LATEST_SCHEMA_VERSION);
        assert!(!serialized.contains("super-secret-sanctum-token"));
        assert!(!serialized.contains("user:pass"));
        assert!(!serialized.contains("secret=xyz"));
        assert!(!serialized.contains("Sensitive User"));
        assert!(!serialized.contains("a@b.com"));

        clear_auth_session(&mut conn).expect("cleanup");
    }

    #[test]
    fn daily_closeout_aggregates_methods_discounts_and_pending_counts() {
        let conn = setup_in_memory_db();
        conn.execute(
            "INSERT INTO organization_cache (id, name, tax_status, default_currency, updated_at)
             VALUES ('org-1', 'Smile Craft', 'vat_registered', 'PHP', '2026-12-27T00:00:00Z')",
            [],
        )
        .expect("insert org");

        // Service records on 2026-12-27 (using explicit local-safe timestamps)
        let target_date = "2026-12-27";
        let local_ts_1 = format!("{target_date} 09:00:00");
        let local_ts_2 = format!("{target_date} 10:30:00");
        let local_ts_3 = format!("{target_date} 14:00:00");
        let other_day_ts = "2026-12-26 11:00:00";

        conn.execute(
            "INSERT INTO service_records_cache (
                id, client_id, service_name, gross_fee_centavos, vat_exempt_centavos,
                discount_type, discount_amount_centavos, net_payable_centavos, recorded_at, sync_state, updated_at
             ) VALUES
             ('sr-1', 'c-1', 'Extraction', 112000, 12000, 'senior_citizen', 20000, 80000, ?1, 'synced', ?1),
             ('sr-2', 'c-2', 'Cleaning', 100000, 0, 'pwd', 20000, 80000, ?2, 'pending', ?2),
             ('sr-3', 'c-3', 'Whitening', 500000, 0, 'percentage', 50000, 450000, ?3, 'synced', ?3),
             ('sr-4', 'c-4', 'Checkup', 100000, 0, 'fixed', 10000, 90000, ?3, 'synced', ?3),
             ('sr-old', 'c-1', 'Old Visit', 200000, 0, 'none', 0, 200000, ?4, 'synced', ?4)",
            params![local_ts_1, local_ts_2, local_ts_3, other_day_ts],
        )
        .expect("insert service records");

        conn.execute(
            "INSERT INTO payments_cache (
                id, service_record_id, client_id, amount_centavos, method, status,
                provisional_receipt_no, official_receipt_no, paid_at, sync_state, updated_at
             ) VALUES
             ('p-1', 'sr-1', 'c-1', 80000, 'cash', 'confirmed', 'PROV-1', 'AR-001', ?1, 'synced', ?1),
             ('p-2', 'sr-2', 'c-2', 50000, 'gcash', 'confirmed', 'PROV-2', NULL, ?2, 'pending', ?2),
             ('p-3', 'sr-2', 'c-2', 30000, 'cash', 'confirmed', 'PROV-3', NULL, ?3, 'pending', ?3),
             ('p-void', 'sr-3', 'c-3', 99999, 'card', 'voided', 'PROV-4', 'AR-002', ?3, 'synced', ?3),
             ('p-old', 'sr-old', 'c-1', 200000, 'cash', 'confirmed', 'PROV-0', 'AR-000', ?4, 'synced', ?4)",
            params![local_ts_1, local_ts_2, local_ts_3, other_day_ts],
        )
        .expect("insert payments");

        let summary = get_daily_closeout_summary(&conn, target_date).expect("closeout summary");
        assert_eq!(summary.date_iso, target_date);
        assert_eq!(summary.currency, "PHP");
        assert_eq!(summary.payment_count, 3);
        assert_eq!(summary.total_collected_centavos, 160000);
        assert_eq!(summary.synced_payment_count, 1);
        assert_eq!(summary.pending_payment_count, 2);
        assert_eq!(summary.provisional_payment_count, 2);

        assert_eq!(summary.by_method.len(), 2);
        assert_eq!(summary.by_method[0].method, "cash");
        assert_eq!(summary.by_method[0].count, 2);
        assert_eq!(summary.by_method[0].total_centavos, 110000);
        assert_eq!(summary.by_method[1].method, "gcash");
        assert_eq!(summary.by_method[1].count, 1);
        assert_eq!(summary.by_method[1].total_centavos, 50000);

        assert_eq!(summary.service_record_count, 4);
        assert_eq!(summary.total_gross_centavos, 812000);
        assert_eq!(summary.total_vat_exempt_centavos, 12000);
        assert_eq!(summary.total_discount_centavos, 100000);
        assert_eq!(summary.total_net_billed_centavos, 700000);
        assert_eq!(summary.discounts_by_type.len(), 4);
        assert_eq!(summary.discounts_by_type[0].discount_type, "senior_citizen");
        assert_eq!(summary.discounts_by_type[1].discount_type, "pwd");
        assert_eq!(summary.discounts_by_type[2].discount_type, "percentage");
        assert_eq!(summary.discounts_by_type[3].discount_type, "fixed");

        assert!(get_daily_closeout_summary(&conn, "not-a-date").is_err());
    }

    #[test]
    fn restore_local_backup_replaces_db_creates_safety_backup_and_rejects_invalid_files() {
        let temp_dir = std::env::temp_dir().join(format!("folix-restore-test-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&temp_dir).expect("create temp dir");
        let active_path = temp_dir.join("folix-desktop.db");
        let valid_backup_path = temp_dir.join("valid-backup.db");
        let foreign_db_path = temp_dir.join("foreign.db");
        let garbage_path = temp_dir.join("garbage.db");
        let newer_schema_path = temp_dir.join("newer-schema.db");

        // Build active DB with "LIVE CLIENT"
        let live_conn = open_and_initialize_db(&active_path).expect("init live db");
        live_conn
            .execute(
                "INSERT INTO clients_cache (id, full_name, sync_state, updated_at)
                 VALUES ('c-live', 'LIVE CLIENT', 'synced', '2026-12-27T00:00:00Z')",
                [],
            )
            .expect("insert live client");

        // Build valid backup DB with "BACKUP CLIENT"
        {
            let b_conn = open_and_initialize_db(&valid_backup_path).expect("init backup db");
            b_conn
                .execute(
                    "INSERT INTO clients_cache (id, full_name, sync_state, updated_at)
                     VALUES ('c-bak', 'BACKUP CLIENT', 'synced', '2026-12-26T00:00:00Z')",
                    [],
                )
                .expect("insert backup client");
            let _ = b_conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
        }

        // Foreign SQLite file (missing Folix tables)
        {
            let f_conn = Connection::open(&foreign_db_path).expect("open foreign db");
            f_conn
                .execute("CREATE TABLE notes (id INTEGER PRIMARY KEY, body TEXT)", [])
                .expect("create foreign table");
        }

        // Garbage non-SQLite file
        std::fs::write(&garbage_path, b"this is not a sqlite file").expect("write garbage");

        // Newer incompatible schema file
        {
            let n_conn = open_and_initialize_db(&newer_schema_path).expect("init newer db");
            n_conn
                .execute(
                    "INSERT INTO schema_migrations (version, name, applied_at)
                     VALUES (999, 'future_migration', '2027-01-01T00:00:00Z')",
                    [],
                )
                .expect("insert future migration");
            let _ = n_conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
        }

        let mut slot = Some(live_conn);

        // Reject active DB path
        assert!(restore_local_backup(
            &mut slot,
            &active_path,
            active_path.to_str().unwrap()
        )
        .is_err());

        // Reject foreign SQLite file
        assert!(restore_local_backup(
            &mut slot,
            &active_path,
            foreign_db_path.to_str().unwrap()
        )
        .is_err());

        // Reject non-SQLite garbage file
        assert!(restore_local_backup(
            &mut slot,
            &active_path,
            garbage_path.to_str().unwrap()
        )
        .is_err());

        // Reject newer schema version
        assert!(restore_local_backup(
            &mut slot,
            &active_path,
            newer_schema_path.to_str().unwrap()
        )
        .is_err());

        // Live data must still be untouched after rejected restores
        let still_live: String = slot
            .as_ref()
            .unwrap()
            .query_row("SELECT full_name FROM clients_cache LIMIT 1", [], |r| {
                r.get(0)
            })
            .expect("verify live untouched");
        assert_eq!(still_live, "LIVE CLIENT");

        // Restore valid backup
        let res = restore_local_backup(
            &mut slot,
            &active_path,
            valid_backup_path.to_str().unwrap(),
        )
        .expect("restore valid backup");
        assert_eq!(res.schema_version, migrations::LATEST_SCHEMA_VERSION);
        assert!(Path::new(&res.safety_backup_path).exists());

        // Active DB now contains BACKUP CLIENT
        let restored_name: String = slot
            .as_ref()
            .unwrap()
            .query_row("SELECT full_name FROM clients_cache LIMIT 1", [], |r| {
                r.get(0)
            })
            .expect("verify restored client");
        assert_eq!(restored_name, "BACKUP CLIENT");

        // Safety backup preserves pre-restore LIVE CLIENT
        let safety_conn = Connection::open(&res.safety_backup_path).expect("open safety backup");
        let safety_name: String = safety_conn
            .query_row("SELECT full_name FROM clients_cache LIMIT 1", [], |r| {
                r.get(0)
            })
            .expect("verify safety client");
        assert_eq!(safety_name, "LIVE CLIENT");

        drop(safety_conn);
        drop(slot);
        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn clear_auth_session_wipes_tenant_cache_when_no_unsynced_items_exist() {
        let mut conn = setup_in_memory_db();
        let initial = get_bootstrap_state(&conn).expect("initial state");
        save_device_settings(&conn, r#"{"printMode":"thermal"}"#).expect("save device settings");
        set_meta(&conn, META_LAST_SYNCED_AT, "2026-12-27T00:00:00Z").expect("set last synced");

        save_auth_session(
            &mut conn,
            AuthSessionInput {
                token: "tok-org-a".to_string(),
                api_base_url: Some("https://a.folix.ph".to_string()),
                active_org_id: Some("org-a".to_string()),
                user_profile_json: Some(r#"{"name":"Test User","email":"test@example.com"}"#.to_string()),
            },
        )
        .expect("save org a session");

        conn.execute(
            "INSERT INTO organization_cache (id, name, tax_status, updated_at)
             VALUES ('org-a', 'Org A Clinic', 'non_vat', '2026-12-27T00:00:00Z')",
            [],
        )
        .expect("insert org a");
        conn.execute(
            "INSERT INTO clients_cache (id, full_name, sync_state, updated_at)
             VALUES ('c-a', 'Alice Org A', 'synced', '2026-12-27T00:00:00Z')",
            [],
        )
        .expect("insert client a");

        let cleared = clear_auth_session(&mut conn).expect("clear session");
        assert!(!cleared.has_session);
        assert!(cleared.last_synced_at.is_none());
        assert_eq!(cleared.device_id, initial.device_id);
        assert_eq!(cleared.api_base_url, "https://a.folix.ph");
        assert!(get_device_settings(&conn).expect("device settings").is_some());

        let org_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM organization_cache", [], |r| r.get(0))
            .expect("count orgs");
        let client_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM clients_cache", [], |r| r.get(0))
            .expect("count clients");
        assert_eq!(org_count, 0);
        assert_eq!(client_count, 0);
        assert_eq!(get_meta(&conn, META_CACHED_ORG_ID).expect("cached org"), None);
    }

    #[test]
    fn save_auth_session_switches_org_and_wipes_previous_org_cache_and_outbox() {
        let mut conn = setup_in_memory_db();
        save_auth_session(
            &mut conn,
            AuthSessionInput {
                token: "tok-org-a".to_string(),
                api_base_url: Some("http://localhost:8000".to_string()),
                active_org_id: Some("org-a".to_string()),
                user_profile_json: Some(r#"{"name":"Test","email":"test@example.com"}"#.to_string()),
            },
        )
        .expect("login org a");

        conn.execute(
            "INSERT INTO organization_cache (id, name, tax_status, updated_at)
             VALUES ('org-a', 'Org A Clinic', 'non_vat', '2026-12-27T00:00:00Z')",
            [],
        )
        .expect("insert org a");
        conn.execute(
            "INSERT INTO clients_cache (id, full_name, sync_state, updated_at)
             VALUES ('c-a', 'Alice Org A', 'pending', '2026-12-27T00:00:00Z')",
            [],
        )
        .expect("insert pending client a");
        set_meta(&conn, META_LAST_SYNCED_AT, "2026-12-27T00:00:00Z").expect("set last synced");
        enqueue_outbox_item(
            &mut conn,
            EnqueueOutboxInput {
                idempotency_key: None,
                entity_type: "client".to_string(),
                entity_id: "c-a".to_string(),
                action: "create".to_string(),
                payload_json: "{}".to_string(),
            },
        )
        .expect("enqueue pending outbox item");

        // Signing out while pending outbox exists preserves org-a cache for same-org re-login
        let after_logout = clear_auth_session(&mut conn).expect("logout with pending");
        assert_eq!(after_logout.pending_outbox_count, 1);
        assert_eq!(
            get_meta(&conn, META_CACHED_ORG_ID).expect("cached org preserved").as_deref(),
            Some("org-a")
        );

        // Re-logging in as the same org preserves pending data
        let same_org = save_auth_session(
            &mut conn,
            AuthSessionInput {
                token: "tok-org-a-2".to_string(),
                api_base_url: None,
                active_org_id: Some("org-a".to_string()),
                user_profile_json: None,
            },
        )
        .expect("re-login org a");
        assert_eq!(same_org.pending_outbox_count, 1);

        // Switching into dev-org (or a different org) wipes org-a cache, outbox & last_synced_at
        let dev_session = save_auth_session(
            &mut conn,
            AuthSessionInput {
                token: "dev-local-token".to_string(),
                api_base_url: None,
                active_org_id: Some("dev-org".to_string()),
                user_profile_json: Some(r#"{"name":"Front Desk (Dev)","email":"frontdesk@folix.local"}"#.to_string()),
            },
        )
        .expect("switch to dev-org");
        assert_eq!(dev_session.pending_outbox_count, 0);
        assert!(dev_session.last_synced_at.is_none());

        let org_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM organization_cache", [], |r| r.get(0))
            .expect("count orgs");
        let client_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM clients_cache", [], |r| r.get(0))
            .expect("count clients");
        assert_eq!(org_count, 0);
        assert_eq!(client_count, 0);

        clear_auth_session(&mut conn).expect("cleanup");
    }
}
