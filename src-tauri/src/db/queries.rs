use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};
use std::path::{Path, PathBuf};
use uuid::Uuid;

use super::models::{
    AppBootstrapState, AppointmentFilterInput, AppointmentRecord, AuthSessionInput, ClientDetail,
    ClientRecord, EnqueueOutboxInput, OrganizationRecord, OutboxItem, PaymentRow, ProviderRecord,
    ServiceCatalogRecord, ServiceRecordRow, SupportDiagnostics, WorkspaceSnapshot,
};
use super::token_store;

pub const META_DEVICE_ID: &str = "device_id";
pub const META_API_BASE_URL: &str = "api_base_url";
pub const META_LAST_SYNCED_AT: &str = "last_synced_at";
pub const META_ACTIVE_ORG_ID: &str = "active_org_id";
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

    if let Some(parent) = dest.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .map_err(|err| format!("Failed creating backup directory: {err}"))?;
        }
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

    save_auth_token(&tx, token)?;

    if let Some(url) = input.api_base_url {
        let normalized = normalize_url(&url)?;
        set_meta(&tx, META_API_BASE_URL, &normalized)?;
    }

    match input.active_org_id {
        Some(org_id) if !org_id.trim().is_empty() => {
            set_meta(&tx, META_ACTIVE_ORG_ID, org_id.trim())?;
        }
        _ => {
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
            "SELECT pay.id, pay.service_record_id, pay.client_id, COALESCE(c.full_name, ''),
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
                    OR LOWER(COALESCE(sr.service_name, '')) LIKE ?2
                    OR LOWER(pay.method) LIKE ?2)
             ORDER BY pay.paid_at DESC",
        )
        .map_err(|err| format!("Failed preparing payments query: {err}"))?;

    let rows = stmt
        .query_map(params![cid, like], |row| {
            let is_vat_raw: Option<i64> = row.get(23)?;
            Ok(PaymentRow {
                id: row.get(0)?,
                service_record_id: row.get(1)?,
                client_id: row.get(2)?,
                client_name: row.get(3)?,
                service_name: row.get(4)?,
                amount_centavos: row.get(5)?,
                currency: row.get(6)?,
                method: row.get(7)?,
                status: row.get(8)?,
                payer_type: row.get(9)?,
                payer_name: row.get(10)?,
                provider_reference: row.get(11)?,
                provisional_receipt_no: row.get(12)?,
                official_receipt_no: row.get(13)?,
                paid_at: row.get(14)?,
                sync_state: row.get(15)?,
                updated_at: row.get(16)?,
                gross_fee_centavos: row.get(17)?,
                vat_exempt_centavos: row.get(18)?,
                discount_type: row.get(19)?,
                discount_amount_centavos: row.get(20)?,
                net_payable_centavos: row.get(21)?,
                osca_pwd_id: row.get(22)?,
                is_vat_exempt_applied: is_vat_raw.map(|v| v != 0),
                remaining_balance_centavos: row.get(24)?,
            })
        })
        .map_err(|err| format!("Failed querying payments: {err}"))?;

    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|err| format!("Failed reading payment row: {err}"))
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
        assert_eq!(schema_v, 2);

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
        assert_eq!(diag.schema_version, 2);
        assert!(!serialized.contains("super-secret-sanctum-token"));
        assert!(!serialized.contains("user:pass"));
        assert!(!serialized.contains("secret=xyz"));
        assert!(!serialized.contains("Sensitive User"));
        assert!(!serialized.contains("a@b.com"));

        clear_auth_session(&mut conn).expect("cleanup");
    }
}
