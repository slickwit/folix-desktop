use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension, Transaction};
use serde_json::Value;

use super::models::{BootstrapPayload, SyncOperationResult};

fn json_str(value: &Value, key: &str) -> Option<String> {
    value
        .get(key)
        .and_then(|v| v.as_str())
        .map(ToOwned::to_owned)
}

fn json_i64(value: &Value, key: &str) -> i64 {
    value.get(key).and_then(|v| v.as_i64()).unwrap_or(0)
}

fn json_f64_opt(value: &Value, key: &str) -> Option<f64> {
    value.get(key).and_then(|v| v.as_f64())
}

fn json_bool(value: &Value, key: &str, default: bool) -> bool {
    value.get(key).and_then(|v| v.as_bool()).unwrap_or(default)
}

fn json_serialized(value: &Value, key: &str, default: &str) -> String {
    value
        .get(key)
        .filter(|v| !v.is_null())
        .and_then(|v| serde_json::to_string(v).ok())
        .unwrap_or_else(|| default.to_string())
}

fn json_serialized_opt(value: &Value, key: &str) -> Option<String> {
    value
        .get(key)
        .filter(|v| !v.is_null())
        .and_then(|v| serde_json::to_string(v).ok())
}

fn upsert_org_tx(tx: &Transaction<'_>, org: &Value) -> Result<(), String> {
    let id = json_str(org, "id").ok_or_else(|| "Organization payload missing id.".to_string())?;
    let name =
        json_str(org, "name").ok_or_else(|| "Organization payload missing name.".to_string())?;
    let slogan = json_str(org, "slogan");
    let address = json_str(org, "address");
    let contact_email = json_str(org, "contact_email");
    let phone = json_str(org, "phone");
    let timezone = json_str(org, "timezone").unwrap_or_else(|| "Asia/Manila".to_string());
    let default_currency =
        json_str(org, "default_currency").unwrap_or_else(|| "PHP".to_string());
    let tax_status = json_str(org, "tax_status").unwrap_or_else(|| "non_vat".to_string());
    let terminology_json = json_serialized(org, "terminology", "{}");
    let enabled_modules_json = json_serialized(org, "enabled_modules", "[]");
    let payment_methods_json = json_serialized(org, "payment_methods", "{}");
    let updated_at = json_str(org, "updated_at").unwrap_or_else(|| Utc::now().to_rfc3339());

    tx.execute(
        "INSERT INTO organization_cache (
            id, name, slogan, address, contact_email, phone, timezone, default_currency,
            tax_status, terminology_json, enabled_modules_json, payment_methods_json, updated_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
         ON CONFLICT(id) DO UPDATE SET
            name = excluded.name,
            slogan = excluded.slogan,
            address = excluded.address,
            contact_email = excluded.contact_email,
            phone = excluded.phone,
            timezone = excluded.timezone,
            default_currency = excluded.default_currency,
            tax_status = excluded.tax_status,
            terminology_json = excluded.terminology_json,
            enabled_modules_json = excluded.enabled_modules_json,
            payment_methods_json = excluded.payment_methods_json,
            updated_at = excluded.updated_at",
        params![
            id,
            name,
            slogan,
            address,
            contact_email,
            phone,
            timezone,
            default_currency,
            tax_status,
            terminology_json,
            enabled_modules_json,
            payment_methods_json,
            updated_at
        ],
    )
    .map_err(|err| format!("Failed upserting organization_cache: {err}"))?;

    Ok(())
}

fn upsert_client_tx(tx: &Transaction<'_>, c: &Value, force_synced: bool) -> Result<(), String> {
    let id = json_str(c, "id").ok_or_else(|| "Client payload missing id.".to_string())?;
    let full_name = json_str(c, "full_name").unwrap_or_default();
    let phone = json_str(c, "phone");
    let email = json_str(c, "email");
    let pinned_alert = json_str(c, "pinned_alert");
    let metadata_json = json_serialized(c, "metadata", "{}");
    let updated_at = json_str(c, "updated_at").unwrap_or_else(|| Utc::now().to_rfc3339());

    let sql = if force_synced {
        "INSERT INTO clients_cache (
            id, full_name, phone, email, pinned_alert, metadata_json, sync_state, updated_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'synced', ?7)
         ON CONFLICT(id) DO UPDATE SET
            full_name = excluded.full_name,
            phone = excluded.phone,
            email = excluded.email,
            pinned_alert = excluded.pinned_alert,
            metadata_json = excluded.metadata_json,
            sync_state = 'synced',
            updated_at = excluded.updated_at"
    } else {
        "INSERT INTO clients_cache (
            id, full_name, phone, email, pinned_alert, metadata_json, sync_state, updated_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'synced', ?7)
         ON CONFLICT(id) DO UPDATE SET
            full_name = excluded.full_name,
            phone = excluded.phone,
            email = excluded.email,
            pinned_alert = excluded.pinned_alert,
            metadata_json = excluded.metadata_json,
            sync_state = 'synced',
            updated_at = excluded.updated_at
         WHERE clients_cache.sync_state != 'pending'"
    };

    tx.execute(
        sql,
        params![id, full_name, phone, email, pinned_alert, metadata_json, updated_at],
    )
    .map_err(|err| format!("Failed upserting clients_cache: {err}"))?;

    Ok(())
}

fn upsert_appointment_tx(
    tx: &Transaction<'_>,
    a: &Value,
    force_synced: bool,
) -> Result<(), String> {
    let id = json_str(a, "id").ok_or_else(|| "Appointment payload missing id.".to_string())?;
    let client_id = json_str(a, "client_id").unwrap_or_default();
    let client_name = json_str(a, "client_name").unwrap_or_default();
    let client_phone = json_str(a, "client_phone");
    let provider_id = json_str(a, "provider_id");
    let service_id = json_str(a, "service_id");
    let service_record_id = json_str(a, "service_record_id");
    let title = json_str(a, "title").unwrap_or_else(|| "Appointment".to_string());
    let scheduled_at = json_str(a, "scheduled_at").unwrap_or_else(|| Utc::now().to_rfc3339());
    let scheduled_end_at = json_str(a, "scheduled_end_at");
    let status = json_str(a, "status").unwrap_or_else(|| "scheduled".to_string());
    let appointment_type =
        json_str(a, "appointment_type").unwrap_or_else(|| "scheduled".to_string());
    let notes = json_str(a, "notes");
    let updated_at = json_str(a, "updated_at").unwrap_or_else(|| Utc::now().to_rfc3339());

    let sql = if force_synced {
        "INSERT INTO appointments_cache (
            id, client_id, client_name, client_phone, provider_id, service_id,
            service_record_id, title, scheduled_at, scheduled_end_at, status,
            appointment_type, notes, sync_state, updated_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, 'synced', ?14)
         ON CONFLICT(id) DO UPDATE SET
            client_id = excluded.client_id,
            client_name = excluded.client_name,
            client_phone = excluded.client_phone,
            provider_id = excluded.provider_id,
            service_id = excluded.service_id,
            service_record_id = excluded.service_record_id,
            title = excluded.title,
            scheduled_at = excluded.scheduled_at,
            scheduled_end_at = excluded.scheduled_end_at,
            status = excluded.status,
            appointment_type = excluded.appointment_type,
            notes = excluded.notes,
            sync_state = 'synced',
            updated_at = excluded.updated_at"
    } else {
        "INSERT INTO appointments_cache (
            id, client_id, client_name, client_phone, provider_id, service_id,
            service_record_id, title, scheduled_at, scheduled_end_at, status,
            appointment_type, notes, sync_state, updated_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, 'synced', ?14)
         ON CONFLICT(id) DO UPDATE SET
            client_id = excluded.client_id,
            client_name = excluded.client_name,
            client_phone = excluded.client_phone,
            provider_id = excluded.provider_id,
            service_id = excluded.service_id,
            service_record_id = excluded.service_record_id,
            title = excluded.title,
            scheduled_at = excluded.scheduled_at,
            scheduled_end_at = excluded.scheduled_end_at,
            status = excluded.status,
            appointment_type = excluded.appointment_type,
            notes = excluded.notes,
            sync_state = 'synced',
            updated_at = excluded.updated_at
         WHERE appointments_cache.sync_state != 'pending'"
    };

    tx.execute(
        sql,
        params![
            id,
            client_id,
            client_name,
            client_phone,
            provider_id,
            service_id,
            service_record_id,
            title,
            scheduled_at,
            scheduled_end_at,
            status,
            appointment_type,
            notes,
            updated_at
        ],
    )
    .map_err(|err| format!("Failed upserting appointments_cache: {err}"))?;

    Ok(())
}

fn upsert_service_record_tx(
    tx: &Transaction<'_>,
    r: &Value,
    force_synced: bool,
) -> Result<(), String> {
    let id = json_str(r, "id").ok_or_else(|| "Service record payload missing id.".to_string())?;
    let client_id = json_str(r, "client_id").unwrap_or_default();
    let appointment_id = json_str(r, "appointment_id");
    let provider_id = json_str(r, "provider_id");
    let service_id = json_str(r, "service_id");
    let service_name = json_str(r, "service_name").unwrap_or_default();
    let gross_fee_centavos = json_i64(r, "gross_fee_centavos");
    let vat_exempt_centavos = json_i64(r, "vat_exempt_centavos");
    let discount_type = json_str(r, "discount_type").unwrap_or_else(|| "none".to_string());
    let discount_value = json_f64_opt(r, "discount_value");
    let discount_amount_centavos = json_i64(r, "discount_amount_centavos");
    let net_payable_centavos = json_i64(r, "net_payable_centavos");
    let is_vat_exempt_applied = if json_bool(r, "is_vat_exempt_applied", false) {
        1
    } else {
        0
    };
    let osca_pwd_id = json_str(r, "osca_pwd_id");
    let discount_reason = json_str(r, "discount_reason");
    let summary = json_str(r, "summary");
    let notes = json_str(r, "notes");
    let dental_data_json = json_serialized_opt(r, "dental_data");
    let recorded_at = json_str(r, "recorded_at").unwrap_or_else(|| Utc::now().to_rfc3339());
    let updated_at = json_str(r, "updated_at").unwrap_or_else(|| Utc::now().to_rfc3339());

    let sql = if force_synced {
        "INSERT INTO service_records_cache (
            id, client_id, appointment_id, provider_id, service_id, service_name,
            gross_fee_centavos, vat_exempt_centavos, discount_type, discount_value,
            discount_amount_centavos, net_payable_centavos, is_vat_exempt_applied,
            osca_pwd_id, discount_reason, summary, notes, dental_data_json,
            recorded_at, sync_state, updated_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, 'synced', ?20)
         ON CONFLICT(id) DO UPDATE SET
            client_id = excluded.client_id,
            appointment_id = COALESCE(excluded.appointment_id, service_records_cache.appointment_id),
            provider_id = excluded.provider_id,
            service_id = excluded.service_id,
            service_name = excluded.service_name,
            gross_fee_centavos = excluded.gross_fee_centavos,
            vat_exempt_centavos = excluded.vat_exempt_centavos,
            discount_type = excluded.discount_type,
            discount_value = excluded.discount_value,
            discount_amount_centavos = excluded.discount_amount_centavos,
            net_payable_centavos = excluded.net_payable_centavos,
            is_vat_exempt_applied = excluded.is_vat_exempt_applied,
            osca_pwd_id = excluded.osca_pwd_id,
            discount_reason = excluded.discount_reason,
            summary = excluded.summary,
            notes = excluded.notes,
            dental_data_json = excluded.dental_data_json,
            recorded_at = excluded.recorded_at,
            sync_state = 'synced',
            updated_at = excluded.updated_at"
    } else {
        "INSERT INTO service_records_cache (
            id, client_id, appointment_id, provider_id, service_id, service_name,
            gross_fee_centavos, vat_exempt_centavos, discount_type, discount_value,
            discount_amount_centavos, net_payable_centavos, is_vat_exempt_applied,
            osca_pwd_id, discount_reason, summary, notes, dental_data_json,
            recorded_at, sync_state, updated_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, 'synced', ?20)
         ON CONFLICT(id) DO UPDATE SET
            client_id = excluded.client_id,
            appointment_id = COALESCE(excluded.appointment_id, service_records_cache.appointment_id),
            provider_id = excluded.provider_id,
            service_id = excluded.service_id,
            service_name = excluded.service_name,
            gross_fee_centavos = excluded.gross_fee_centavos,
            vat_exempt_centavos = excluded.vat_exempt_centavos,
            discount_type = excluded.discount_type,
            discount_value = excluded.discount_value,
            discount_amount_centavos = excluded.discount_amount_centavos,
            net_payable_centavos = excluded.net_payable_centavos,
            is_vat_exempt_applied = excluded.is_vat_exempt_applied,
            osca_pwd_id = excluded.osca_pwd_id,
            discount_reason = excluded.discount_reason,
            summary = excluded.summary,
            notes = excluded.notes,
            dental_data_json = excluded.dental_data_json,
            recorded_at = excluded.recorded_at,
            sync_state = 'synced',
            updated_at = excluded.updated_at
         WHERE service_records_cache.sync_state != 'pending'"
    };

    tx.execute(
        sql,
        params![
            id,
            client_id,
            appointment_id,
            provider_id,
            service_id,
            service_name,
            gross_fee_centavos,
            vat_exempt_centavos,
            discount_type,
            discount_value,
            discount_amount_centavos,
            net_payable_centavos,
            is_vat_exempt_applied,
            osca_pwd_id,
            discount_reason,
            summary,
            notes,
            dental_data_json,
            recorded_at,
            updated_at
        ],
    )
    .map_err(|err| format!("Failed upserting service_records_cache: {err}"))?;

    Ok(())
}

fn upsert_payment_tx(tx: &Transaction<'_>, p: &Value, force_synced: bool) -> Result<(), String> {
    let id = json_str(p, "id").ok_or_else(|| "Payment payload missing id.".to_string())?;
    let service_record_id = json_str(p, "service_record_id").unwrap_or_default();
    let client_id = json_str(p, "client_id").unwrap_or_default();
    let amount_centavos = json_i64(p, "amount_centavos");
    let currency = json_str(p, "currency").unwrap_or_else(|| "PHP".to_string());
    let method = json_str(p, "method").unwrap_or_else(|| "cash".to_string());
    let status = json_str(p, "status").unwrap_or_else(|| "confirmed".to_string());
    let payer_type = json_str(p, "payer_type").unwrap_or_else(|| "client".to_string());
    let payer_name = json_str(p, "payer_name");
    let provider_reference = json_str(p, "provider_reference");
    let provisional_receipt_no = json_str(p, "provisional_receipt_no");
    let official_receipt_no = json_str(p, "official_receipt_no");
    let paid_at = json_str(p, "paid_at")
        .or_else(|| json_str(p, "updated_at"))
        .unwrap_or_else(|| Utc::now().to_rfc3339());
    let updated_at = json_str(p, "updated_at").unwrap_or_else(|| Utc::now().to_rfc3339());

    let sql = if force_synced {
        "INSERT INTO payments_cache (
            id, service_record_id, client_id, amount_centavos, currency, method,
            status, payer_type, payer_name, provider_reference, provisional_receipt_no,
            official_receipt_no, paid_at, sync_state, updated_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, 'synced', ?14)
         ON CONFLICT(id) DO UPDATE SET
            service_record_id = excluded.service_record_id,
            client_id = excluded.client_id,
            amount_centavos = excluded.amount_centavos,
            currency = excluded.currency,
            method = excluded.method,
            status = excluded.status,
            payer_type = excluded.payer_type,
            payer_name = excluded.payer_name,
            provider_reference = excluded.provider_reference,
            provisional_receipt_no = COALESCE(excluded.provisional_receipt_no, payments_cache.provisional_receipt_no),
            official_receipt_no = excluded.official_receipt_no,
            paid_at = excluded.paid_at,
            sync_state = 'synced',
            updated_at = excluded.updated_at"
    } else {
        "INSERT INTO payments_cache (
            id, service_record_id, client_id, amount_centavos, currency, method,
            status, payer_type, payer_name, provider_reference, provisional_receipt_no,
            official_receipt_no, paid_at, sync_state, updated_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, 'synced', ?14)
         ON CONFLICT(id) DO UPDATE SET
            service_record_id = excluded.service_record_id,
            client_id = excluded.client_id,
            amount_centavos = excluded.amount_centavos,
            currency = excluded.currency,
            method = excluded.method,
            status = excluded.status,
            payer_type = excluded.payer_type,
            payer_name = excluded.payer_name,
            provider_reference = excluded.provider_reference,
            provisional_receipt_no = COALESCE(excluded.provisional_receipt_no, payments_cache.provisional_receipt_no),
            official_receipt_no = excluded.official_receipt_no,
            paid_at = excluded.paid_at,
            sync_state = 'synced',
            updated_at = excluded.updated_at
         WHERE payments_cache.sync_state != 'pending'"
    };

    tx.execute(
        sql,
        params![
            id,
            service_record_id,
            client_id,
            amount_centavos,
            currency,
            method,
            status,
            payer_type,
            payer_name,
            provider_reference,
            provisional_receipt_no,
            official_receipt_no,
            paid_at,
            updated_at
        ],
    )
    .map_err(|err| format!("Failed upserting payments_cache: {err}"))?;

    Ok(())
}

pub fn apply_bootstrap_payload(
    conn: &mut Connection,
    payload: BootstrapPayload,
) -> Result<(), String> {
    let tx = conn
        .transaction()
        .map_err(|err| format!("Failed starting bootstrap transaction: {err}"))?;

    if let Some(org) = &payload.organization {
        if !org.is_null() {
            upsert_org_tx(&tx, org)?;
        }
    }

    for p in &payload.providers {
        let id = match json_str(p, "id") {
            Some(v) => v,
            None => continue,
        };
        let name = json_str(p, "name").unwrap_or_default();
        let role = json_str(p, "role");
        let is_active = if json_bool(p, "is_active", true) {
            1
        } else {
            0
        };
        let updated_at = json_str(p, "updated_at").unwrap_or_else(|| Utc::now().to_rfc3339());

        tx.execute(
            "INSERT INTO providers_cache (id, name, role, is_active, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(id) DO UPDATE SET
                name = excluded.name,
                role = excluded.role,
                is_active = excluded.is_active,
                updated_at = excluded.updated_at",
            params![id, name, role, is_active, updated_at],
        )
        .map_err(|err| format!("Failed upserting providers_cache: {err}"))?;
    }

    for s in &payload.services {
        let id = match json_str(s, "id") {
            Some(v) => v,
            None => continue,
        };
        let name = json_str(s, "name").unwrap_or_default();
        let category = json_str(s, "category");
        let default_fee_centavos = json_i64(s, "default_fee_centavos");
        let default_summary = json_str(s, "default_summary");
        let default_notes = json_str(s, "default_notes");
        let default_followup_days = s.get("default_followup_days").and_then(|v| v.as_i64());
        let is_active = if json_bool(s, "is_active", true) {
            1
        } else {
            0
        };
        let updated_at = json_str(s, "updated_at").unwrap_or_else(|| Utc::now().to_rfc3339());

        tx.execute(
            "INSERT INTO services_cache (
                id, name, category, default_fee_centavos, default_summary,
                default_notes, default_followup_days, is_active, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT(id) DO UPDATE SET
                name = excluded.name,
                category = excluded.category,
                default_fee_centavos = excluded.default_fee_centavos,
                default_summary = excluded.default_summary,
                default_notes = excluded.default_notes,
                default_followup_days = excluded.default_followup_days,
                is_active = excluded.is_active,
                updated_at = excluded.updated_at",
            params![
                id,
                name,
                category,
                default_fee_centavos,
                default_summary,
                default_notes,
                default_followup_days,
                is_active,
                updated_at
            ],
        )
        .map_err(|err| format!("Failed upserting services_cache: {err}"))?;
    }

    for c in &payload.clients {
        upsert_client_tx(&tx, c, false)?;
    }

    for a in &payload.appointments {
        upsert_appointment_tx(&tx, a, false)?;
    }

    for r in &payload.service_records {
        upsert_service_record_tx(&tx, r, false)?;
    }

    for p in &payload.payments {
        upsert_payment_tx(&tx, p, false)?;
    }

    for id in &payload.deleted_ids.providers {
        tx.execute("DELETE FROM providers_cache WHERE id = ?1", params![id])
            .map_err(|err| format!("Failed deleting provider {id}: {err}"))?;
    }
    for id in &payload.deleted_ids.services {
        tx.execute("DELETE FROM services_cache WHERE id = ?1", params![id])
            .map_err(|err| format!("Failed deleting service {id}: {err}"))?;
    }
    for id in &payload.deleted_ids.clients {
        tx.execute(
            "DELETE FROM clients_cache WHERE id = ?1 AND sync_state != 'pending'",
            params![id],
        )
        .map_err(|err| format!("Failed deleting client {id}: {err}"))?;
    }
    for id in &payload.deleted_ids.appointments {
        tx.execute(
            "DELETE FROM appointments_cache WHERE id = ?1 AND sync_state != 'pending'",
            params![id],
        )
        .map_err(|err| format!("Failed deleting appointment {id}: {err}"))?;
    }
    for id in &payload.deleted_ids.service_records {
        tx.execute(
            "DELETE FROM service_records_cache WHERE id = ?1 AND sync_state != 'pending'",
            params![id],
        )
        .map_err(|err| format!("Failed deleting service_record {id}: {err}"))?;
    }
    for id in &payload.deleted_ids.payments {
        tx.execute(
            "DELETE FROM payments_cache WHERE id = ?1 AND sync_state != 'pending'",
            params![id],
        )
        .map_err(|err| format!("Failed deleting payment {id}: {err}"))?;
    }

    tx.execute(
        "INSERT INTO app_meta (key, value) VALUES ('last_synced_at', ?1)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![payload.server_time],
    )
    .map_err(|err| format!("Failed storing last_synced_at: {err}"))?;

    tx.commit()
        .map_err(|err| format!("Failed committing bootstrap transaction: {err}"))?;

    Ok(())
}

fn cascade_id_remap_tx(
    tx: &Transaction<'_>,
    entity_type: &str,
    local_id: &str,
    server_id: &str,
) -> Result<(), String> {
    if local_id == server_id {
        return Ok(());
    }

    match entity_type {
        "client" => {
            tx.execute(
                "UPDATE clients_cache SET id = ?1 WHERE id = ?2",
                params![server_id, local_id],
            )
            .map_err(|err| format!("Failed remapping client PK: {err}"))?;
            tx.execute(
                "UPDATE appointments_cache SET client_id = ?1 WHERE client_id = ?2",
                params![server_id, local_id],
            )
            .map_err(|err| format!("Failed remapping appointments client_id: {err}"))?;
            tx.execute(
                "UPDATE service_records_cache SET client_id = ?1 WHERE client_id = ?2",
                params![server_id, local_id],
            )
            .map_err(|err| format!("Failed remapping service_records client_id: {err}"))?;
            tx.execute(
                "UPDATE payments_cache SET client_id = ?1 WHERE client_id = ?2",
                params![server_id, local_id],
            )
            .map_err(|err| format!("Failed remapping payments client_id: {err}"))?;
        }
        "appointment" => {
            tx.execute(
                "UPDATE appointments_cache SET id = ?1 WHERE id = ?2",
                params![server_id, local_id],
            )
            .map_err(|err| format!("Failed remapping appointment PK: {err}"))?;
            tx.execute(
                "UPDATE service_records_cache SET appointment_id = ?1 WHERE appointment_id = ?2",
                params![server_id, local_id],
            )
            .map_err(|err| format!("Failed remapping service_records appointment_id: {err}"))?;
        }
        "service_record" => {
            tx.execute(
                "UPDATE service_records_cache SET id = ?1 WHERE id = ?2",
                params![server_id, local_id],
            )
            .map_err(|err| format!("Failed remapping service_record PK: {err}"))?;
            tx.execute(
                "UPDATE appointments_cache SET service_record_id = ?1 WHERE service_record_id = ?2",
                params![server_id, local_id],
            )
            .map_err(|err| format!("Failed remapping appointments service_record_id: {err}"))?;
            tx.execute(
                "UPDATE payments_cache SET service_record_id = ?1 WHERE service_record_id = ?2",
                params![server_id, local_id],
            )
            .map_err(|err| format!("Failed remapping payments service_record_id: {err}"))?;
        }
        "payment" => {
            tx.execute(
                "UPDATE payments_cache SET id = ?1 WHERE id = ?2",
                params![server_id, local_id],
            )
            .map_err(|err| format!("Failed remapping payment PK: {err}"))?;
        }
        _ => {}
    }

    // Rewrite remaining pending/failed outbox entries referencing local_id.
    let mut stmt = tx
        .prepare(
            "SELECT id, entity_type, entity_id, payload_json
             FROM sync_outbox
             WHERE status IN ('pending', 'failed')",
        )
        .map_err(|err| format!("Failed preparing outbox remap scan: {err}"))?;

    let rows: Vec<(String, String, String, String)> = stmt
        .query_map([], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
        })
        .map_err(|err| format!("Failed querying outbox for remap: {err}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|err| format!("Failed reading outbox row for remap: {err}"))?;

    drop(stmt);

    let fk_field = match entity_type {
        "client" => Some("client_id"),
        "appointment" => Some("appointment_id"),
        "service_record" => Some("service_record_id"),
        _ => None,
    };

    for (row_id, row_entity_type, row_entity_id, row_payload_json) in rows {
        let mut new_entity_id = row_entity_id.clone();
        let mut changed = false;

        if row_entity_type == entity_type && row_entity_id == local_id {
            new_entity_id = server_id.to_string();
            changed = true;
        }

        let mut new_payload_json = row_payload_json.clone();
        if let Some(field) = fk_field {
            if let Ok(mut parsed) = serde_json::from_str::<Value>(&row_payload_json) {
                if let Some(obj) = parsed.as_object_mut() {
                    if obj.get(field).and_then(|v| v.as_str()) == Some(local_id) {
                        obj.insert(field.to_string(), Value::String(server_id.to_string()));
                        if let Ok(updated_json) = serde_json::to_string(&parsed) {
                            new_payload_json = updated_json;
                            changed = true;
                        }
                    }
                }
            }
        }

        if changed {
            tx.execute(
                "UPDATE sync_outbox SET entity_id = ?1, payload_json = ?2 WHERE id = ?3",
                params![new_entity_id, new_payload_json, row_id],
            )
            .map_err(|err| format!("Failed updating remapped outbox row {row_id}: {err}"))?;
        }
    }

    Ok(())
}

pub fn apply_sync_results(
    conn: &mut Connection,
    results: Vec<SyncOperationResult>,
    server_time: Option<String>,
) -> Result<(), String> {
    let now = Utc::now().to_rfc3339();
    let tx = conn
        .transaction()
        .map_err(|err| format!("Failed starting apply_sync_results transaction: {err}"))?;

    for result in results {
        match result.status.as_str() {
            "applied" => {
                tx.execute(
                    "DELETE FROM sync_outbox WHERE idempotency_key = ?1",
                    params![result.idempotency_key],
                )
                .map_err(|err| format!("Failed removing synced outbox item: {err}"))?;

                if let Some(server_id) = result.server_id.as_deref() {
                    if !server_id.is_empty() && result.local_id != server_id {
                        cascade_id_remap_tx(&tx, &result.entity_type, &result.local_id, server_id)?;
                    }
                }

                if let Some(record) = &result.record {
                    if !record.is_null() {
                        match result.entity_type.as_str() {
                            "client" => upsert_client_tx(&tx, record, true)?,
                            "appointment" => upsert_appointment_tx(&tx, record, true)?,
                            "service_record" => upsert_service_record_tx(&tx, record, true)?,
                            "payment" => upsert_payment_tx(&tx, record, true)?,
                            _ => {}
                        }
                    }
                }
            }
            "conflict" => {
                let conflict_payload_json = result
                    .record
                    .as_ref()
                    .filter(|v| !v.is_null())
                    .and_then(|v| serde_json::to_string(v).ok());

                tx.execute(
                    "UPDATE sync_outbox
                     SET status = 'conflict',
                         error_code = ?1,
                         last_error = ?2,
                         conflict_payload_json = ?3,
                         updated_at = ?4
                     WHERE idempotency_key = ?5",
                    params![
                        result.error_code,
                        result.message,
                        conflict_payload_json,
                        now,
                        result.idempotency_key
                    ],
                )
                .map_err(|err| format!("Failed marking outbox conflict: {err}"))?;

                mark_entity_sync_state_tx(&tx, &result.entity_type, &result.local_id, "conflict")?;
            }
            _ => {
                tx.execute(
                    "UPDATE sync_outbox
                     SET status = 'failed',
                         retry_count = retry_count + 1,
                         error_code = ?1,
                         last_error = ?2,
                         updated_at = ?3
                     WHERE idempotency_key = ?4",
                    params![
                        result.error_code,
                        result.message,
                        now,
                        result.idempotency_key
                    ],
                )
                .map_err(|err| format!("Failed marking outbox rejection: {err}"))?;
            }
        }
    }

    if let Some(ts) = server_time {
        if !ts.trim().is_empty() {
            tx.execute(
                "INSERT INTO app_meta (key, value) VALUES ('last_synced_at', ?1)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![ts],
            )
            .map_err(|err| format!("Failed updating last_synced_at: {err}"))?;
        }
    }

    tx.commit()
        .map_err(|err| format!("Failed committing apply_sync_results transaction: {err}"))?;

    Ok(())
}

fn mark_entity_sync_state_tx(
    tx: &Transaction<'_>,
    entity_type: &str,
    entity_id: &str,
    sync_state: &str,
) -> Result<(), String> {
    let table = match entity_type {
        "client" => "clients_cache",
        "appointment" => "appointments_cache",
        "service_record" => "service_records_cache",
        "payment" => "payments_cache",
        _ => return Ok(()),
    };

    let sql = format!("UPDATE {table} SET sync_state = ?1 WHERE id = ?2");
    tx.execute(&sql, params![sync_state, entity_id])
        .map_err(|err| format!("Failed updating {table} sync_state: {err}"))?;

    Ok(())
}

pub fn mark_outbox_items_failed(
    conn: &mut Connection,
    idempotency_keys: Vec<String>,
    error_message: String,
) -> Result<(), String> {
    let now = Utc::now().to_rfc3339();
    let tx = conn
        .transaction()
        .map_err(|err| format!("Failed starting mark_outbox_items_failed transaction: {err}"))?;

    for key in idempotency_keys {
        tx.execute(
            "UPDATE sync_outbox
             SET status = 'failed',
                 retry_count = retry_count + 1,
                 error_code = 'network_error',
                 last_error = ?1,
                 updated_at = ?2
             WHERE idempotency_key = ?3",
            params![error_message, now, key],
        )
        .map_err(|err| format!("Failed updating outbox retry error: {err}"))?;
    }

    tx.commit()
        .map_err(|err| format!("Failed committing mark_outbox_items_failed: {err}"))?;

    Ok(())
}

pub fn retry_outbox_item(conn: &Connection, outbox_id: &str) -> Result<(), String> {
    let now = Utc::now().to_rfc3339();
    conn.execute(
        "UPDATE sync_outbox
         SET status = 'pending',
             error_code = NULL,
             last_error = NULL,
             updated_at = ?1
         WHERE id = ?2 AND status = 'failed'",
        params![now, outbox_id],
    )
    .map_err(|err| format!("Failed resetting outbox item to pending: {err}"))?;
    Ok(())
}

pub fn retry_all_failed_outbox(conn: &Connection) -> Result<usize, String> {
    let now = Utc::now().to_rfc3339();
    conn.execute(
        "UPDATE sync_outbox
         SET status = 'pending',
             error_code = NULL,
             last_error = NULL,
             updated_at = ?1
         WHERE status = 'failed'",
        params![now],
    )
    .map_err(|err| format!("Failed resetting failed outbox items: {err}"))
}

pub fn discard_conflict_item(conn: &mut Connection, outbox_id: &str) -> Result<(), String> {
    let tx = conn
        .transaction()
        .map_err(|err| format!("Failed starting discard_conflict_item transaction: {err}"))?;

    let row: Option<(String, String, String, Option<String>)> = tx
        .query_row(
            "SELECT entity_type, entity_id, action, conflict_payload_json
             FROM sync_outbox
             WHERE id = ?1 AND status = 'conflict'",
            params![outbox_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()
        .map_err(|err| format!("Failed loading conflict outbox row: {err}"))?;

    let (entity_type, entity_id, action, conflict_payload_json) =
        row.ok_or_else(|| "Conflict item not found.".to_string())?;

    if action == "create" {
        match entity_type.as_str() {
            "payment" => {
                tx.execute("DELETE FROM payments_cache WHERE id = ?1", params![entity_id])
                    .map_err(|err| format!("Failed deleting conflicted payment: {err}"))?;
            }
            "service_record" => {
                tx.execute(
                    "DELETE FROM service_records_cache WHERE id = ?1",
                    params![entity_id],
                )
                .map_err(|err| format!("Failed deleting conflicted service record: {err}"))?;
            }
            "appointment" => {
                tx.execute(
                    "DELETE FROM appointments_cache WHERE id = ?1",
                    params![entity_id],
                )
                .map_err(|err| format!("Failed deleting conflicted appointment: {err}"))?;
            }
            "client" => {
                tx.execute("DELETE FROM clients_cache WHERE id = ?1", params![entity_id])
                    .map_err(|err| format!("Failed deleting conflicted client: {err}"))?;
            }
            _ => {}
        }
    } else {
        mark_entity_sync_state_tx(&tx, &entity_type, &entity_id, "synced")?;
    }

    if let Some(payload_str) = conflict_payload_json {
        if let Ok(parsed) = serde_json::from_str::<Value>(&payload_str) {
            if let Some(sr) = parsed.get("service_record").filter(|v| v.is_object()) {
                upsert_service_record_tx(&tx, sr, true)?;
            }
        }
    }

    tx.execute("DELETE FROM sync_outbox WHERE id = ?1", params![outbox_id])
        .map_err(|err| format!("Failed removing conflict outbox entry: {err}"))?;

    tx.commit()
        .map_err(|err| format!("Failed committing discard_conflict_item: {err}"))?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::migrations::run_migrations;
    use crate::db::models::{
        CreateAppointmentInput, CreateClientInput, CreatePaymentInput, CreateServiceRecordInput,
    };
    use crate::db::mutations::{
        create_appointment_local, create_client_local, create_payment_local,
        create_service_record_local,
    };
    use crate::db::queries::{ensure_initial_meta, list_outbox_items, list_pending_outbox_chronological};
    use serde_json::json;

    fn setup_db() -> Connection {
        let mut conn = Connection::open_in_memory().expect("open in-memory db");
        run_migrations(&mut conn).expect("run migrations");
        ensure_initial_meta(&conn).expect("seed meta");
        conn
    }

    #[test]
    fn atomic_local_write_creates_cache_and_outbox_row() {
        let mut conn = setup_db();
        let client = create_client_local(
            &mut conn,
            CreateClientInput {
                full_name: "Ana Reyes".to_string(),
                phone: Some("09171234567".to_string()),
                email: None,
                pinned_alert: Some("Allergic to latex".to_string()),
                metadata_json: None,
            },
        )
        .expect("create client");

        assert_eq!(client.sync_state, "pending");
        let outbox = list_outbox_items(&conn, Some("pending")).expect("list outbox");
        assert_eq!(outbox.len(), 1);
        assert_eq!(outbox[0].entity_type, "client");
        assert_eq!(outbox[0].entity_id, client.id);
        assert_eq!(outbox[0].action, "create");
    }

    #[test]
    fn cascading_local_to_server_id_reconciliation_updates_children_and_outbox() {
        let mut conn = setup_db();

        let client = create_client_local(
            &mut conn,
            CreateClientInput {
                full_name: "Lola Nena".to_string(),
                phone: Some("09170001111".to_string()),
                email: None,
                pinned_alert: None,
                metadata_json: None,
            },
        )
        .expect("create client");

        let appt = create_appointment_local(
            &mut conn,
            CreateAppointmentInput {
                client_id: client.id.clone(),
                client_name: None,
                client_phone: None,
                provider_id: None,
                service_id: None,
                title: "Extraction".to_string(),
                scheduled_at: "2026-12-27T08:00:00Z".to_string(),
                scheduled_end_at: None,
                appointment_type: "walk_in".to_string(),
                notes: None,
            },
        )
        .expect("create appointment");

        let record = create_service_record_local(
            &mut conn,
            CreateServiceRecordInput {
                client_id: client.id.clone(),
                appointment_id: Some(appt.id.clone()),
                provider_id: None,
                service_id: None,
                service_name: "Extraction".to_string(),
                gross_fee_centavos: 112000,
                vat_exempt_centavos: 12000,
                discount_type: "senior_citizen".to_string(),
                discount_value: Some(20.0),
                discount_amount_centavos: 20000,
                net_payable_centavos: 80000,
                is_vat_exempt_applied: true,
                osca_pwd_id: Some("OSCA-42".to_string()),
                discount_reason: None,
                summary: Some("Done".to_string()),
                notes: None,
                dental_data_json: None,
                recorded_at: None,
            },
        )
        .expect("create record");

        let payment = create_payment_local(
            &mut conn,
            CreatePaymentInput {
                client_id: client.id.clone(),
                service_record_id: Some(record.id.clone()),
                amount_centavos: 80000,
                method: "cash".to_string(),
                payer_type: None,
                payer_name: None,
                provider_reference: None,
                paid_at: None,
            },
        )
        .expect("create payment");

        assert!(payment
            .provisional_receipt_no
            .as_deref()
            .unwrap_or("")
            .starts_with("PROV-"));

        let pending = list_pending_outbox_chronological(&conn).expect("pending list");
        assert_eq!(pending.len(), 4);

        let srv_client = "01j00000000000000000client".to_string();
        let srv_appt = "01j0000000000000000000appt".to_string();
        let srv_record = "01j00000000000000000record".to_string();
        let srv_payment = "01j0000000000000000payment".to_string();

        // First apply just the client to confirm pending child outbox payloads get rewritten.
        apply_sync_results(
            &mut conn,
            vec![SyncOperationResult {
                idempotency_key: pending[0].idempotency_key.clone(),
                entity_type: "client".to_string(),
                local_id: client.id.clone(),
                server_id: Some(srv_client.clone()),
                status: "applied".to_string(),
                replayed: false,
                record: Some(json!({
                    "id": srv_client,
                    "full_name": "Lola Nena",
                    "phone": "09170001111",
                    "metadata": {},
                    "updated_at": "2026-12-27T08:05:00Z"
                })),
                error_code: None,
                message: None,
            }],
            Some("2026-12-27T08:05:00Z".to_string()),
        )
        .expect("reconcile client");

        let remaining = list_pending_outbox_chronological(&conn).expect("remaining outbox");
        assert_eq!(remaining.len(), 3);
        let appt_payload: Value =
            serde_json::from_str(&remaining[0].payload_json).expect("parse appt payload");
        assert_eq!(
            appt_payload.get("client_id").and_then(|v| v.as_str()),
            Some(srv_client.as_str())
        );

        // Now apply appointment, service_record, and payment.
        apply_sync_results(
            &mut conn,
            vec![
                SyncOperationResult {
                    idempotency_key: remaining[0].idempotency_key.clone(),
                    entity_type: "appointment".to_string(),
                    local_id: appt.id.clone(),
                    server_id: Some(srv_appt.clone()),
                    status: "applied".to_string(),
                    replayed: false,
                    record: Some(json!({
                        "id": srv_appt,
                        "client_id": srv_client,
                        "client_name": "Lola Nena",
                        "title": "Extraction",
                        "scheduled_at": "2026-12-27T08:00:00Z",
                        "status": "scheduled",
                        "appointment_type": "walk_in",
                        "updated_at": "2026-12-27T08:05:01Z"
                    })),
                    error_code: None,
                    message: None,
                },
                SyncOperationResult {
                    idempotency_key: remaining[1].idempotency_key.clone(),
                    entity_type: "service_record".to_string(),
                    local_id: record.id.clone(),
                    server_id: Some(srv_record.clone()),
                    status: "applied".to_string(),
                    replayed: false,
                    record: Some(json!({
                        "id": srv_record,
                        "client_id": srv_client,
                        "appointment_id": srv_appt,
                        "service_name": "Extraction",
                        "gross_fee_centavos": 112000,
                        "vat_exempt_centavos": 12000,
                        "discount_type": "senior_citizen",
                        "discount_value": 20.0,
                        "discount_amount_centavos": 20000,
                        "net_payable_centavos": 80000,
                        "is_vat_exempt_applied": true,
                        "osca_pwd_id": "OSCA-42",
                        "recorded_at": "2026-12-27T08:02:00Z",
                        "updated_at": "2026-12-27T08:05:02Z"
                    })),
                    error_code: None,
                    message: None,
                },
                SyncOperationResult {
                    idempotency_key: remaining[2].idempotency_key.clone(),
                    entity_type: "payment".to_string(),
                    local_id: payment.id.clone(),
                    server_id: Some(srv_payment.clone()),
                    status: "applied".to_string(),
                    replayed: false,
                    record: Some(json!({
                        "id": srv_payment,
                        "client_id": srv_client,
                        "service_record_id": srv_record,
                        "amount_centavos": 80000,
                        "currency": "PHP",
                        "method": "cash",
                        "status": "confirmed",
                        "provisional_receipt_no": payment.provisional_receipt_no,
                        "official_receipt_no": "AR-20261227-ABCDEF",
                        "paid_at": "2026-12-27T08:03:00Z",
                        "updated_at": "2026-12-27T08:05:03Z"
                    })),
                    error_code: None,
                    message: None,
                },
            ],
            Some("2026-12-27T08:05:03Z".to_string()),
        )
        .expect("reconcile children");

        assert!(list_pending_outbox_chronological(&conn)
            .expect("empty pending")
            .is_empty());

        let official: Option<String> = conn
            .query_row(
                "SELECT official_receipt_no FROM payments_cache WHERE id = ?1 AND service_record_id = ?2 AND client_id = ?3",
                params![srv_payment, srv_record, srv_client],
                |r| r.get(0),
            )
            .expect("query reconciled payment");
        assert_eq!(official.as_deref(), Some("AR-20261227-ABCDEF"));
    }

    #[test]
    fn local_overpayment_guardrail_rejects_excess_and_conflict_discards_cleanly() {
        let mut conn = setup_db();
        let client = create_client_local(
            &mut conn,
            CreateClientInput {
                full_name: "Jose Rizal".to_string(),
                phone: None,
                email: None,
                pinned_alert: None,
                metadata_json: None,
            },
        )
        .expect("create client");

        let record = create_service_record_local(
            &mut conn,
            CreateServiceRecordInput {
                client_id: client.id.clone(),
                appointment_id: None,
                provider_id: None,
                service_id: None,
                service_name: "Cleaning".to_string(),
                gross_fee_centavos: 100000,
                vat_exempt_centavos: 0,
                discount_type: "none".to_string(),
                discount_value: None,
                discount_amount_centavos: 0,
                net_payable_centavos: 100000,
                is_vat_exempt_applied: false,
                osca_pwd_id: None,
                discount_reason: None,
                summary: None,
                notes: None,
                dental_data_json: None,
                recorded_at: None,
            },
        )
        .expect("create record");

        // Overpayment rejected locally.
        let overpay_err = create_payment_local(
            &mut conn,
            CreatePaymentInput {
                client_id: client.id.clone(),
                service_record_id: Some(record.id.clone()),
                amount_centavos: 120000,
                method: "cash".to_string(),
                payer_type: None,
                payer_name: None,
                provider_reference: None,
                paid_at: None,
            },
        );
        assert!(overpay_err.is_err());

        // Valid payment then server conflict -> discard cleans local payment row.
        let payment = create_payment_local(
            &mut conn,
            CreatePaymentInput {
                client_id: client.id.clone(),
                service_record_id: Some(record.id.clone()),
                amount_centavos: 60000,
                method: "gcash".to_string(),
                payer_type: None,
                payer_name: None,
                provider_reference: None,
                paid_at: None,
            },
        )
        .expect("valid payment");

        let outbox_items = list_outbox_items(&conn, Some("pending")).expect("pending");
        let pay_outbox = outbox_items
            .iter()
            .find(|item| item.entity_id == payment.id)
            .expect("payment outbox entry");

        apply_sync_results(
            &mut conn,
            vec![SyncOperationResult {
                idempotency_key: pay_outbox.idempotency_key.clone(),
                entity_type: "payment".to_string(),
                local_id: payment.id.clone(),
                server_id: None,
                status: "conflict".to_string(),
                replayed: false,
                record: Some(json!({
                    "confirmed_paid_centavos": 100000,
                    "remaining_balance_centavos": 0
                })),
                error_code: Some("overpayment".to_string()),
                message: Some("Balance already settled by another device.".to_string()),
            }],
            None,
        )
        .expect("record conflict");

        let conflicts = list_outbox_items(&conn, Some("conflict")).expect("conflicts");
        assert_eq!(conflicts.len(), 1);
        assert_eq!(conflicts[0].error_code.as_deref(), Some("overpayment"));

        discard_conflict_item(&mut conn, &conflicts[0].id).expect("discard conflict");
        assert!(list_outbox_items(&conn, Some("conflict"))
            .expect("conflicts after discard")
            .is_empty());

        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM payments_cache WHERE id = ?1",
                params![payment.id],
                |r| r.get(0),
            )
            .expect("count deleted payment");
        assert_eq!(count, 0);
    }
}
