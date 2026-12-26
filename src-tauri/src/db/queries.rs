use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};
use uuid::Uuid;

use super::models::{AppBootstrapState, AuthSessionInput, EnqueueOutboxInput, OutboxItem};

pub const META_DEVICE_ID: &str = "device_id";
pub const META_API_BASE_URL: &str = "api_base_url";
pub const META_LAST_SYNCED_AT: &str = "last_synced_at";
pub const META_ACTIVE_ORG_ID: &str = "active_org_id";
pub const META_USER_PROFILE_JSON: &str = "user_profile_json";

/// Auth token key stored in `app_meta` behind dedicated helpers so Phase 2+
/// can swap the storage backend to an OS keychain without changing callers.
const META_AUTH_TOKEN: &str = "auth_token";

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

/// Encapsulated auth token persistence. Swap these three helpers for OS
/// keychain storage (e.g. `keyring`) in a later hardening phase.
fn save_auth_token(conn: &Connection, token: &str) -> Result<(), String> {
    set_meta(conn, META_AUTH_TOKEN, token)
}

fn has_auth_token(conn: &Connection) -> Result<bool, String> {
    Ok(get_meta(conn, META_AUTH_TOKEN)?
        .map(|value| !value.trim().is_empty())
        .unwrap_or(false))
}

fn clear_auth_token(conn: &Connection) -> Result<(), String> {
    delete_meta(conn, META_AUTH_TOKEN)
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

pub fn list_outbox_items(
    conn: &Connection,
    status_filter: Option<&str>,
) -> Result<Vec<OutboxItem>, String> {
    let clean_filter = status_filter
        .map(str::trim)
        .filter(|value| !value.is_empty() && *value != "all");

    let map_row = |row: &rusqlite::Row<'_>| {
        Ok(OutboxItem {
            id: row.get(0)?,
            idempotency_key: row.get(1)?,
            entity_type: row.get(2)?,
            entity_id: row.get(3)?,
            action: row.get(4)?,
            payload_json: row.get(5)?,
            status: row.get(6)?,
            retry_count: row.get(7)?,
            last_error: row.get(8)?,
            created_at: row.get(9)?,
            updated_at: row.get(10)?,
        })
    };

    if let Some(status) = clean_filter {
        let mut stmt = conn
            .prepare(
                "SELECT id, idempotency_key, entity_type, entity_id, action,
                        payload_json, status, retry_count, last_error, created_at, updated_at
                 FROM sync_outbox
                 WHERE status = ?1
                 ORDER BY created_at DESC",
            )
            .map_err(|err| format!("Failed preparing filtered outbox query: {err}"))?;

        let rows = stmt
            .query_map(params![status], map_row)
            .map_err(|err| format!("Failed querying filtered outbox items: {err}"))?;

        return rows
            .collect::<Result<Vec<_>, _>>()
            .map_err(|err| format!("Failed reading filtered outbox row: {err}"));
    }

    let mut stmt = conn
        .prepare(
            "SELECT id, idempotency_key, entity_type, entity_id, action,
                    payload_json, status, retry_count, last_error, created_at, updated_at
             FROM sync_outbox
             ORDER BY created_at DESC",
        )
        .map_err(|err| format!("Failed preparing outbox query: {err}"))?;

    let rows = stmt
        .query_map([], map_row)
        .map_err(|err| format!("Failed querying outbox items: {err}"))?;

    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|err| format!("Failed reading outbox row: {err}"))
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
            payload_json, status, retry_count, last_error, created_at, updated_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'pending', 0, NULL, ?7, ?7)",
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
        last_error: None,
        created_at: now.clone(),
        updated_at: now,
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
        assert_eq!(signed_in.device_id, initial.device_id);
        assert_eq!(signed_in.api_base_url, "https://demo.folix.ph");
        assert_eq!(signed_in.active_org_id.as_deref(), Some("org-1"));
        assert!(signed_in.user_profile_json.is_some());

        let signed_out = clear_auth_session(&mut conn).expect("clear session");
        assert!(!signed_out.has_session);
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
                action: "upsert".to_string(),
                payload_json: r#"{"fullName":"Maria Santos"}"#.to_string(),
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
}
