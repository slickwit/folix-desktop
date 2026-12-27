use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension, Transaction};
use serde_json::{json, Value};
use uuid::Uuid;

use super::models::{
    AppointmentRecord, ClientRecord, CreateAppointmentInput, CreateClientInput,
    CreatePaymentInput, CreateServiceRecordInput, InventoryMovementRecord, PaymentRow,
    RecordInventoryMovementInput, ServiceRecordRow, UpdateAppointmentStatusInput,
    UpdateClientInput,
};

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
