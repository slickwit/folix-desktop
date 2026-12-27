use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension, Transaction};
use serde_json::{json, Value};
use uuid::Uuid;

use super::models::{
    AppointmentRecord, ClientRecord, CounterSaleItemRecord, CounterSalePaymentRecord,
    CounterSaleRecord, CreateAppointmentInput, CreateClientInput, CreateCounterSaleInput,
    CreatePaymentInput, CreateServiceRecordInput, InventoryMovementRecord, PaymentRow,
    RecordInventoryMovementInput, ServiceRecordRow, UpdateAppointmentStatusInput,
    UpdateClientInput, VoidCounterSaleInput,
};
use std::collections::{HashMap, HashSet};

const VALID_APPOINTMENT_STATUSES: &[&str] = &[
    "scheduled",
    "checked_in",
    "in_progress",
    "completed",
    "cancelled",
    "no_show",
];

fn clean_opt(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
}

fn enqueue_tx(
    tx: &Transaction<'_>,
    entity_type: &str,
    entity_id: &str,
    action: &str,
    payload: &Value,
    now: &str,
) -> Result<(), String> {
    let outbox_id = Uuid::new_v4().to_string();
    let idempotency_key = Uuid::new_v4().to_string();
    let payload_json =
        serde_json::to_string(payload).map_err(|err| format!("Serialize outbox payload: {err}"))?;

    tx.execute(
        "INSERT INTO sync_outbox (
            id, idempotency_key, entity_type, entity_id, action,
            payload_json, status, retry_count, error_code, last_error,
            conflict_payload_json, created_at, updated_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'pending', 0, NULL, NULL, NULL, ?7, ?7)",
        params![outbox_id, idempotency_key, entity_type, entity_id, action, payload_json, now],
    )
    .map_err(|err| format!("Failed inserting sync_outbox row: {err}"))?;

    Ok(())
}

pub fn create_client_local(
    conn: &mut Connection,
    input: CreateClientInput,
) -> Result<ClientRecord, String> {
    let full_name = input.full_name.trim().to_string();
    if full_name.is_empty() {
        return Err("Client name is required.".to_string());
    }

    let id = Uuid::new_v4().to_string();
    let phone = clean_opt(input.phone.as_deref());
    let email = clean_opt(input.email.as_deref());
    let pinned_alert = clean_opt(input.pinned_alert.as_deref());
    let metadata_json = clean_opt(input.metadata_json.as_deref()).unwrap_or_else(|| "{}".to_string());
    let now = Utc::now().to_rfc3339();

    let metadata_value: Value = serde_json::from_str(&metadata_json).unwrap_or_else(|_| json!({}));

    let tx = conn
        .transaction()
        .map_err(|err| format!("Failed starting create_client_local transaction: {err}"))?;

    tx.execute(
        "INSERT INTO clients_cache (
            id, full_name, phone, email, pinned_alert, metadata_json, sync_state, updated_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'pending', ?7)",
        params![id, full_name, phone, email, pinned_alert, metadata_json, now],
    )
    .map_err(|err| format!("Failed inserting clients_cache row: {err}"))?;

    let payload = json!({
        "full_name": full_name,
        "phone": phone,
        "email": email,
        "pinned_alert": pinned_alert,
        "metadata": metadata_value,
    });
    enqueue_tx(&tx, "client", &id, "create", &payload, &now)?;

    tx.commit()
        .map_err(|err| format!("Failed committing create_client_local transaction: {err}"))?;

    Ok(ClientRecord {
        id,
        full_name,
        phone,
        email,
        pinned_alert,
        metadata_json,
        sync_state: "pending".to_string(),
        updated_at: now,
        balance_due_centavos: 0,
        service_records_count: 0,
    })
}

pub fn update_client_local(
    conn: &mut Connection,
    input: UpdateClientInput,
) -> Result<ClientRecord, String> {
    let full_name = input.full_name.trim().to_string();
    if full_name.is_empty() {
        return Err("Client name is required.".to_string());
    }

    let phone = clean_opt(input.phone.as_deref());
    let email = clean_opt(input.email.as_deref());
    let pinned_alert = clean_opt(input.pinned_alert.as_deref());
    let now = Utc::now().to_rfc3339();

    let tx = conn
        .transaction()
        .map_err(|err| format!("Failed starting update_client_local transaction: {err}"))?;

    let existing_metadata: Option<String> = tx
        .query_row(
            "SELECT metadata_json FROM clients_cache WHERE id = ?1",
            params![input.id],
            |row| row.get(0),
        )
        .optional()
        .map_err(|err| format!("Failed checking client existence: {err}"))?;

    let existing_metadata =
        existing_metadata.ok_or_else(|| "Client not found in local database.".to_string())?;
    let metadata_json =
        clean_opt(input.metadata_json.as_deref()).unwrap_or(existing_metadata);
    let metadata_value: Value = serde_json::from_str(&metadata_json).unwrap_or_else(|_| json!({}));

    tx.execute(
        "UPDATE clients_cache
         SET full_name = ?1, phone = ?2, email = ?3, pinned_alert = ?4,
             metadata_json = ?5, sync_state = 'pending', updated_at = ?6
         WHERE id = ?7",
        params![
            full_name,
            phone,
            email,
            pinned_alert,
            metadata_json,
            now,
            input.id
        ],
    )
    .map_err(|err| format!("Failed updating clients_cache row: {err}"))?;

    let payload = json!({
        "client_id": input.id,
        "full_name": full_name,
        "phone": phone,
        "email": email,
        "pinned_alert": pinned_alert,
        "metadata": metadata_value,
    });
    enqueue_tx(&tx, "client", &input.id, "update", &payload, &now)?;

    tx.commit()
        .map_err(|err| format!("Failed committing update_client_local transaction: {err}"))?;

    let (balance_due_centavos, service_records_count) = conn
        .query_row(
            "SELECT
                COALESCE(SUM(CASE WHEN sr.net_payable_centavos > COALESCE(paid.total_paid, 0)
                    THEN sr.net_payable_centavos - COALESCE(paid.total_paid, 0) ELSE 0 END), 0),
                COUNT(sr.id)
             FROM service_records_cache sr
             LEFT JOIN (
                SELECT service_record_id, SUM(amount_centavos) AS total_paid
                FROM payments_cache
                WHERE status != 'voided'
                GROUP BY service_record_id
             ) paid ON paid.service_record_id = sr.id
             WHERE sr.client_id = ?1",
            params![input.id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap_or((0, 0));

    Ok(ClientRecord {
        id: input.id,
        full_name,
        phone,
        email,
        pinned_alert,
        metadata_json,
        sync_state: "pending".to_string(),
        updated_at: now,
        balance_due_centavos,
        service_records_count,
    })
}

pub fn create_appointment_local(
    conn: &mut Connection,
    input: CreateAppointmentInput,
) -> Result<AppointmentRecord, String> {
    let client_id = input.client_id.trim().to_string();
    if client_id.is_empty() {
        return Err("Select or create a client first.".to_string());
    }

    let title = input.title.trim().to_string();
    if title.is_empty() {
        return Err("Appointment title is required.".to_string());
    }

    let appointment_type = if input.appointment_type.trim() == "walk_in" {
        "walk_in".to_string()
    } else {
        "scheduled".to_string()
    };

    let id = Uuid::new_v4().to_string();
    let provider_id = clean_opt(input.provider_id.as_deref());
    let service_id = clean_opt(input.service_id.as_deref());
    let scheduled_at = input.scheduled_at.trim().to_string();
    let scheduled_end_at = clean_opt(input.scheduled_end_at.as_deref());
    let notes = clean_opt(input.notes.as_deref());
    let now = Utc::now().to_rfc3339();

    let tx = conn
        .transaction()
        .map_err(|err| format!("Failed starting create_appointment_local transaction: {err}"))?;

    let (cached_name, cached_phone): (String, Option<String>) = tx
        .query_row(
            "SELECT full_name, phone FROM clients_cache WHERE id = ?1",
            params![client_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .map_err(|_| "Referenced client was not found locally.".to_string())?;

    let client_name = clean_opt(input.client_name.as_deref()).unwrap_or(cached_name);
    let client_phone = clean_opt(input.client_phone.as_deref()).or(cached_phone);

    let provider_name: Option<String> = match &provider_id {
        Some(pid) => tx
            .query_row(
                "SELECT name FROM providers_cache WHERE id = ?1",
                params![pid],
                |row| row.get(0),
            )
            .optional()
            .unwrap_or(None),
        None => None,
    };

    let service_name: Option<String> = match &service_id {
        Some(sid) => tx
            .query_row(
                "SELECT name FROM services_cache WHERE id = ?1",
                params![sid],
                |row| row.get(0),
            )
            .optional()
            .unwrap_or(None),
        None => None,
    };

    let initial_status = "scheduled".to_string();

    tx.execute(
        "INSERT INTO appointments_cache (
            id, client_id, client_name, client_phone, provider_id, service_id,
            service_record_id, title, scheduled_at, scheduled_end_at, status,
            appointment_type, notes, sync_state, updated_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, NULL, ?7, ?8, ?9, ?10, ?11, ?12, 'pending', ?13)",
        params![
            id,
            client_id,
            client_name,
            client_phone,
            provider_id,
            service_id,
            title,
            scheduled_at,
            scheduled_end_at,
            initial_status,
            appointment_type,
            notes,
            now
        ],
    )
    .map_err(|err| format!("Failed inserting appointments_cache row: {err}"))?;

    let payload = json!({
        "client_id": client_id,
        "provider_id": provider_id,
        "service_id": service_id,
        "client_name": client_name,
        "client_phone": client_phone,
        "title": title,
        "scheduled_at": scheduled_at,
        "scheduled_end_at": scheduled_end_at,
        "appointment_type": appointment_type,
        "status": initial_status,
        "notes": notes,
    });
    enqueue_tx(&tx, "appointment", &id, "create", &payload, &now)?;

    tx.commit()
        .map_err(|err| format!("Failed committing create_appointment_local transaction: {err}"))?;

    Ok(AppointmentRecord {
        id,
        client_id,
        client_name,
        client_phone,
        provider_id,
        provider_name,
        service_id,
        service_name,
        service_record_id: None,
        title,
        scheduled_at,
        scheduled_end_at,
        status: initial_status,
        appointment_type,
        notes,
        sync_state: "pending".to_string(),
        updated_at: now,
    })
}

pub fn update_appointment_status_local(
    conn: &mut Connection,
    input: UpdateAppointmentStatusInput,
) -> Result<AppointmentRecord, String> {
    let status = input.status.trim().to_string();
    if !VALID_APPOINTMENT_STATUSES.contains(&status.as_str()) {
        return Err(format!("Invalid appointment status: {status}"));
    }

    let now = Utc::now().to_rfc3339();
    let tx = conn.transaction().map_err(|err| {
        format!("Failed starting update_appointment_status_local transaction: {err}")
    })?;

    let updated = tx
        .execute(
            "UPDATE appointments_cache
             SET status = ?1, sync_state = 'pending', updated_at = ?2
             WHERE id = ?3",
            params![status, now, input.id],
        )
        .map_err(|err| format!("Failed updating appointment status: {err}"))?;

    if updated == 0 {
        return Err("Appointment not found in local database.".to_string());
    }

    let payload = json!({
        "appointment_id": input.id,
        "status": status,
    });
    enqueue_tx(&tx, "appointment", &input.id, "update_status", &payload, &now)?;

    tx.commit().map_err(|err| {
        format!("Failed committing update_appointment_status_local transaction: {err}")
    })?;

    conn.query_row(
        "SELECT a.id, a.client_id, a.client_name, a.client_phone, a.provider_id,
                p.name, a.service_id, s.name, a.service_record_id, a.title,
                a.scheduled_at, a.scheduled_end_at, a.status, a.appointment_type,
                a.notes, a.sync_state, a.updated_at
         FROM appointments_cache a
         LEFT JOIN providers_cache p ON p.id = a.provider_id
         LEFT JOIN services_cache s ON s.id = a.service_id
         WHERE a.id = ?1",
        params![input.id],
        |row| {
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
        },
    )
    .map_err(|err| format!("Failed reloading appointment: {err}"))
}

pub fn create_service_record_local(
    conn: &mut Connection,
    input: CreateServiceRecordInput,
) -> Result<ServiceRecordRow, String> {
    let client_id = input.client_id.trim().to_string();
    let service_name = input.service_name.trim().to_string();
    if client_id.is_empty() || service_name.is_empty() {
        return Err("Client and service name are required.".to_string());
    }

    let id = Uuid::new_v4().to_string();
    let appointment_id = clean_opt(input.appointment_id.as_deref());
    let provider_id = clean_opt(input.provider_id.as_deref());
    let service_id = clean_opt(input.service_id.as_deref());
    let osca_pwd_id = clean_opt(input.osca_pwd_id.as_deref());
    let discount_reason = clean_opt(input.discount_reason.as_deref());
    let summary = clean_opt(input.summary.as_deref());
    let notes = clean_opt(input.notes.as_deref());
    let dental_data_json = clean_opt(input.dental_data_json.as_deref());
    let now = Utc::now().to_rfc3339();
    let recorded_at = clean_opt(input.recorded_at.as_deref()).unwrap_or_else(|| now.clone());

    let dental_data_value: Value = dental_data_json
        .as_deref()
        .and_then(|s| serde_json::from_str(s).ok())
        .unwrap_or(Value::Null);

    let tx = conn
        .transaction()
        .map_err(|err| format!("Failed starting create_service_record_local transaction: {err}"))?;

    let client_name: String = tx
        .query_row(
            "SELECT full_name FROM clients_cache WHERE id = ?1",
            params![client_id],
            |row| row.get(0),
        )
        .map_err(|_| "Referenced client was not found locally.".to_string())?;

    let provider_name: Option<String> = match &provider_id {
        Some(pid) => tx
            .query_row(
                "SELECT name FROM providers_cache WHERE id = ?1",
                params![pid],
                |row| row.get(0),
            )
            .optional()
            .unwrap_or(None),
        None => None,
    };

    tx.execute(
        "INSERT INTO service_records_cache (
            id, client_id, appointment_id, provider_id, service_id, service_name,
            gross_fee_centavos, vat_exempt_centavos, discount_type, discount_value,
            discount_amount_centavos, net_payable_centavos, is_vat_exempt_applied,
            osca_pwd_id, discount_reason, summary, notes, dental_data_json,
            recorded_at, sync_state, updated_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, 'pending', ?20)",
        params![
            id,
            client_id,
            appointment_id,
            provider_id,
            service_id,
            service_name,
            input.gross_fee_centavos.max(0),
            input.vat_exempt_centavos.max(0),
            input.discount_type,
            input.discount_value,
            input.discount_amount_centavos.max(0),
            input.net_payable_centavos.max(0),
            if input.is_vat_exempt_applied { 1 } else { 0 },
            osca_pwd_id,
            discount_reason,
            summary,
            notes,
            dental_data_json,
            recorded_at,
            now
        ],
    )
    .map_err(|err| format!("Failed inserting service_records_cache row: {err}"))?;

    if let Some(appt_id) = &appointment_id {
        tx.execute(
            "UPDATE appointments_cache SET service_record_id = ?1 WHERE id = ?2",
            params![id, appt_id],
        )
        .map_err(|err| format!("Failed linking appointment to service record: {err}"))?;
    }

    let payload = json!({
        "client_id": client_id,
        "appointment_id": appointment_id,
        "provider_id": provider_id,
        "service_id": service_id,
        "service_name": service_name,
        "gross_fee_centavos": input.gross_fee_centavos.max(0),
        "discount_type": input.discount_type,
        "discount_value": input.discount_value,
        "osca_pwd_id": osca_pwd_id,
        "discount_reason": discount_reason,
        "summary": summary,
        "notes": notes,
        "dental_data": dental_data_value,
        "recorded_at": recorded_at,
    });
    enqueue_tx(&tx, "service_record", &id, "create", &payload, &now)?;

    tx.commit().map_err(|err| {
        format!("Failed committing create_service_record_local transaction: {err}")
    })?;

    Ok(ServiceRecordRow {
        id,
        client_id,
        client_name,
        appointment_id,
        provider_id,
        provider_name,
        service_id,
        service_name,
        gross_fee_centavos: input.gross_fee_centavos.max(0),
        vat_exempt_centavos: input.vat_exempt_centavos.max(0),
        discount_type: input.discount_type,
        discount_value: input.discount_value,
        discount_amount_centavos: input.discount_amount_centavos.max(0),
        net_payable_centavos: input.net_payable_centavos.max(0),
        is_vat_exempt_applied: input.is_vat_exempt_applied,
        osca_pwd_id,
        discount_reason,
        summary,
        notes,
        dental_data_json,
        recorded_at,
        confirmed_paid_centavos: 0,
        remaining_balance_centavos: input.net_payable_centavos.max(0),
        sync_state: "pending".to_string(),
        updated_at: now,
    })
}

pub fn create_payment_local(
    conn: &mut Connection,
    input: CreatePaymentInput,
) -> Result<PaymentRow, String> {
    if input.amount_centavos <= 0 {
        return Err("Payment amount must be greater than zero.".to_string());
    }

    let client_id = input.client_id.trim().to_string();
    let method = input.method.trim().to_string();
    if client_id.is_empty() || method.is_empty() {
        return Err("Client and payment method are required.".to_string());
    }

    let service_record_id = clean_opt(input.service_record_id.as_deref()).unwrap_or_default();
    let payer_type = clean_opt(input.payer_type.as_deref()).unwrap_or_else(|| "client".to_string());
    let payer_name = if payer_type == "third_party" {
        let name = clean_opt(input.payer_name.as_deref())
            .ok_or_else(|| "Payer name is required for third-party payments.".to_string())?;
        Some(name)
    } else {
        None
    };
    let provider_reference = clean_opt(input.provider_reference.as_deref());

    let id = Uuid::new_v4().to_string();
    let now_dt = Utc::now();
    let now = now_dt.to_rfc3339();
    let paid_at = clean_opt(input.paid_at.as_deref()).unwrap_or_else(|| now.clone());
    let short_code = id.replace('-', "").chars().take(4).collect::<String>().to_uppercase();
    let provisional_receipt_no = format!("PROV-{}-{short_code}", now_dt.format("%Y%m%d"));

    let tx = conn
        .transaction()
        .map_err(|err| format!("Failed starting create_payment_local transaction: {err}"))?;

    let client_name: String = tx
        .query_row(
            "SELECT full_name FROM clients_cache WHERE id = ?1",
            params![client_id],
            |row| row.get(0),
        )
        .map_err(|_| "Referenced client was not found locally.".to_string())?;

    let currency: String = tx
        .query_row(
            "SELECT default_currency FROM organization_cache LIMIT 1",
            [],
            |row| row.get(0),
        )
        .optional()
        .unwrap_or(None)
        .unwrap_or_else(|| "PHP".to_string());

    struct ServiceRecordBillingInfo {
        service_name: String,
        gross_fee_centavos: i64,
        vat_exempt_centavos: i64,
        discount_type: String,
        discount_amount_centavos: i64,
        net_payable_centavos: i64,
        osca_pwd_id: Option<String>,
        is_vat_exempt_applied: bool,
        remaining_balance_centavos: i64,
    }

    let mut sr_info: Option<ServiceRecordBillingInfo> = None;

    if !service_record_id.is_empty() {
        let row = tx
            .query_row(
                "SELECT service_name, gross_fee_centavos, vat_exempt_centavos, discount_type,
                        discount_amount_centavos, net_payable_centavos, osca_pwd_id,
                        is_vat_exempt_applied
                 FROM service_records_cache
                 WHERE id = ?1 AND client_id = ?2",
                params![service_record_id, client_id],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, i64>(1)?,
                        r.get::<_, i64>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, i64>(4)?,
                        r.get::<_, i64>(5)?,
                        r.get::<_, Option<String>>(6)?,
                        r.get::<_, i64>(7)? != 0,
                    ))
                },
            )
            .optional()
            .map_err(|err| format!("Failed checking service record balance: {err}"))?
            .ok_or_else(|| "Referenced service record was not found for this client.".to_string())?;

        let existing_paid: i64 = tx
            .query_row(
                "SELECT COALESCE(SUM(amount_centavos), 0)
                 FROM payments_cache
                 WHERE service_record_id = ?1 AND status != 'voided'",
                params![service_record_id],
                |r| r.get(0),
            )
            .map_err(|err| format!("Failed summing existing payments: {err}"))?;

        let remaining_before = (row.5 - existing_paid).max(0);
        if row.5 > 0 && input.amount_centavos > remaining_before {
            return Err(format!(
                "Payment exceeds the remaining balance due ({:.2}).",
                remaining_before as f64 / 100.0
            ));
        }

        let remaining_after = (row.5 - existing_paid - input.amount_centavos).max(0);
        sr_info = Some(ServiceRecordBillingInfo {
            service_name: row.0,
            gross_fee_centavos: row.1,
            vat_exempt_centavos: row.2,
            discount_type: row.3,
            discount_amount_centavos: row.4,
            net_payable_centavos: row.5,
            osca_pwd_id: row.6,
            is_vat_exempt_applied: row.7,
            remaining_balance_centavos: remaining_after,
        });
    }

    tx.execute(
        "INSERT INTO payments_cache (
            id, service_record_id, client_id, amount_centavos, currency, method,
            status, payer_type, payer_name, provider_reference, provisional_receipt_no,
            official_receipt_no, paid_at, sync_state, updated_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'confirmed', ?7, ?8, ?9, ?10, NULL, ?11, 'pending', ?12)",
        params![
            id,
            service_record_id,
            client_id,
            input.amount_centavos,
            currency,
            method,
            payer_type,
            payer_name,
            provider_reference,
            provisional_receipt_no,
            paid_at,
            now
        ],
    )
    .map_err(|err| format!("Failed inserting payments_cache row: {err}"))?;

    let payload = json!({
        "client_id": client_id,
        "service_record_id": if service_record_id.is_empty() { Value::Null } else { Value::String(service_record_id.clone()) },
        "amount_centavos": input.amount_centavos,
        "method": method,
        "status": "confirmed",
        "payer_type": payer_type,
        "payer_name": payer_name,
        "provider_reference": provider_reference,
        "provisional_receipt_no": provisional_receipt_no,
        "paid_at": paid_at,
    });
    enqueue_tx(&tx, "payment", &id, "create", &payload, &now)?;

    tx.commit()
        .map_err(|err| format!("Failed committing create_payment_local transaction: {err}"))?;

    Ok(PaymentRow {
        id,
        service_record_id,
        counter_sale_id: None,
        counter_sale_slip_number: None,
        client_id,
        client_name,
        service_name: sr_info.as_ref().map(|s| s.service_name.clone()),
        amount_centavos: input.amount_centavos,
        currency,
        method,
        status: "confirmed".to_string(),
        payer_type,
        payer_name,
        provider_reference,
        provisional_receipt_no: Some(provisional_receipt_no),
        official_receipt_no: None,
        paid_at,
        sync_state: "pending".to_string(),
        updated_at: now,
        gross_fee_centavos: sr_info.as_ref().map(|s| s.gross_fee_centavos),
        vat_exempt_centavos: sr_info.as_ref().map(|s| s.vat_exempt_centavos),
        discount_type: sr_info.as_ref().map(|s| s.discount_type.clone()),
        discount_amount_centavos: sr_info.as_ref().map(|s| s.discount_amount_centavos),
        net_payable_centavos: sr_info.as_ref().map(|s| s.net_payable_centavos),
        osca_pwd_id: sr_info.as_ref().and_then(|s| s.osca_pwd_id.clone()),
        is_vat_exempt_applied: sr_info.as_ref().map(|s| s.is_vat_exempt_applied),
        remaining_balance_centavos: sr_info.as_ref().map(|s| s.remaining_balance_centavos),
    })
}

const VALID_MANUAL_MOVEMENT_TYPES: &[&str] = &[
    "stock_in",
    "adjustment",
    "damage_shrinkage",
    "return_in",
];

pub fn record_local_inventory_movement(
    conn: &mut Connection,
    input: RecordInventoryMovementInput,
) -> Result<InventoryMovementRecord, String> {
    let product_id = input.product_id.trim().to_string();
    if product_id.is_empty() {
        return Err("Product ID is required.".to_string());
    }

    let movement_type = input.movement_type.trim().to_string();
    if !VALID_MANUAL_MOVEMENT_TYPES.contains(&movement_type.as_str()) {
        return Err(format!("Invalid inventory movement type: {movement_type}"));
    }

    if input.quantity_delta == 0 {
        return Err("Quantity change cannot be zero.".to_string());
    }

    if movement_type == "stock_in" || movement_type == "return_in" {
        if input.quantity_delta < 0 {
            return Err(format!("{movement_type} quantity must be positive."));
        }
    } else if movement_type == "damage_shrinkage" && input.quantity_delta > 0 {
        return Err("Damage / shrinkage quantity must be negative.".to_string());
    }

    let notes = clean_opt(input.notes.as_deref());
    if (movement_type == "adjustment" || movement_type == "damage_shrinkage") && notes.is_none() {
        return Err("Reason / notes are required for adjustments and damage write-offs.".to_string());
    }

    let now = Utc::now().to_rfc3339();
    let occurred_at = clean_opt(input.occurred_at.as_deref()).unwrap_or_else(|| now.clone());
    let movement_id = Uuid::new_v4().to_string();
    let idempotency_key = format!("inv-{movement_id}");
    let actor_name = clean_opt(input.actor_name.as_deref());
    let user_id = clean_opt(input.user_id.as_deref());

    let tx = conn.transaction().map_err(|err| {
        format!("Failed starting record_local_inventory_movement transaction: {err}")
    })?;

    let product_row: Option<(String, i64, i64, i64)> = tx
        .query_row(
            "SELECT organization_id, track_inventory, stock_on_hand, is_active
             FROM products_cache
             WHERE id = ?1",
            params![product_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .optional()
        .map_err(|err| format!("Failed checking product for stock movement: {err}"))?;

    let (organization_id, track_inventory_raw, current_stock, is_active_raw) =
        product_row.ok_or_else(|| "Product not found in local catalog.".to_string())?;

    if is_active_raw == 0 {
        return Err("Cannot record stock movements for an inactive product.".to_string());
    }
    if track_inventory_raw == 0 {
        return Err("Inventory tracking is disabled for this product.".to_string());
    }

    let balance_after = current_stock + input.quantity_delta;
    if (movement_type == "adjustment" || movement_type == "damage_shrinkage") && balance_after < 0 {
        return Err(format!(
            "Cannot reduce stock below 0. Only {current_stock} on hand."
        ));
    }

    tx.execute(
        "UPDATE products_cache SET stock_on_hand = ?1, updated_at = ?2 WHERE id = ?3",
        params![balance_after, now, product_id],
    )
    .map_err(|err| format!("Failed updating products_cache stock_on_hand: {err}"))?;

    let unit_cost_centavos = input.unit_cost_centavos.filter(|v| *v >= 0);

    tx.execute(
        "INSERT INTO inventory_movements_cache (
            id, server_id, organization_id, product_id, user_id, actor_name,
            idempotency_key, type, quantity_delta, balance_after,
            unit_cost_centavos, reference_type, reference_id, notes,
            occurred_at, sync_status
         ) VALUES (?1, NULL, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 'desktop_manual', NULL, ?11, ?12, 'pending')",
        params![
            movement_id,
            organization_id,
            product_id,
            user_id,
            actor_name,
            idempotency_key,
            movement_type,
            input.quantity_delta,
            balance_after,
            unit_cost_centavos,
            notes,
            occurred_at
        ],
    )
    .map_err(|err| format!("Failed inserting inventory_movements_cache row: {err}"))?;

    let payload = json!({
        "product_id": product_id,
        "type": movement_type,
        "quantity_delta": input.quantity_delta,
        "unit_cost_centavos": unit_cost_centavos,
        "reference_type": "desktop_manual",
        "notes": notes,
        "occurred_at": occurred_at,
    });

    let outbox_id = Uuid::new_v4().to_string();
    let payload_json =
        serde_json::to_string(&payload).map_err(|err| format!("Serialize outbox payload: {err}"))?;

    tx.execute(
        "INSERT INTO sync_outbox (
            id, idempotency_key, entity_type, entity_id, action,
            payload_json, status, retry_count, error_code, last_error,
            conflict_payload_json, created_at, updated_at
         ) VALUES (?1, ?2, 'inventory_movement', ?3, 'create', ?4, 'pending', 0, NULL, NULL, NULL, ?5, ?5)",
        params![outbox_id, idempotency_key, movement_id, payload_json, now],
    )
    .map_err(|err| format!("Failed inserting inventory movement outbox row: {err}"))?;

    tx.commit().map_err(|err| {
        format!("Failed committing record_local_inventory_movement transaction: {err}")
    })?;

    Ok(InventoryMovementRecord {
        id: movement_id,
        server_id: None,
        organization_id,
        product_id,
        user_id,
        actor_name,
        idempotency_key,
        movement_type,
        quantity_delta: input.quantity_delta,
        balance_after,
        unit_cost_centavos,
        reference_type: Some("desktop_manual".to_string()),
        reference_id: None,
        notes,
        occurred_at,
        sync_status: "pending".to_string(),
    })
}

// ---------------------------------------------------------------------------
// Counter Checkout Mutations (Atomic Single-Outbox)
// ---------------------------------------------------------------------------

const VALID_COUNTER_SALE_METHODS: &[&str] = &["cash", "gcash", "card", "bank_transfer", "hmo"];

#[derive(Debug, Clone, PartialEq)]
pub struct RetailDiscountBreakdown {
    pub discount_type: String,
    pub discount_value: Option<f64>,
    pub vat_exempt_amount_centavos: i64,
    pub discount_amount_centavos: i64,
    pub net_amount_centavos: i64,
}

fn round_half_up_f64(value: f64) -> i64 {
    (value + 0.5 + f64::EPSILON).floor() as i64
}

/// Deterministic PH SC/PWD + VAT centavo calculation matching `DiscountCalculatorService.php`
/// and `src/lib/billing-math.ts`.
pub fn calculate_retail_discount(
    gross_centavos: i64,
    raw_discount_type: &str,
    discount_value: Option<f64>,
    is_vat_registered: bool,
) -> Result<RetailDiscountBreakdown, String> {
    let gross = gross_centavos.max(0);
    let dtype = raw_discount_type.trim();
    let discount_type = if dtype.is_empty() { "none" } else { dtype };

    match discount_type {
        "none" => Ok(RetailDiscountBreakdown {
            discount_type: "none".to_string(),
            discount_value: None,
            vat_exempt_amount_centavos: 0,
            discount_amount_centavos: 0,
            net_amount_centavos: gross,
        }),
        "fixed" => {
            let val = discount_value.unwrap_or(0.0);
            if !val.is_finite() || val < 0.0 {
                return Err("Fixed discount cannot be negative.".to_string());
            }
            let fixed_centavos = round_half_up_f64(val * 100.0);
            if fixed_centavos > gross {
                return Err("Fixed discount cannot exceed the retail subtotal.".to_string());
            }
            Ok(RetailDiscountBreakdown {
                discount_type: "fixed".to_string(),
                discount_value: Some(fixed_centavos as f64 / 100.0),
                vat_exempt_amount_centavos: 0,
                discount_amount_centavos: fixed_centavos,
                net_amount_centavos: gross - fixed_centavos,
            })
        }
        "percentage" => {
            let rate = discount_value.unwrap_or(0.0);
            if !rate.is_finite() || !(0.0..=100.0).contains(&rate) {
                return Err("Percentage discount must be between 0 and 100.".to_string());
            }
            let discount_centavos = round_half_up_f64((gross as f64 * rate) / 100.0)
                .clamp(0, gross);
            Ok(RetailDiscountBreakdown {
                discount_type: "percentage".to_string(),
                discount_value: Some(rate),
                vat_exempt_amount_centavos: 0,
                discount_amount_centavos: discount_centavos,
                net_amount_centavos: gross - discount_centavos,
            })
        }
        "senior_citizen" | "pwd" => {
            if gross == 0 {
                return Ok(RetailDiscountBreakdown {
                    discount_type: discount_type.to_string(),
                    discount_value: Some(20.0),
                    vat_exempt_amount_centavos: 0,
                    discount_amount_centavos: 0,
                    net_amount_centavos: 0,
                });
            }
            if is_vat_registered {
                // Exact integer half-up division: round(gross / 1.12) = (gross * 100 + 56) / 112
                let vat_exempt_base = ((gross as i128 * 100 + 56) / 112) as i64;
                let vat_exempt_amount = gross - vat_exempt_base;
                // Exact integer half-up 20%: round(base * 0.20) = (base * 20 + 50) / 100
                let discount_amount = ((vat_exempt_base as i128 * 20 + 50) / 100) as i64;
                let net_amount = (vat_exempt_base - discount_amount).max(0);
                Ok(RetailDiscountBreakdown {
                    discount_type: discount_type.to_string(),
                    discount_value: Some(20.0),
                    vat_exempt_amount_centavos: vat_exempt_amount,
                    discount_amount_centavos: discount_amount,
                    net_amount_centavos: net_amount,
                })
            } else {
                let discount_amount = ((gross as i128 * 20 + 50) / 100) as i64;
                let net_amount = (gross - discount_amount).max(0);
                Ok(RetailDiscountBreakdown {
                    discount_type: discount_type.to_string(),
                    discount_value: Some(20.0),
                    vat_exempt_amount_centavos: 0,
                    discount_amount_centavos: discount_amount,
                    net_amount_centavos: net_amount,
                })
            }
        }
        other => Err(format!("Unsupported discount type: {other}")),
    }
}

fn check_void_permission_tx(tx: &Transaction<'_>) -> Result<(), String> {
    let raw_profile: Option<String> = tx
        .query_row(
            "SELECT value FROM app_meta WHERE key = 'user_profile_json'",
            [],
            |r| r.get(0),
        )
        .optional()
        .unwrap_or(None);

    let Some(profile_str) = raw_profile else {
        return Ok(());
    };

    let Ok(profile) = serde_json::from_str::<Value>(&profile_str) else {
        return Ok(());
    };

    if let Some(perms) = profile.get("permissions").and_then(|v| v.as_object()) {
        if perms.get("void_payments").and_then(|v| v.as_bool()) == Some(true) {
            return Ok(());
        }
        return Err("You do not have permission to void counter slips.".to_string());
    }

    if let Some(role) = profile.get("role").and_then(|v| v.as_str())
        && role.eq_ignore_ascii_case("owner")
    {
        return Ok(());
    }

    Err("You do not have permission to void counter slips.".to_string())
}

fn load_counter_sale_by_id_tx(
    tx: &Transaction<'_>,
    sale_id: &str,
    cashier_fallback: Option<&str>,
) -> Result<CounterSaleRecord, String> {
    let mut sale = tx
        .query_row(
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
             WHERE cs.id = ?1",
            params![sale_id],
            |row| {
                let cashier_db: Option<String> = row.get(7)?;
                Ok(CounterSaleRecord {
                    id: row.get(0)?,
                    server_id: row.get(1)?,
                    organization_id: row.get(2)?,
                    client_id: row.get(3)?,
                    client_name: row.get(4)?,
                    client_phone: row.get(5)?,
                    user_id: row.get(6)?,
                    cashier_name: cashier_db,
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
            },
        )
        .map_err(|err| format!("Failed loading counter sale: {err}"))?;

    if sale.cashier_name.is_none() {
        sale.cashier_name = cashier_fallback.map(ToOwned::to_owned);
    }

    let mut item_stmt = tx
        .prepare(
            "SELECT id, counter_sale_id, item_type, product_id, service_record_id,
                    description, sku_snapshot, unit_snapshot, quantity,
                    unit_price_centavos, unit_cost_centavos, line_total_centavos
             FROM counter_sale_items_cache
             WHERE counter_sale_id = ?1
             ORDER BY rowid ASC",
        )
        .map_err(|err| format!("Failed preparing counter sale items query: {err}"))?;

    sale.items = item_stmt
        .query_map(params![sale_id], |row| {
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
        .map_err(|err| format!("Failed querying counter sale items: {err}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|err| format!("Failed reading counter sale item: {err}"))?;

    let mut pay_stmt = tx
        .prepare(
            "SELECT id, counter_sale_id, method, amount_centavos,
                    tendered_centavos, change_centavos, reference_no
             FROM counter_sale_payments_cache
             WHERE counter_sale_id = ?1
             ORDER BY rowid ASC",
        )
        .map_err(|err| format!("Failed preparing counter sale payments query: {err}"))?;

    sale.payments = pay_stmt
        .query_map(params![sale_id], |row| {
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
        .map_err(|err| format!("Failed querying counter sale payments: {err}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|err| format!("Failed reading counter sale payment: {err}"))?;

    Ok(sale)
}

pub fn create_local_counter_sale(
    conn: &mut Connection,
    input: CreateCounterSaleInput,
) -> Result<CounterSaleRecord, String> {
    if input.items.is_empty() {
        return Err("Add at least one item to complete checkout.".to_string());
    }
    if input.payments.is_empty() {
        return Err("Add at least one payment method.".to_string());
    }

    let now_dt = Utc::now();
    let now = now_dt.to_rfc3339();
    let local_sale_id = Uuid::new_v4().to_string();
    let idempotency_key = format!("cs-{local_sale_id}");
    let short_code = local_sale_id
        .replace('-', "")
        .chars()
        .take(4)
        .collect::<String>()
        .to_uppercase();
    let provisional_slip_number = format!("PROV-SLIP-{}-{short_code}", now_dt.format("%Y%m%d"));

    let user_id = clean_opt(input.user_id.as_deref());
    let actor_name = clean_opt(input.actor_name.as_deref());
    let notes = clean_opt(input.notes.as_deref());
    let osca_pwd_id = clean_opt(input.osca_pwd_id.as_deref());

    let tx = conn
        .transaction()
        .map_err(|err| format!("Failed starting create_local_counter_sale transaction: {err}"))?;

    let org_row: Option<(String, String, String, String)> = tx
        .query_row(
            "SELECT id, default_currency, tax_status, enabled_modules_json
             FROM organization_cache LIMIT 1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .optional()
        .map_err(|err| format!("Failed loading organization settings: {err}"))?;

    let (organization_id, currency, tax_status, enabled_modules_json) = org_row.unwrap_or_else(|| {
        (
            String::new(),
            "PHP".to_string(),
            "non_vat".to_string(),
            "[]".to_string(),
        )
    });
    let is_vat_registered = tax_status == "vat_registered" || tax_status == "vat";
    let tax_status_snapshot = if is_vat_registered { "vat" } else { "non_vat" };
    let hmo_allowed = serde_json::from_str::<Vec<String>>(&enabled_modules_json)
        .map(|mods| mods.iter().any(|m| m == "third_party_payers"))
        .unwrap_or(false);

    let mut client_id = clean_opt(input.client_id.as_deref());
    if let Some(cid) = client_id.as_deref() {
        let exists: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM clients_cache WHERE id = ?1)",
                params![cid],
                |row| row.get(0),
            )
            .map_err(|err| format!("Failed checking client existence: {err}"))?;
        if !exists {
            return Err("Selected client was not found locally.".to_string());
        }
    }

    struct ResolvedCartItem {
        item_id: String,
        item_type: String,
        product_id: Option<String>,
        service_record_id: Option<String>,
        description: String,
        sku_snapshot: Option<String>,
        unit_snapshot: Option<String>,
        quantity: i64,
        unit_price_centavos: i64,
        unit_cost_centavos: i64,
        line_total_centavos: i64,
        track_inventory: bool,
        sr_client_id: Option<String>,
    }

    let mut resolved_items: Vec<ResolvedCartItem> = Vec::with_capacity(input.items.len());
    let mut wire_items: Vec<Value> = Vec::with_capacity(input.items.len());
    let mut tracked_qty_by_product: HashMap<String, (i64, i64, String)> = HashMap::new();
    let mut seen_service_records: HashSet<String> = HashSet::new();
    let mut retail_gross_centavos: i64 = 0;
    let mut service_settlement_centavos: i64 = 0;

    for raw in &input.items {
        let item_type = raw.item_type.trim();
        let item_id = Uuid::new_v4().to_string();

        match item_type {
            "product" => {
                let product_id = clean_opt(raw.product_id.as_deref())
                    .ok_or_else(|| "Select a valid product.".to_string())?;
                let qty = raw.quantity.unwrap_or(0);
                if qty < 1 {
                    return Err("Product quantity must be at least 1.".to_string());
                }

                struct ProductCheckoutRow {
                    name: String,
                    sku: Option<String>,
                    unit: String,
                    cost_price: i64,
                    selling_price: i64,
                    track_inventory: bool,
                    stock_on_hand: i64,
                    is_active: bool,
                }

                let prod = tx
                    .query_row(
                        "SELECT name, sku, unit, COALESCE(cost_price_centavos, 0),
                                selling_price_centavos, track_inventory, stock_on_hand, is_active
                         FROM products_cache WHERE id = ?1",
                        params![product_id],
                        |r| {
                            Ok(ProductCheckoutRow {
                                name: r.get(0)?,
                                sku: r.get(1)?,
                                unit: r.get(2)?,
                                cost_price: r.get(3)?,
                                selling_price: r.get(4)?,
                                track_inventory: r.get::<_, i64>(5)? != 0,
                                stock_on_hand: r.get(6)?,
                                is_active: r.get::<_, i64>(7)? != 0,
                            })
                        },
                    )
                    .optional()
                    .map_err(|err| format!("Failed loading product: {err}"))?
                    .ok_or_else(|| "Product was not found in local catalog.".to_string())?;

                if !prod.is_active {
                    return Err(format!("'{}' is inactive or unavailable.", prod.name));
                }

                if prod.track_inventory {
                    let entry = tracked_qty_by_product.entry(product_id.clone()).or_insert((
                        0,
                        prod.stock_on_hand,
                        prod.name.clone(),
                    ));
                    entry.0 += qty;
                    if entry.0 > prod.stock_on_hand {
                        return Err(format!(
                            "Insufficient stock for '{}'. Only {} left on hand.",
                            entry.2, prod.stock_on_hand
                        ));
                    }
                }

                let unit_price = prod.selling_price.max(0);
                let line_total = unit_price * qty;
                retail_gross_centavos += line_total;

                wire_items.push(json!({
                    "item_type": "product",
                    "product_id": product_id,
                    "quantity": qty,
                }));

                resolved_items.push(ResolvedCartItem {
                    item_id,
                    item_type: "product".to_string(),
                    product_id: Some(product_id),
                    service_record_id: None,
                    description: prod.name,
                    sku_snapshot: prod.sku,
                    unit_snapshot: Some(prod.unit),
                    quantity: qty,
                    unit_price_centavos: unit_price,
                    unit_cost_centavos: prod.cost_price.max(0),
                    line_total_centavos: line_total,
                    track_inventory: prod.track_inventory,
                    sr_client_id: None,
                });
            }
            "custom" => {
                let description = clean_opt(raw.description.as_deref())
                    .ok_or_else(|| "Enter a description for the custom item.".to_string())?;
                let qty = raw.quantity.unwrap_or(1);
                if qty < 1 {
                    return Err("Custom item quantity must be at least 1.".to_string());
                }
                let unit_price = raw.unit_price_centavos.unwrap_or(-1);
                if unit_price < 0 {
                    return Err("Custom item unit price cannot be negative.".to_string());
                }
                let truncated: String = description.chars().take(255).collect();
                let line_total = unit_price * qty;
                retail_gross_centavos += line_total;

                wire_items.push(json!({
                    "item_type": "custom",
                    "description": truncated,
                    "quantity": qty,
                    "unit_price_centavos": unit_price,
                }));

                resolved_items.push(ResolvedCartItem {
                    item_id,
                    item_type: "custom".to_string(),
                    product_id: None,
                    service_record_id: None,
                    description: truncated,
                    sku_snapshot: None,
                    unit_snapshot: Some("item".to_string()),
                    quantity: qty,
                    unit_price_centavos: unit_price,
                    unit_cost_centavos: 0,
                    line_total_centavos: line_total,
                    track_inventory: false,
                    sr_client_id: None,
                });
            }
            "service_record" => {
                let sr_id = clean_opt(raw.service_record_id.as_deref())
                    .ok_or_else(|| "Select a valid visit/service record.".to_string())?;
                if !seen_service_records.insert(sr_id.clone()) {
                    return Err("This visit is already in the cart.".to_string());
                }

                let sr_row: Option<(String, String, i64)> = tx
                    .query_row(
                        "SELECT client_id, service_name, net_payable_centavos
                         FROM service_records_cache WHERE id = ?1",
                        params![sr_id],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                    )
                    .optional()
                    .map_err(|err| format!("Failed loading service record: {err}"))?;

                let (sr_client_id, title, net_payable) =
                    sr_row.ok_or_else(|| "Visit/service record was not found locally.".to_string())?;

                if let Some(cid) = client_id.as_deref() {
                    if cid != sr_client_id {
                        return Err(
                            "All settled visits in one slip must belong to the same client."
                                .to_string(),
                        );
                    }
                } else {
                    client_id = Some(sr_client_id.clone());
                }

                let existing_paid: i64 = tx
                    .query_row(
                        "SELECT COALESCE(SUM(amount_centavos), 0)
                         FROM payments_cache
                         WHERE service_record_id = ?1 AND status != 'voided'",
                        params![sr_id],
                        |r| r.get(0),
                    )
                    .map_err(|err| format!("Failed summing existing visit payments: {err}"))?;

                let remaining = (net_payable.max(0) - existing_paid.max(0)).max(0);
                if remaining <= 0 {
                    return Err(format!("'{title}' has no remaining unpaid balance."));
                }

                let requested = raw.settlement_centavos.unwrap_or(remaining);
                if requested <= 0 {
                    return Err("Visit settlement amount must be greater than zero.".to_string());
                }
                if requested > remaining {
                    return Err(format!(
                        "Settlement exceeds the remaining balance for '{title}'."
                    ));
                }

                let truncated: String = title.chars().take(255).collect();
                service_settlement_centavos += requested;

                wire_items.push(json!({
                    "item_type": "service_record",
                    "service_record_id": sr_id,
                    "settlement_centavos": requested,
                }));

                resolved_items.push(ResolvedCartItem {
                    item_id,
                    item_type: "service_record".to_string(),
                    product_id: None,
                    service_record_id: Some(sr_id),
                    description: truncated,
                    sku_snapshot: None,
                    unit_snapshot: Some("visit".to_string()),
                    quantity: 1,
                    unit_price_centavos: requested,
                    unit_cost_centavos: 0,
                    line_total_centavos: requested,
                    track_inventory: false,
                    sr_client_id: Some(sr_client_id),
                });
            }
            _ => return Err("Unknown cart item type.".to_string()),
        }
    }

    // Apply PH SC/PWD + VAT or promo discount strictly on retail/custom subtotal.
    // Service records are already discounted when logged, preventing double-discounting.
    let discount_type_in = input.discount_type.as_deref().unwrap_or("none");
    let calc = calculate_retail_discount(
        retail_gross_centavos,
        discount_type_in,
        input.discount_value,
        is_vat_registered,
    )?;

    let grand_total_centavos = calc.net_amount_centavos + service_settlement_centavos;

    struct ResolvedPayment {
        id: String,
        method: String,
        amount_centavos: i64,
        tendered_centavos: i64,
        change_centavos: i64,
        reference_no: Option<String>,
    }

    let mut remaining_due = grand_total_centavos;
    let mut total_applied: i64 = 0;
    let mut total_change: i64 = 0;
    let mut resolved_payments: Vec<ResolvedPayment> = Vec::with_capacity(input.payments.len());
    let mut wire_payments: Vec<Value> = Vec::with_capacity(input.payments.len());

    for raw_pay in &input.payments {
        let method = raw_pay.method.trim().to_lowercase();
        if !VALID_COUNTER_SALE_METHODS.contains(&method.as_str()) {
            return Err(format!("Unsupported payment method: {method}"));
        }
        if method == "hmo" && !hmo_allowed {
            return Err("HMO / Third-Party Payers is currently disabled.".to_string());
        }

        let amount = raw_pay.amount_centavos;
        if grand_total_centavos > 0 && amount <= 0 {
            return Err("Payment amount must be greater than zero.".to_string());
        }
        if amount < 0 {
            return Err("Payment amount cannot be negative.".to_string());
        }
        if amount > remaining_due {
            return Err("Applied payment amount exceeds the remaining balance due.".to_string());
        }

        let (tendered, change) = if method == "cash" {
            let t = raw_pay.tendered_centavos.unwrap_or(amount);
            if t < amount {
                return Err("Cash tendered cannot be less than the applied amount.".to_string());
            }
            (t, t - amount)
        } else {
            (amount, 0)
        };

        remaining_due -= amount;
        total_applied += amount;
        total_change += change;
        let reference_no = clean_opt(raw_pay.reference_no.as_deref());

        wire_payments.push(json!({
            "method": method,
            "amount_centavos": amount,
            "tendered_centavos": tendered,
            "reference_no": reference_no,
        }));

        resolved_payments.push(ResolvedPayment {
            id: Uuid::new_v4().to_string(),
            method,
            amount_centavos: amount,
            tendered_centavos: tendered,
            change_centavos: change,
            reference_no,
        });
    }

    if total_applied != grand_total_centavos {
        return Err("Total payments must match the grand total exactly.".to_string());
    }

    tx.execute(
        "INSERT INTO counter_sales_cache (
            id, server_id, organization_id, client_id, user_id, idempotency_key,
            slip_number, provisional_slip_number, status,
            retail_gross_centavos, retail_vat_exempt_centavos, retail_discount_centavos,
            retail_net_centavos, service_settlement_centavos, grand_total_centavos,
            total_paid_centavos, change_centavos, discount_type, discount_value,
            osca_pwd_id, tax_status_snapshot, notes, completed_at,
            voided_at, voided_by, void_reason, sync_status, updated_at
         ) VALUES (
            ?1, NULL, ?2, ?3, ?4, ?5,
            NULL, ?6, 'completed',
            ?7, ?8, ?9,
            ?10, ?11, ?12,
            ?13, ?14, ?15, ?16,
            ?17, ?18, ?19, ?20,
            NULL, NULL, NULL, 'pending', ?20
         )",
        params![
            local_sale_id,
            organization_id,
            client_id,
            user_id,
            idempotency_key,
            provisional_slip_number,
            retail_gross_centavos,
            calc.vat_exempt_amount_centavos,
            calc.discount_amount_centavos,
            calc.net_amount_centavos,
            service_settlement_centavos,
            grand_total_centavos,
            total_applied,
            total_change,
            calc.discount_type,
            calc.discount_value,
            osca_pwd_id,
            tax_status_snapshot,
            notes,
            now
        ],
    )
    .map_err(|err| format!("Failed inserting counter_sales_cache row: {err}"))?;

    for item in &resolved_items {
        tx.execute(
            "INSERT INTO counter_sale_items_cache (
                id, counter_sale_id, item_type, product_id, service_record_id,
                description, sku_snapshot, unit_snapshot, quantity,
                unit_price_centavos, unit_cost_centavos, line_total_centavos
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            params![
                item.item_id,
                local_sale_id,
                item.item_type,
                item.product_id,
                item.service_record_id,
                item.description,
                item.sku_snapshot,
                item.unit_snapshot,
                item.quantity,
                item.unit_price_centavos,
                item.unit_cost_centavos,
                item.line_total_centavos
            ],
        )
        .map_err(|err| format!("Failed inserting counter_sale_items_cache row: {err}"))?;
    }

    for pay in &resolved_payments {
        tx.execute(
            "INSERT INTO counter_sale_payments_cache (
                id, counter_sale_id, method, amount_centavos,
                tendered_centavos, change_centavos, reference_no
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                pay.id,
                local_sale_id,
                pay.method,
                pay.amount_centavos,
                pay.tendered_centavos,
                pay.change_centavos,
                pay.reference_no
            ],
        )
        .map_err(|err| format!("Failed inserting counter_sale_payments_cache row: {err}"))?;
    }

    // Deduct tracked inventory locally without enqueueing separate inventory_movement outbox entries.
    for item in &resolved_items {
        if item.item_type != "product" || !item.track_inventory {
            continue;
        }
        let Some(pid) = item.product_id.as_deref() else {
            continue;
        };
        let current_stock: i64 = tx
            .query_row(
                "SELECT stock_on_hand FROM products_cache WHERE id = ?1",
                params![pid],
                |r| r.get(0),
            )
            .map_err(|err| format!("Failed reading product stock: {err}"))?;
        let new_balance = current_stock - item.quantity;

        tx.execute(
            "UPDATE products_cache SET stock_on_hand = ?1, updated_at = ?2 WHERE id = ?3",
            params![new_balance, now, pid],
        )
        .map_err(|err| format!("Failed deducting product stock: {err}"))?;

        let mov_id = Uuid::new_v4().to_string();
        let mov_key = format!("sale:{local_sale_id}:{}", item.item_id);
        let mov_note = format!("Counter Checkout {provisional_slip_number}");

        tx.execute(
            "INSERT INTO inventory_movements_cache (
                id, server_id, organization_id, product_id, user_id, actor_name,
                idempotency_key, type, quantity_delta, balance_after,
                unit_cost_centavos, reference_type, reference_id, notes,
                occurred_at, sync_status
             ) VALUES (?1, NULL, ?2, ?3, ?4, ?5, ?6, 'sale', ?7, ?8, ?9, 'counter_sale', ?10, ?11, ?12, 'pending')",
            params![
                mov_id,
                organization_id,
                pid,
                user_id,
                actor_name,
                mov_key,
                -item.quantity,
                new_balance,
                item.unit_cost_centavos,
                local_sale_id,
                mov_note,
                now
            ],
        )
        .map_err(|err| format!("Failed inserting local sale inventory movement: {err}"))?;
    }

    // Create local confirmed linked payments for settled visits without separate payment outbox entries.
    let primary_payment = resolved_payments
        .iter()
        .max_by_key(|p| p.amount_centavos)
        .unwrap();
    let payer_type = if primary_payment.method == "hmo" {
        "third_party"
    } else {
        "client"
    };
    let payer_name = if payer_type == "third_party" {
        Some(
            primary_payment
                .reference_no
                .clone()
                .unwrap_or_else(|| "HMO".to_string()),
        )
    } else {
        None
    };

    for item in &resolved_items {
        if item.item_type != "service_record" {
            continue;
        }
        let (Some(sr_id), Some(sr_client_id)) = (
            item.service_record_id.as_deref(),
            item.sr_client_id.as_deref(),
        ) else {
            continue;
        };
        let pay_id = Uuid::new_v4().to_string();
        tx.execute(
            "INSERT INTO payments_cache (
                id, service_record_id, counter_sale_id, client_id, amount_centavos,
                currency, method, status, payer_type, payer_name, provider_reference,
                provisional_receipt_no, official_receipt_no, paid_at, sync_state, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'confirmed', ?8, ?9, ?10, ?11, NULL, ?12, 'pending', ?12)",
            params![
                pay_id,
                sr_id,
                local_sale_id,
                sr_client_id,
                item.line_total_centavos,
                currency,
                primary_payment.method,
                payer_type,
                payer_name,
                primary_payment.reference_no,
                provisional_slip_number,
                now
            ],
        )
        .map_err(|err| format!("Failed inserting local linked payment: {err}"))?;
    }

    // Enqueue exactly ONE counter_sale.create operation in sync_outbox.
    let outbox_payload = json!({
        "client_id": client_id,
        "items": wire_items,
        "discount_type": calc.discount_type,
        "discount_value": calc.discount_value,
        "osca_pwd_id": osca_pwd_id,
        "notes": notes,
        "payments": wire_payments,
    });
    let outbox_id = Uuid::new_v4().to_string();
    let payload_json = serde_json::to_string(&outbox_payload)
        .map_err(|err| format!("Serialize counter_sale outbox payload: {err}"))?;

    tx.execute(
        "INSERT INTO sync_outbox (
            id, idempotency_key, entity_type, entity_id, action,
            payload_json, status, retry_count, error_code, last_error,
            conflict_payload_json, created_at, updated_at
         ) VALUES (?1, ?2, 'counter_sale', ?3, 'create', ?4, 'pending', 0, NULL, NULL, NULL, ?5, ?5)",
        params![outbox_id, idempotency_key, local_sale_id, payload_json, now],
    )
    .map_err(|err| format!("Failed inserting counter_sale outbox row: {err}"))?;

    let created = load_counter_sale_by_id_tx(&tx, &local_sale_id, actor_name.as_deref())?;

    tx.commit()
        .map_err(|err| format!("Failed committing create_local_counter_sale transaction: {err}"))?;

    Ok(created)
}

pub fn void_local_counter_sale(
    conn: &mut Connection,
    input: VoidCounterSaleInput,
) -> Result<CounterSaleRecord, String> {
    let clean_reason: String = input.reason.trim().chars().take(500).collect();
    if clean_reason.is_empty() {
        return Err("Please enter a reason for voiding this slip.".to_string());
    }

    let now = Utc::now().to_rfc3339();
    let user_id = clean_opt(input.user_id.as_deref());
    let actor_name = clean_opt(input.actor_name.as_deref());

    let tx = conn
        .transaction()
        .map_err(|err| format!("Failed starting void_local_counter_sale transaction: {err}"))?;

    check_void_permission_tx(&tx)?;

    struct CounterSaleVoidRow {
        organization_id: String,
        server_id: Option<String>,
        status: String,
        slip_number: Option<String>,
        provisional_slip_number: Option<String>,
    }

    let sale = tx
        .query_row(
            "SELECT organization_id, server_id, status, slip_number, provisional_slip_number
             FROM counter_sales_cache WHERE id = ?1",
            params![input.sale_id],
            |r| {
                Ok(CounterSaleVoidRow {
                    organization_id: r.get(0)?,
                    server_id: r.get(1)?,
                    status: r.get(2)?,
                    slip_number: r.get(3)?,
                    provisional_slip_number: r.get(4)?,
                })
            },
        )
        .optional()
        .map_err(|err| format!("Failed loading counter sale for void: {err}"))?
        .ok_or_else(|| "Counter slip not found in local database.".to_string())?;

    let organization_id = sale.organization_id;
    let server_id = sale.server_id;
    let status = sale.status;
    let slip_number = sale.slip_number;
    let provisional_slip_number = sale.provisional_slip_number;

    if status == "voided" {
        return Err("This slip has already been voided.".to_string());
    }

    tx.execute(
        "UPDATE counter_sales_cache
         SET status = 'voided',
             voided_at = ?1,
             voided_by = ?2,
             void_reason = ?3,
             sync_status = 'pending',
             updated_at = ?1
         WHERE id = ?4",
        params![now, user_id, clean_reason, input.sale_id],
    )
    .map_err(|err| format!("Failed marking counter sale voided: {err}"))?;

    let slip_label = slip_number
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .or(provisional_slip_number.as_deref())
        .unwrap_or(&input.sale_id)
        .to_string();

    // Restock tracked product items locally.
    let mut item_stmt = tx
        .prepare(
            "SELECT id, product_id, quantity, unit_cost_centavos
             FROM counter_sale_items_cache
             WHERE counter_sale_id = ?1 AND item_type = 'product' AND product_id IS NOT NULL",
        )
        .map_err(|err| format!("Failed querying counter sale items for restock: {err}"))?;

    let items: Vec<(String, String, i64, i64)> = item_stmt
        .query_map(params![input.sale_id], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
        })
        .map_err(|err| format!("Failed mapping counter sale items: {err}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|err| format!("Failed reading counter sale item: {err}"))?;
    drop(item_stmt);

    for (item_id, product_id, quantity, unit_cost_centavos) in items {
        let prod_row: Option<(i64, i64)> = tx
            .query_row(
                "SELECT track_inventory, stock_on_hand FROM products_cache WHERE id = ?1",
                params![product_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(|err| format!("Failed loading product for restock: {err}"))?;

        let Some((track_raw, current_stock)) = prod_row else {
            continue;
        };
        if track_raw == 0 {
            continue;
        }

        let new_balance = current_stock + quantity;
        tx.execute(
            "UPDATE products_cache SET stock_on_hand = ?1, updated_at = ?2 WHERE id = ?3",
            params![new_balance, now, product_id],
        )
        .map_err(|err| format!("Failed restocking product: {err}"))?;

        let mov_id = Uuid::new_v4().to_string();
        let mov_key = format!("void:{}:{item_id}", input.sale_id);
        let mov_note = format!("Void {slip_label}: {clean_reason}");

        tx.execute(
            "INSERT INTO inventory_movements_cache (
                id, server_id, organization_id, product_id, user_id, actor_name,
                idempotency_key, type, quantity_delta, balance_after,
                unit_cost_centavos, reference_type, reference_id, notes,
                occurred_at, sync_status
             ) VALUES (?1, NULL, ?2, ?3, ?4, ?5, ?6, 'void_restock', ?7, ?8, ?9, 'counter_sale_void', ?10, ?11, ?12, 'pending')",
            params![
                mov_id,
                organization_id,
                product_id,
                user_id,
                actor_name,
                mov_key,
                quantity,
                new_balance,
                unit_cost_centavos,
                input.sale_id,
                mov_note,
                now
            ],
        )
        .map_err(|err| format!("Failed inserting void_restock movement: {err}"))?;
    }

    // Void linked service-record payments locally.
    tx.execute(
        "UPDATE payments_cache
         SET status = 'voided', updated_at = ?1
         WHERE counter_sale_id = ?2 AND status != 'voided'",
        params![now, input.sale_id],
    )
    .map_err(|err| format!("Failed voiding linked payments: {err}"))?;

    let target_id = server_id.unwrap_or_else(|| input.sale_id.clone());
    let void_payload = json!({
        "counter_sale_id": target_id,
        "reason": clean_reason,
    });
    enqueue_tx(&tx, "counter_sale", &target_id, "void", &void_payload, &now)?;

    let voided = load_counter_sale_by_id_tx(&tx, &input.sale_id, actor_name.as_deref())?;

    tx.commit()
        .map_err(|err| format!("Failed committing void_local_counter_sale transaction: {err}"))?;

    Ok(voided)
}
