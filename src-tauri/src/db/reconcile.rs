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

fn json_i64_opt(value: &Value, key: &str) -> Option<i64> {
    value.get(key).and_then(|v| v.as_i64())
}

fn json_f64_opt(value: &Value, key: &str) -> Option<f64> {
    value.get(key).and_then(|v| v.as_f64())
}

fn resolve_org_id_tx(tx: &Transaction<'_>) -> String {
    tx.query_row("SELECT id FROM organization_cache LIMIT 1", [], |row| {
        row.get::<_, String>(0)
    })
    .optional()
    .unwrap_or(None)
    .unwrap_or_default()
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
    let counter_sale_id = json_str(p, "counter_sale_id");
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
            id, service_record_id, counter_sale_id, client_id, amount_centavos, currency, method,
            status, payer_type, payer_name, provider_reference, provisional_receipt_no,
            official_receipt_no, paid_at, sync_state, updated_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, 'synced', ?15)
         ON CONFLICT(id) DO UPDATE SET
            service_record_id = excluded.service_record_id,
            counter_sale_id = excluded.counter_sale_id,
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
            id, service_record_id, counter_sale_id, client_id, amount_centavos, currency, method,
            status, payer_type, payer_name, provider_reference, provisional_receipt_no,
            official_receipt_no, paid_at, sync_state, updated_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, 'synced', ?15)
         ON CONFLICT(id) DO UPDATE SET
            service_record_id = excluded.service_record_id,
            counter_sale_id = excluded.counter_sale_id,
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
            counter_sale_id,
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

fn upsert_product_tx(
    tx: &Transaction<'_>,
    org_id: &str,
    p: &Value,
    force_stock_update: bool,
) -> Result<(), String> {
    let id = json_str(p, "id").ok_or_else(|| "Product payload missing id.".to_string())?;
    let name = json_str(p, "name").unwrap_or_default();
    let sku = json_str(p, "sku");
    let barcode = json_str(p, "barcode");
    let category = json_str(p, "category");
    let unit = json_str(p, "unit").unwrap_or_else(|| "pcs".to_string());
    let cost_price_centavos = json_i64_opt(p, "cost_price_centavos");
    let selling_price_centavos = json_i64(p, "selling_price_centavos");
    let track_inventory = if json_bool(p, "track_inventory", true) {
        1
    } else {
        0
    };
    let stock_on_hand = json_i64(p, "stock_on_hand");
    let low_stock_threshold = json_i64(p, "low_stock_threshold");
    let is_active = if json_bool(p, "is_active", true) {
        1
    } else {
        0
    };
    let notes = json_str(p, "notes");
    let updated_at = json_str(p, "updated_at").unwrap_or_else(|| Utc::now().to_rfc3339());

    let effective_stock = if !force_stock_update {
        let has_pending_movement: bool = tx
            .query_row(
                "SELECT EXISTS(
                    SELECT 1 FROM inventory_movements_cache
                    WHERE product_id = ?1 AND sync_status = 'pending'
                )",
                params![id],
                |row| row.get(0),
            )
            .unwrap_or(false);

        if has_pending_movement {
            tx.query_row(
                "SELECT stock_on_hand FROM products_cache WHERE id = ?1",
                params![id],
                |row| row.get(0),
            )
            .optional()
            .unwrap_or(None)
            .unwrap_or(stock_on_hand)
        } else {
            stock_on_hand
        }
    } else {
        stock_on_hand
    };

    tx.execute(
        "INSERT INTO products_cache (
            id, organization_id, name, sku, barcode, category, unit,
            cost_price_centavos, selling_price_centavos, track_inventory,
            stock_on_hand, low_stock_threshold, is_active, notes, updated_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)
         ON CONFLICT(id) DO UPDATE SET
            organization_id = CASE WHEN excluded.organization_id != '' THEN excluded.organization_id ELSE products_cache.organization_id END,
            name = excluded.name,
            sku = excluded.sku,
            barcode = excluded.barcode,
            category = excluded.category,
            unit = excluded.unit,
            cost_price_centavos = excluded.cost_price_centavos,
            selling_price_centavos = excluded.selling_price_centavos,
            track_inventory = excluded.track_inventory,
            stock_on_hand = excluded.stock_on_hand,
            low_stock_threshold = excluded.low_stock_threshold,
            is_active = excluded.is_active,
            notes = excluded.notes,
            updated_at = excluded.updated_at",
        params![
            id,
            org_id,
            name,
            sku,
            barcode,
            category,
            unit,
            cost_price_centavos,
            selling_price_centavos,
            track_inventory,
            effective_stock,
            low_stock_threshold,
            is_active,
            notes,
            updated_at
        ],
    )
    .map_err(|err| format!("Failed upserting products_cache: {err}"))?;

    Ok(())
}

fn upsert_inventory_movement_tx(
    tx: &Transaction<'_>,
    org_id: &str,
    m: &Value,
    local_id_hint: Option<&str>,
) -> Result<(), String> {
    let server_id = json_str(m, "id").ok_or_else(|| "Movement payload missing id.".to_string())?;
    let product_id = json_str(m, "product_id").unwrap_or_default();
    let user_id = json_str(m, "user_id");
    let idempotency_key =
        json_str(m, "idempotency_key").unwrap_or_else(|| format!("srv-{server_id}"));
    let movement_type = json_str(m, "type").unwrap_or_else(|| "adjustment".to_string());
    let quantity_delta = json_i64(m, "quantity_delta");
    let balance_after = json_i64(m, "balance_after");
    let unit_cost_centavos = json_i64_opt(m, "unit_cost_centavos");
    let reference_type = json_str(m, "reference_type");
    let reference_id = json_str(m, "reference_id");
    let notes = json_str(m, "notes");
    let occurred_at = json_str(m, "occurred_at")
        .or_else(|| json_str(m, "created_at"))
        .unwrap_or_else(|| Utc::now().to_rfc3339());

    // Prefer updating the existing local row by idempotency_key or local_id_hint
    let updated_by_key = tx
        .execute(
            "UPDATE inventory_movements_cache
             SET server_id = ?1,
                 organization_id = CASE WHEN ?2 != '' THEN ?2 ELSE organization_id END,
                 product_id = ?3,
                 user_id = COALESCE(?4, user_id),
                 type = ?5,
                 quantity_delta = ?6,
                 balance_after = ?7,
                 unit_cost_centavos = COALESCE(?8, unit_cost_centavos),
                 reference_type = COALESCE(?9, reference_type),
                 reference_id = COALESCE(?10, reference_id),
                 notes = COALESCE(?11, notes),
                 occurred_at = ?12,
                 sync_status = 'synced'
             WHERE idempotency_key = ?13",
            params![
                server_id,
                org_id,
                product_id,
                user_id,
                movement_type,
                quantity_delta,
                balance_after,
                unit_cost_centavos,
                reference_type,
                reference_id,
                notes,
                occurred_at,
                idempotency_key
            ],
        )
        .map_err(|err| format!("Failed updating inventory_movements_cache by key: {err}"))?;

    if updated_by_key > 0 {
        return Ok(());
    }

    if let Some(hint) = local_id_hint {
        let updated_by_id = tx
            .execute(
                "UPDATE inventory_movements_cache
                 SET server_id = ?1,
                     balance_after = ?2,
                     sync_status = 'synced',
                     occurred_at = ?3
                 WHERE id = ?4",
                params![server_id, balance_after, occurred_at, hint],
            )
            .map_err(|err| format!("Failed updating inventory_movements_cache by id: {err}"))?;
        if updated_by_id > 0 {
            return Ok(());
        }
    }

    tx.execute(
        "INSERT INTO inventory_movements_cache (
            id, server_id, organization_id, product_id, user_id, actor_name,
            idempotency_key, type, quantity_delta, balance_after,
            unit_cost_centavos, reference_type, reference_id, notes,
            occurred_at, sync_status
         ) VALUES (?1, ?1, ?2, ?3, ?4, NULL, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, 'synced')
         ON CONFLICT(id) DO UPDATE SET
            server_id = excluded.server_id,
            balance_after = excluded.balance_after,
            sync_status = 'synced'",
        params![
            server_id,
            org_id,
            product_id,
            user_id,
            idempotency_key,
            movement_type,
            quantity_delta,
            balance_after,
            unit_cost_centavos,
            reference_type,
            reference_id,
            notes,
            occurred_at
        ],
    )
    .map_err(|err| format!("Failed inserting inventory_movements_cache: {err}"))?;

    Ok(())
}

fn upsert_counter_sale_tx(
    tx: &Transaction<'_>,
    org_id: &str,
    s: &Value,
    local_id_hint: Option<&str>,
    force_synced: bool,
) -> Result<(), String> {
    let server_id = json_str(s, "id").ok_or_else(|| "Counter sale payload missing id.".to_string())?;
    let client_id = json_str(s, "client_id");
    let user_id = json_str(s, "user_id");
    let idempotency_key = json_str(s, "idempotency_key");
    let slip_number = json_str(s, "slip_number");
    let status = json_str(s, "status").unwrap_or_else(|| "completed".to_string());
    let retail_gross_centavos = json_i64(s, "retail_gross_centavos");
    let retail_vat_exempt_centavos = json_i64(s, "retail_vat_exempt_centavos");
    let retail_discount_centavos = json_i64(s, "retail_discount_centavos");
    let retail_net_centavos = json_i64(s, "retail_net_centavos");
    let service_settlement_centavos = json_i64(s, "service_settlement_centavos");
    let grand_total_centavos = json_i64(s, "grand_total_centavos");
    let total_paid_centavos = json_i64(s, "total_paid_centavos");
    let change_centavos = json_i64(s, "change_centavos");
    let discount_type = json_str(s, "discount_type").unwrap_or_else(|| "none".to_string());
    let discount_value = json_f64_opt(s, "discount_value");
    let osca_pwd_id = json_str(s, "osca_pwd_id");
    let tax_status_snapshot =
        json_str(s, "tax_status_snapshot").unwrap_or_else(|| "non_vat".to_string());
    let notes = json_str(s, "notes");
    let completed_at = json_str(s, "completed_at").unwrap_or_else(|| Utc::now().to_rfc3339());
    let voided_at = json_str(s, "voided_at");
    let voided_by = json_str(s, "voided_by");
    let void_reason = json_str(s, "void_reason");
    let updated_at = json_str(s, "updated_at").unwrap_or_else(|| completed_at.clone());

    if !force_synced {
        let local_pending: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM counter_sales_cache WHERE id = ?1 AND sync_status = 'pending')",
                params![server_id],
                |row| row.get(0),
            )
            .unwrap_or(false);
        if local_pending {
            return Ok(());
        }
    }

    let mut preserved_prov: Option<String> = None;
    if let Some(hint) = local_id_hint {
        preserved_prov = tx
            .query_row(
                "SELECT provisional_slip_number FROM counter_sales_cache WHERE id = ?1",
                params![hint],
                |row| row.get::<_, Option<String>>(0),
            )
            .optional()
            .unwrap_or(None)
            .flatten();

        if hint != server_id {
            let _ = tx.execute(
                "DELETE FROM counter_sale_items_cache WHERE counter_sale_id = ?1",
                params![hint],
            );
            let _ = tx.execute(
                "DELETE FROM counter_sale_payments_cache WHERE counter_sale_id = ?1",
                params![hint],
            );
            let _ = tx.execute("DELETE FROM counter_sales_cache WHERE id = ?1", params![hint]);
        }
    }

    if preserved_prov.is_none()
        && let Some(key) = idempotency_key.as_deref()
    {
        preserved_prov = tx
            .query_row(
                "SELECT provisional_slip_number FROM counter_sales_cache WHERE idempotency_key = ?1",
                params![key],
                |row| row.get::<_, Option<String>>(0),
            )
            .optional()
            .unwrap_or(None)
            .flatten();

        let _ = tx.execute(
            "DELETE FROM counter_sales_cache WHERE idempotency_key = ?1 AND id != ?2",
            params![key, server_id],
        );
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
            ?1, ?1, ?2, ?3, ?4, ?5,
            ?6, ?7, ?8,
            ?9, ?10, ?11,
            ?12, ?13, ?14,
            ?15, ?16, ?17, ?18,
            ?19, ?20, ?21, ?22,
            ?23, ?24, ?25, 'synced', ?26
         )
         ON CONFLICT(id) DO UPDATE SET
            server_id = excluded.server_id,
            organization_id = CASE WHEN excluded.organization_id != '' THEN excluded.organization_id ELSE counter_sales_cache.organization_id END,
            client_id = excluded.client_id,
            user_id = excluded.user_id,
            idempotency_key = COALESCE(excluded.idempotency_key, counter_sales_cache.idempotency_key),
            slip_number = excluded.slip_number,
            provisional_slip_number = COALESCE(counter_sales_cache.provisional_slip_number, excluded.provisional_slip_number),
            status = excluded.status,
            retail_gross_centavos = excluded.retail_gross_centavos,
            retail_vat_exempt_centavos = excluded.retail_vat_exempt_centavos,
            retail_discount_centavos = excluded.retail_discount_centavos,
            retail_net_centavos = excluded.retail_net_centavos,
            service_settlement_centavos = excluded.service_settlement_centavos,
            grand_total_centavos = excluded.grand_total_centavos,
            total_paid_centavos = excluded.total_paid_centavos,
            change_centavos = excluded.change_centavos,
            discount_type = excluded.discount_type,
            discount_value = excluded.discount_value,
            osca_pwd_id = excluded.osca_pwd_id,
            tax_status_snapshot = excluded.tax_status_snapshot,
            notes = excluded.notes,
            completed_at = excluded.completed_at,
            voided_at = excluded.voided_at,
            voided_by = excluded.voided_by,
            void_reason = excluded.void_reason,
            sync_status = 'synced',
            updated_at = excluded.updated_at",
        params![
            server_id,
            org_id,
            client_id,
            user_id,
            idempotency_key,
            slip_number,
            preserved_prov,
            status,
            retail_gross_centavos,
            retail_vat_exempt_centavos,
            retail_discount_centavos,
            retail_net_centavos,
            service_settlement_centavos,
            grand_total_centavos,
            total_paid_centavos,
            change_centavos,
            discount_type,
            discount_value,
            osca_pwd_id,
            tax_status_snapshot,
            notes,
            completed_at,
            voided_at,
            voided_by,
            void_reason,
            updated_at
        ],
    )
    .map_err(|err| format!("Failed upserting counter_sales_cache: {err}"))?;

    tx.execute(
        "DELETE FROM counter_sale_items_cache WHERE counter_sale_id = ?1",
        params![server_id],
    )
    .map_err(|err| format!("Failed clearing counter_sale_items_cache: {err}"))?;

    if let Some(items) = s.get("items").and_then(|v| v.as_array()) {
        for item in items {
            let Some(item_id) = json_str(item, "id") else {
                continue;
            };
            tx.execute(
                "INSERT INTO counter_sale_items_cache (
                    id, counter_sale_id, item_type, product_id, service_record_id,
                    description, sku_snapshot, unit_snapshot, quantity,
                    unit_price_centavos, unit_cost_centavos, line_total_centavos
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
                params![
                    item_id,
                    server_id,
                    json_str(item, "item_type").unwrap_or_else(|| "product".to_string()),
                    json_str(item, "product_id"),
                    json_str(item, "service_record_id"),
                    json_str(item, "description").unwrap_or_default(),
                    json_str(item, "sku_snapshot"),
                    json_str(item, "unit_snapshot"),
                    json_i64(item, "quantity").max(1),
                    json_i64(item, "unit_price_centavos"),
                    json_i64(item, "unit_cost_centavos"),
                    json_i64(item, "line_total_centavos")
                ],
            )
            .map_err(|err| format!("Failed inserting counter_sale_items_cache: {err}"))?;
        }
    }

    tx.execute(
        "DELETE FROM counter_sale_payments_cache WHERE counter_sale_id = ?1",
        params![server_id],
    )
    .map_err(|err| format!("Failed clearing counter_sale_payments_cache: {err}"))?;

    if let Some(payments) = s.get("payments").and_then(|v| v.as_array()) {
        for pay in payments {
            let Some(pay_id) = json_str(pay, "id") else {
                continue;
            };
            tx.execute(
                "INSERT INTO counter_sale_payments_cache (
                    id, counter_sale_id, method, amount_centavos,
                    tendered_centavos, change_centavos, reference_no
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    pay_id,
                    server_id,
                    json_str(pay, "method").unwrap_or_else(|| "cash".to_string()),
                    json_i64(pay, "amount_centavos"),
                    json_i64_opt(pay, "tendered_centavos"),
                    json_i64(pay, "change_centavos"),
                    json_str(pay, "reference_no")
                ],
            )
            .map_err(|err| format!("Failed inserting counter_sale_payments_cache: {err}"))?;
        }
    }

    Ok(())
}

pub fn apply_bootstrap_payload(
    conn: &mut Connection,
    payload: BootstrapPayload,
) -> Result<(), String> {
    let tx = conn
        .transaction()
        .map_err(|err| format!("Failed starting bootstrap transaction: {err}"))?;

    if let Some(org) = &payload.organization
        && !org.is_null()
    {
        upsert_org_tx(&tx, org)?;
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

    let org_id = resolve_org_id_tx(&tx);

    for prod in &payload.products {
        upsert_product_tx(&tx, &org_id, prod, false)?;
    }

    for sale in &payload.counter_sales {
        upsert_counter_sale_tx(&tx, &org_id, sale, None, false)?;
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
    for id in &payload.deleted_ids.products {
        let has_pending_movement: bool = tx
            .query_row(
                "SELECT EXISTS(
                    SELECT 1 FROM inventory_movements_cache
                    WHERE product_id = ?1 AND sync_status = 'pending'
                )",
                params![id],
                |row| row.get(0),
            )
            .unwrap_or(false);

        if has_pending_movement {
            tx.execute(
                "UPDATE products_cache SET is_active = 0 WHERE id = ?1",
                params![id],
            )
            .map_err(|err| format!("Failed deactivating product {id}: {err}"))?;
        } else {
            tx.execute("DELETE FROM products_cache WHERE id = ?1", params![id])
                .map_err(|err| format!("Failed deleting product {id}: {err}"))?;
        }
    }
    for id in &payload.deleted_ids.counter_sales {
        tx.execute(
            "DELETE FROM counter_sale_items_cache WHERE counter_sale_id = ?1 AND EXISTS(SELECT 1 FROM counter_sales_cache WHERE id = ?1 AND sync_status != 'pending')",
            params![id],
        )
        .map_err(|err| format!("Failed deleting counter_sale_items {id}: {err}"))?;
        tx.execute(
            "DELETE FROM counter_sale_payments_cache WHERE counter_sale_id = ?1 AND EXISTS(SELECT 1 FROM counter_sales_cache WHERE id = ?1 AND sync_status != 'pending')",
            params![id],
        )
        .map_err(|err| format!("Failed deleting counter_sale_payments {id}: {err}"))?;
        tx.execute(
            "DELETE FROM counter_sales_cache WHERE id = ?1 AND sync_status != 'pending'",
            params![id],
        )
        .map_err(|err| format!("Failed deleting counter_sale {id}: {err}"))?;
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
            tx.execute(
                "UPDATE counter_sales_cache SET client_id = ?1 WHERE client_id = ?2",
                params![server_id, local_id],
            )
            .map_err(|err| format!("Failed remapping counter_sales client_id: {err}"))?;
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
            tx.execute(
                "UPDATE counter_sale_items_cache SET service_record_id = ?1 WHERE service_record_id = ?2",
                params![server_id, local_id],
            )
            .map_err(|err| format!("Failed remapping counter_sale_items service_record_id: {err}"))?;
        }
        "payment" => {
            tx.execute(
                "UPDATE payments_cache SET id = ?1 WHERE id = ?2",
                params![server_id, local_id],
            )
            .map_err(|err| format!("Failed remapping payment PK: {err}"))?;
        }
        "counter_sale" => {
            tx.execute(
                "UPDATE counter_sales_cache SET id = ?1, server_id = ?1 WHERE id = ?2",
                params![server_id, local_id],
            )
            .map_err(|err| format!("Failed remapping counter_sale PK: {err}"))?;
            tx.execute(
                "UPDATE counter_sale_items_cache SET counter_sale_id = ?1 WHERE counter_sale_id = ?2",
                params![server_id, local_id],
            )
            .map_err(|err| format!("Failed remapping counter_sale_items counter_sale_id: {err}"))?;
            tx.execute(
                "UPDATE counter_sale_payments_cache SET counter_sale_id = ?1 WHERE counter_sale_id = ?2",
                params![server_id, local_id],
            )
            .map_err(|err| format!("Failed remapping counter_sale_payments counter_sale_id: {err}"))?;
            tx.execute(
                "UPDATE payments_cache SET counter_sale_id = ?1 WHERE counter_sale_id = ?2",
                params![server_id, local_id],
            )
            .map_err(|err| format!("Failed remapping payments counter_sale_id: {err}"))?;
            tx.execute(
                "UPDATE inventory_movements_cache
                 SET reference_id = ?1
                 WHERE reference_type IN ('counter_sale', 'counter_sale_void')
                   AND reference_id = ?2",
                params![server_id, local_id],
            )
            .map_err(|err| {
                format!("Failed remapping inventory_movements reference_id: {err}")
            })?;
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
        "counter_sale" => Some("counter_sale_id"),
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
        if let Ok(mut parsed) = serde_json::from_str::<Value>(&row_payload_json) {
            let mut payload_changed = false;
            if let Some(field) = fk_field
                && let Some(obj) = parsed.as_object_mut()
                && obj.get(field).and_then(|v| v.as_str()) == Some(local_id)
            {
                obj.insert(field.to_string(), Value::String(server_id.to_string()));
                payload_changed = true;
            }
            if entity_type == "service_record"
                && row_entity_type == "counter_sale"
                && let Some(items) = parsed.get_mut("items").and_then(|v| v.as_array_mut())
            {
                for item in items {
                    if let Some(obj) = item.as_object_mut()
                        && obj.get("service_record_id").and_then(|v| v.as_str()) == Some(local_id)
                    {
                        obj.insert(
                            "service_record_id".to_string(),
                            Value::String(server_id.to_string()),
                        );
                        payload_changed = true;
                    }
                }
            }
            if payload_changed
                && let Ok(updated_json) = serde_json::to_string(&parsed)
            {
                new_payload_json = updated_json;
                changed = true;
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

                if let Some(server_id) = result.server_id.as_deref()
                    && !server_id.is_empty()
                    && result.local_id != server_id
                {
                    cascade_id_remap_tx(&tx, &result.entity_type, &result.local_id, server_id)?;
                }

                if let Some(record) = &result.record
                    && !record.is_null()
                {
                    let org_id = resolve_org_id_tx(&tx);
                    match result.entity_type.as_str() {
                        "client" => upsert_client_tx(&tx, record, true)?,
                        "appointment" => upsert_appointment_tx(&tx, record, true)?,
                        "service_record" => upsert_service_record_tx(&tx, record, true)?,
                        "payment" => upsert_payment_tx(&tx, record, true)?,
                        "inventory_movement" => {
                            if let Some(movement) =
                                record.get("movement").filter(|v| v.is_object())
                            {
                                upsert_inventory_movement_tx(
                                    &tx,
                                    &org_id,
                                    movement,
                                    Some(&result.local_id),
                                )?;
                            }
                            if let Some(product) =
                                record.get("product").filter(|v| v.is_object())
                            {
                                upsert_product_tx(&tx, &org_id, product, true)?;
                            }
                        }
                        "counter_sale" => {
                            let resolved_sale_id = result
                                .server_id
                                .as_deref()
                                .filter(|s| !s.is_empty())
                                .unwrap_or(&result.local_id);

                            let has_pending_void: bool = tx
                                .query_row(
                                    "SELECT EXISTS(
                                        SELECT 1 FROM sync_outbox
                                        WHERE entity_type = 'counter_sale'
                                          AND action = 'void'
                                          AND entity_id IN (?1, ?2)
                                          AND status IN ('pending', 'failed', 'conflict')
                                    )",
                                    params![result.local_id, resolved_sale_id],
                                    |row| row.get(0),
                                )
                                .unwrap_or(false);

                            let sale_is_voided = record
                                .get("counter_sale")
                                .and_then(|s| s.get("status"))
                                .and_then(|v| v.as_str())
                                == Some("voided");

                            if !has_pending_void {
                                if let Some(sale) =
                                    record.get("counter_sale").filter(|v| v.is_object())
                                {
                                    upsert_counter_sale_tx(
                                        &tx,
                                        &org_id,
                                        sale,
                                        Some(&result.local_id),
                                        true,
                                    )?;
                                }

                                // Replace provisional local linked payments with authoritative server rows.
                                tx.execute(
                                    "DELETE FROM payments_cache
                                     WHERE counter_sale_id IN (?1, ?2)
                                       AND sync_state = 'pending'",
                                    params![result.local_id, resolved_sale_id],
                                )
                                .map_err(|err| {
                                    format!("Failed clearing provisional linked payments: {err}")
                                })?;

                                if let Some(linked_payments) =
                                    record.get("linked_payments").and_then(|v| v.as_array())
                                {
                                    for pay in linked_payments {
                                        upsert_payment_tx(&tx, pay, true)?;
                                    }
                                }
                            } else {
                                // Keep local voided state & void_reason intact until pending void syncs.
                                let server_slip = record
                                    .get("counter_sale")
                                    .and_then(|s| json_str(s, "slip_number"));
                                if let Some(slip) = server_slip {
                                    let _ = tx.execute(
                                        "UPDATE counter_sales_cache SET slip_number = ?1 WHERE id = ?2",
                                        params![slip, resolved_sale_id],
                                    );
                                }
                            }

                            // Reconcile provisional local sale movements (keep void_restock pending if void hasn't synced).
                            tx.execute(
                                "UPDATE inventory_movements_cache
                                 SET sync_status = 'synced',
                                     reference_id = ?2
                                 WHERE reference_type = 'counter_sale'
                                   AND reference_id IN (?1, ?2)
                                   AND sync_status = 'pending'",
                                params![result.local_id, resolved_sale_id],
                            )
                            .map_err(|err| {
                                format!("Failed marking counter_sale movements synced: {err}")
                            })?;

                            if sale_is_voided && !has_pending_void {
                                tx.execute(
                                    "UPDATE inventory_movements_cache
                                     SET sync_status = 'synced',
                                         reference_id = ?2
                                     WHERE reference_type = 'counter_sale_void'
                                       AND reference_id IN (?1, ?2)
                                       AND sync_status = 'pending'",
                                    params![result.local_id, resolved_sale_id],
                                )
                                .map_err(|err| {
                                    format!("Failed marking counter_sale_void movements synced: {err}")
                                })?;
                            }

                            if !has_pending_void {
                                if let Some(restocked) =
                                    record.get("restocked_products").and_then(|v| v.as_array())
                                {
                                    for prod in restocked {
                                        upsert_product_tx(&tx, &org_id, prod, true)?;
                                    }
                                }
                                if let Some(warnings) =
                                    record.get("stock_warnings").and_then(|v| v.as_array())
                                {
                                    for warning in warnings {
                                        if let (Some(pid), Some(stock)) = (
                                            json_str(warning, "product_id"),
                                            json_i64_opt(warning, "stock_on_hand"),
                                        ) {
                                            tx.execute(
                                                "UPDATE products_cache SET stock_on_hand = ?1 WHERE id = ?2",
                                                params![stock, pid],
                                            )
                                            .map_err(|err| {
                                                format!("Failed applying stock warning balance for {pid}: {err}")
                                            })?;
                                        }
                                    }
                                }
                            }
                        }
                        _ => {}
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

                mark_entity_sync_state_tx(&tx, &result.entity_type, &result.local_id, "failed")?;
            }
        }
    }

    if let Some(ts) = server_time
        && !ts.trim().is_empty()
    {
        tx.execute(
            "INSERT INTO app_meta (key, value) VALUES ('last_synced_at', ?1)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![ts],
        )
        .map_err(|err| format!("Failed updating last_synced_at: {err}"))?;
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
    match entity_type {
        "client" => {
            tx.execute(
                "UPDATE clients_cache SET sync_state = ?1 WHERE id = ?2",
                params![sync_state, entity_id],
            )
            .map_err(|err| format!("Failed updating clients_cache sync_state: {err}"))?;
        }
        "appointment" => {
            tx.execute(
                "UPDATE appointments_cache SET sync_state = ?1 WHERE id = ?2",
                params![sync_state, entity_id],
            )
            .map_err(|err| format!("Failed updating appointments_cache sync_state: {err}"))?;
        }
        "service_record" => {
            tx.execute(
                "UPDATE service_records_cache SET sync_state = ?1 WHERE id = ?2",
                params![sync_state, entity_id],
            )
            .map_err(|err| format!("Failed updating service_records_cache sync_state: {err}"))?;
        }
        "payment" => {
            tx.execute(
                "UPDATE payments_cache SET sync_state = ?1 WHERE id = ?2",
                params![sync_state, entity_id],
            )
            .map_err(|err| format!("Failed updating payments_cache sync_state: {err}"))?;
        }
        "inventory_movement" => {
            tx.execute(
                "UPDATE inventory_movements_cache SET sync_status = ?1 WHERE id = ?2",
                params![sync_state, entity_id],
            )
            .map_err(|err| {
                format!("Failed updating inventory_movements_cache sync_status: {err}")
            })?;
        }
        "counter_sale" => {
            tx.execute(
                "UPDATE counter_sales_cache SET sync_status = ?1 WHERE id = ?2",
                params![sync_state, entity_id],
            )
            .map_err(|err| format!("Failed updating counter_sales_cache sync_status: {err}"))?;
        }
        _ => {}
    }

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
            "inventory_movement" => {
                tx.execute(
                    "DELETE FROM inventory_movements_cache WHERE id = ?1",
                    params![entity_id],
                )
                .map_err(|err| format!("Failed deleting conflicted inventory movement: {err}"))?;
            }
            "counter_sale" => {
                tx.execute(
                    "DELETE FROM payments_cache WHERE counter_sale_id = ?1 AND sync_state = 'pending'",
                    params![entity_id],
                )
                .map_err(|err| {
                    format!("Failed deleting conflicted counter sale linked payments: {err}")
                })?;
                tx.execute(
                    "DELETE FROM inventory_movements_cache
                     WHERE reference_type IN ('counter_sale', 'counter_sale_void')
                       AND reference_id = ?1
                       AND sync_status = 'pending'",
                    params![entity_id],
                )
                .map_err(|err| {
                    format!("Failed deleting conflicted counter sale movements: {err}")
                })?;
                tx.execute(
                    "DELETE FROM counter_sale_items_cache WHERE counter_sale_id = ?1",
                    params![entity_id],
                )
                .map_err(|err| format!("Failed deleting conflicted counter sale items: {err}"))?;
                tx.execute(
                    "DELETE FROM counter_sale_payments_cache WHERE counter_sale_id = ?1",
                    params![entity_id],
                )
                .map_err(|err| {
                    format!("Failed deleting conflicted counter sale payments: {err}")
                })?;
                tx.execute(
                    "DELETE FROM counter_sales_cache WHERE id = ?1",
                    params![entity_id],
                )
                .map_err(|err| format!("Failed deleting conflicted counter sale: {err}"))?;
            }
            _ => {}
        }
    } else {
        mark_entity_sync_state_tx(&tx, &entity_type, &entity_id, "synced")?;
    }

    if let Some(payload_str) = conflict_payload_json
        && let Ok(parsed) = serde_json::from_str::<Value>(&payload_str)
        && let Some(sr) = parsed.get("service_record").filter(|v| v.is_object())
    {
        upsert_service_record_tx(&tx, sr, true)?;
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

    #[test]
    fn v2_to_v3_migration_preserves_existing_rows_and_adds_retail_tables() {
        let mut conn = Connection::open_in_memory().expect("open in-memory db");
        conn.execute_batch(
            "CREATE TABLE schema_migrations (version INTEGER PRIMARY KEY, name TEXT NOT NULL, applied_at TEXT NOT NULL);
             CREATE TABLE app_meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
             CREATE TABLE clients_cache (id TEXT PRIMARY KEY, full_name TEXT NOT NULL, phone TEXT, email TEXT, pinned_alert TEXT, metadata_json TEXT NOT NULL DEFAULT '{}', sync_state TEXT NOT NULL DEFAULT 'synced', updated_at TEXT NOT NULL);
             CREATE TABLE payments_cache (id TEXT PRIMARY KEY, service_record_id TEXT NOT NULL, client_id TEXT NOT NULL, amount_centavos INTEGER NOT NULL DEFAULT 0, method TEXT NOT NULL, status TEXT NOT NULL DEFAULT 'confirmed', provisional_receipt_no TEXT, official_receipt_no TEXT, paid_at TEXT NOT NULL, sync_state TEXT NOT NULL DEFAULT 'synced', updated_at TEXT NOT NULL, currency TEXT NOT NULL DEFAULT 'PHP', payer_type TEXT NOT NULL DEFAULT 'client', payer_name TEXT, provider_reference TEXT);
             INSERT INTO schema_migrations VALUES (1, '001_initial_front_desk_schema', '2026-12-01T00:00:00Z');
             INSERT INTO schema_migrations VALUES (2, '002_sync_reconciliation_columns', '2026-12-15T00:00:00Z');
             INSERT INTO clients_cache (id, full_name, sync_state, updated_at) VALUES ('c-v2', 'Existing Client', 'synced', '2026-12-20T00:00:00Z');
             INSERT INTO payments_cache (id, service_record_id, client_id, amount_centavos, method, status, paid_at, sync_state, updated_at) VALUES ('p-v2', 'sr-1', 'c-v2', 50000, 'cash', 'confirmed', '2026-12-20T00:00:00Z', 'synced', '2026-12-20T00:00:00Z');",
        )
        .expect("seed v2 schema");

        run_migrations(&mut conn).expect("upgrade to v3");

        let client_name: String = conn
            .query_row("SELECT full_name FROM clients_cache WHERE id = 'c-v2'", [], |r| r.get(0))
            .expect("v2 client preserved");
        assert_eq!(client_name, "Existing Client");

        let sale_id_col: Option<String> = conn
            .query_row("SELECT counter_sale_id FROM payments_cache WHERE id = 'p-v2'", [], |r| r.get(0))
            .expect("counter_sale_id column exists");
        assert!(sale_id_col.is_none());

        for table in [
            "products_cache",
            "inventory_movements_cache",
            "counter_sales_cache",
            "counter_sale_items_cache",
            "counter_sale_payments_cache",
        ] {
            let exists: bool = conn
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1)",
                    params![table],
                    |r| r.get(0),
                )
                .expect("check retail table exists");
            assert!(exists, "Expected table {table} to exist after v3 migration");
        }
    }

    #[test]
    fn bootstrap_ingests_products_counter_sales_and_deletes_removed_products() {
        let mut conn = setup_db();

        let initial = BootstrapPayload {
            server_time: "2026-12-27T10:00:00Z".to_string(),
            is_delta: false,
            organization: Some(json!({
                "id": "org-retail",
                "name": "Glow Retail",
                "enabled_modules": ["retail_inventory", "counter_checkout"],
                "updated_at": "2026-12-27T10:00:00Z"
            })),
            providers: vec![],
            services: vec![],
            clients: vec![],
            appointments: vec![],
            service_records: vec![],
            payments: vec![json!({
                "id": "pay-linked",
                "service_record_id": "sr-1",
                "counter_sale_id": "sale-1",
                "client_id": "c-1",
                "amount_centavos": 50000,
                "method": "cash",
                "status": "confirmed",
                "paid_at": "2026-12-27T09:50:00Z",
                "updated_at": "2026-12-27T09:50:00Z"
            })],
            products: vec![
                json!({
                    "id": "prod-1",
                    "name": "Active Shampoo",
                    "sku": "SH-01",
                    "barcode": "480000000001",
                    "category": "Hair Care",
                    "unit": "bottle",
                    "cost_price_centavos": 12000,
                    "selling_price_centavos": 25000,
                    "track_inventory": true,
                    "stock_on_hand": 10,
                    "low_stock_threshold": 3,
                    "is_active": true,
                    "updated_at": "2026-12-27T09:55:00Z"
                }),
                json!({
                    "id": "prod-old",
                    "name": "Old Balm",
                    "selling_price_centavos": 10000,
                    "track_inventory": true,
                    "stock_on_hand": 2,
                    "low_stock_threshold": 1,
                    "is_active": true,
                    "updated_at": "2026-12-27T09:55:00Z"
                }),
            ],
            counter_sales: vec![json!({
                "id": "sale-1",
                "client_id": "c-1",
                "slip_number": "SLIP-20261227-0001",
                "status": "completed",
                "retail_gross_centavos": 25000,
                "retail_net_centavos": 25000,
                "service_settlement_centavos": 50000,
                "grand_total_centavos": 75000,
                "total_paid_centavos": 75000,
                "completed_at": "2026-12-27T09:50:00Z",
                "updated_at": "2026-12-27T09:50:00Z",
                "items": [{
                    "id": "si-1",
                    "item_type": "product",
                    "product_id": "prod-1",
                    "description": "Active Shampoo",
                    "quantity": 1,
                    "unit_price_centavos": 25000,
                    "unit_cost_centavos": 12000,
                    "line_total_centavos": 25000
                }],
                "payments": [{
                    "id": "sp-1",
                    "method": "cash",
                    "amount_centavos": 75000,
                    "tendered_centavos": 100000,
                    "change_centavos": 25000
                }]
            })],
            deleted_ids: Default::default(),
        };

        apply_bootstrap_payload(&mut conn, initial).expect("apply initial bootstrap");

        let linked_sale_id: Option<String> = conn
            .query_row(
                "SELECT counter_sale_id FROM payments_cache WHERE id = 'pay-linked'",
                [],
                |r| r.get(0),
            )
            .expect("read linked counter_sale_id");
        assert_eq!(linked_sale_id.as_deref(), Some("sale-1"));

        let item_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM counter_sale_items_cache WHERE counter_sale_id = 'sale-1'", [], |r| r.get(0))
            .expect("count sale items");
        assert_eq!(item_count, 1);

        // Delta removes prod-old
        let delta = BootstrapPayload {
            server_time: "2026-12-27T10:05:00Z".to_string(),
            is_delta: true,
            organization: None,
            providers: vec![],
            services: vec![],
            clients: vec![],
            appointments: vec![],
            service_records: vec![],
            payments: vec![],
            products: vec![],
            counter_sales: vec![],
            deleted_ids: crate::db::models::DeletedIdsPayload {
                products: vec!["prod-old".to_string()],
                ..Default::default()
            },
        };

        apply_bootstrap_payload(&mut conn, delta).expect("apply delta bootstrap");

        let prod_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM products_cache", [], |r| r.get(0))
            .expect("count remaining products");
        assert_eq!(prod_count, 1);
    }

    #[test]
    fn record_local_inventory_movement_validates_and_reconciles_retail_sync() {
        use crate::db::models::RecordInventoryMovementInput;
        use crate::db::mutations::record_local_inventory_movement;
        use crate::db::queries::get_product_detail;

        let mut conn = setup_db();
        conn.execute(
            "INSERT INTO products_cache (id, organization_id, name, sku, barcode, unit, cost_price_centavos, selling_price_centavos, track_inventory, stock_on_hand, low_stock_threshold, is_active, updated_at)
             VALUES
             ('prod-track', 'org-1', 'Serum', 'SR-1', '123456', 'bottle', 10000, 25000, 1, 5, 2, 1, '2026-12-27T00:00:00Z'),
             ('prod-untrack', 'org-1', 'Gift Bag', 'GB-1', NULL, 'pcs', 0, 5000, 0, 0, 0, 1, '2026-12-27T00:00:00Z')",
            [],
        )
        .expect("seed products");

        // Reject 0 delta
        assert!(record_local_inventory_movement(
            &mut conn,
            RecordInventoryMovementInput {
                product_id: "prod-track".to_string(),
                movement_type: "stock_in".to_string(),
                quantity_delta: 0,
                unit_cost_centavos: None,
                notes: None,
                occurred_at: None,
                actor_name: None,
                user_id: None,
            }
        )
        .is_err());

        // Reject untracked product
        assert!(record_local_inventory_movement(
            &mut conn,
            RecordInventoryMovementInput {
                product_id: "prod-untrack".to_string(),
                movement_type: "stock_in".to_string(),
                quantity_delta: 3,
                unit_cost_centavos: None,
                notes: None,
                occurred_at: None,
                actor_name: None,
                user_id: None,
            }
        )
        .is_err());

        // Reject negative manual adjustment
        assert!(record_local_inventory_movement(
            &mut conn,
            RecordInventoryMovementInput {
                product_id: "prod-track".to_string(),
                movement_type: "damage_shrinkage".to_string(),
                quantity_delta: -6,
                unit_cost_centavos: None,
                notes: Some("Broken bottles".to_string()),
                occurred_at: None,
                actor_name: None,
                user_id: None,
            }
        )
        .is_err());

        // Valid stock_in (+3 -> balance 8)
        let mov = record_local_inventory_movement(
            &mut conn,
            RecordInventoryMovementInput {
                product_id: "prod-track".to_string(),
                movement_type: "stock_in".to_string(),
                quantity_delta: 3,
                unit_cost_centavos: Some(11000),
                notes: Some("Supplier DR #12".to_string()),
                occurred_at: None,
                actor_name: Some("Staff".to_string()),
                user_id: Some("u-1".to_string()),
            },
        )
        .expect("record stock_in");

        assert_eq!(mov.balance_after, 8);
        assert_eq!(mov.sync_status, "pending");

        let detail = get_product_detail(&conn, "prod-track").expect("get detail");
        assert_eq!(detail.product.stock_on_hand, 8);
        assert_eq!(detail.movements.len(), 1);

        // Reconcile movement with authoritative server balance
        apply_sync_results(
            &mut conn,
            vec![SyncOperationResult {
                idempotency_key: mov.idempotency_key.clone(),
                entity_type: "inventory_movement".to_string(),
                local_id: mov.id.clone(),
                server_id: Some("srv-mov-1".to_string()),
                status: "applied".to_string(),
                replayed: false,
                record: Some(json!({
                    "movement": {
                        "id": "srv-mov-1",
                        "product_id": "prod-track",
                        "idempotency_key": mov.idempotency_key,
                        "type": "stock_in",
                        "quantity_delta": 3,
                        "balance_after": 10,
                        "occurred_at": "2026-12-27T11:00:00Z"
                    },
                    "product": {
                        "id": "prod-track",
                        "name": "Serum",
                        "sku": "SR-1",
                        "barcode": "123456",
                        "unit": "bottle",
                        "cost_price_centavos": 11000,
                        "selling_price_centavos": 25000,
                        "track_inventory": true,
                        "stock_on_hand": 10,
                        "low_stock_threshold": 2,
                        "is_active": true,
                        "updated_at": "2026-12-27T11:00:00Z"
                    }
                })),
                error_code: None,
                message: None,
            }],
            Some("2026-12-27T11:00:00Z".to_string()),
        )
        .expect("reconcile movement");

        let reconciled = get_product_detail(&conn, "prod-track").expect("reconciled detail");
        assert_eq!(reconciled.product.stock_on_hand, 10);
        assert_eq!(reconciled.movements[0].sync_status, "synced");
        assert_eq!(reconciled.movements[0].server_id.as_deref(), Some("srv-mov-1"));

        // Reconcile counter_sale.create with linked_payments + negative stock_warning
        apply_sync_results(
            &mut conn,
            vec![SyncOperationResult {
                idempotency_key: "sale-key-1".to_string(),
                entity_type: "counter_sale".to_string(),
                local_id: "local-sale-1".to_string(),
                server_id: Some("srv-sale-1".to_string()),
                status: "applied".to_string(),
                replayed: false,
                record: Some(json!({
                    "counter_sale": {
                        "id": "srv-sale-1",
                        "slip_number": "SLIP-20261227-0002",
                        "status": "completed",
                        "retail_gross_centavos": 25000,
                        "retail_net_centavos": 25000,
                        "service_settlement_centavos": 50000,
                        "grand_total_centavos": 75000,
                        "total_paid_centavos": 75000,
                        "completed_at": "2026-12-27T11:05:00Z",
                        "items": [],
                        "payments": []
                    },
                    "linked_payments": [{
                        "id": "srv-pay-99",
                        "service_record_id": "sr-99",
                        "counter_sale_id": "srv-sale-1",
                        "client_id": "c-99",
                        "amount_centavos": 50000,
                        "method": "cash",
                        "status": "confirmed",
                        "paid_at": "2026-12-27T11:05:00Z"
                    }],
                    "stock_warnings": [{
                        "product_id": "prod-track",
                        "product_name": "Serum",
                        "sku": "SR-1",
                        "stock_on_hand": -1
                    }]
                })),
                error_code: None,
                message: None,
            }],
            None,
        )
        .expect("reconcile counter_sale with warning");

        let stock_after_warn: i64 = conn
            .query_row("SELECT stock_on_hand FROM products_cache WHERE id = 'prod-track'", [], |r| r.get(0))
            .expect("stock updated from warning");
        assert_eq!(stock_after_warn, -1);

        let linked_pay_sale: Option<String> = conn
            .query_row("SELECT counter_sale_id FROM payments_cache WHERE id = 'srv-pay-99'", [], |r| r.get(0))
            .expect("linked payment upserted");
        assert_eq!(linked_pay_sale.as_deref(), Some("srv-sale-1"));

        // module_disabled rejection isolates failed movement without halting others
        let blocked_mov = record_local_inventory_movement(
            &mut conn,
            RecordInventoryMovementInput {
                product_id: "prod-track".to_string(),
                movement_type: "stock_in".to_string(),
                quantity_delta: 2,
                unit_cost_centavos: None,
                notes: None,
                occurred_at: None,
                actor_name: None,
                user_id: None,
            },
        )
        .expect("record blocked movement");

        apply_sync_results(
            &mut conn,
            vec![SyncOperationResult {
                idempotency_key: blocked_mov.idempotency_key.clone(),
                entity_type: "inventory_movement".to_string(),
                local_id: blocked_mov.id.clone(),
                server_id: None,
                status: "rejected".to_string(),
                replayed: false,
                record: None,
                error_code: Some("module_disabled".to_string()),
                message: Some("Retail Inventory module is not enabled.".to_string()),
            }],
            None,
        )
        .expect("isolate module_disabled rejection");

        let failed_items = list_outbox_items(&conn, Some("failed")).expect("failed outbox");
        assert_eq!(failed_items.len(), 1);
        assert_eq!(failed_items[0].error_code.as_deref(), Some("module_disabled"));
    }

    #[test]
    fn counter_sale_create_vat_sc_split_tender_and_single_outbox_op() {
        use crate::db::models::{
            CreateCounterSaleInput, CreateCounterSaleItemInput, CreateCounterSalePaymentInput,
        };
        use crate::db::mutations::{calculate_retail_discount, create_local_counter_sale};
        use crate::db::queries::{get_client_unpaid_service_records, list_payments};

        let mut conn = setup_db();
        conn.execute(
            "INSERT INTO organization_cache (id, name, tax_status, default_currency, enabled_modules_json, updated_at)
             VALUES ('org-1', 'Smile Craft', 'vat_registered', 'PHP', '[\"retail_inventory\",\"counter_checkout\"]', '2026-12-27T00:00:00Z')",
            [],
        )
        .expect("insert vat org");
        conn.execute(
            "INSERT INTO clients_cache (id, full_name, sync_state, updated_at)
             VALUES ('c-1', 'Lola Nena', 'synced', '2026-12-27T00:00:00Z')",
            [],
        )
        .expect("insert client");
        conn.execute(
            "INSERT INTO products_cache (id, organization_id, name, sku, barcode, unit, cost_price_centavos, selling_price_centavos, track_inventory, stock_on_hand, low_stock_threshold, is_active, updated_at)
             VALUES ('p-1', 'org-1', 'Whitening Kit', 'WK-1', '48001', 'box', 40000, 112000, 1, 3, 1, 1, '2026-12-27T00:00:00Z')",
            [],
        )
        .expect("insert product");
        conn.execute(
            "INSERT INTO service_records_cache (id, client_id, service_name, gross_fee_centavos, net_payable_centavos, recorded_at, sync_state, updated_at)
             VALUES ('sr-1', 'c-1', 'Checkup', 50000, 50000, '2026-12-27T08:00:00Z', 'synced', '2026-12-27T08:00:00Z')",
            [],
        )
        .expect("insert unpaid visit");

        // Exact centavo parity matrix sanity check (VAT + SC on 1120.00 -> -120 VAT, -200 SC, 800 net)
        let calc = calculate_retail_discount(112000, "senior_citizen", None, true)
            .expect("vat sc calc");
        assert_eq!(calc.vat_exempt_amount_centavos, 12000);
        assert_eq!(calc.discount_amount_centavos, 20000);
        assert_eq!(calc.net_amount_centavos, 80000);

        // Guardrail: reject stock > on hand
        assert!(create_local_counter_sale(
            &mut conn,
            CreateCounterSaleInput {
                client_id: Some("c-1".to_string()),
                items: vec![CreateCounterSaleItemInput {
                    item_type: "product".to_string(),
                    product_id: Some("p-1".to_string()),
                    service_record_id: None,
                    description: None,
                    quantity: Some(4),
                    unit_price_centavos: None,
                    settlement_centavos: None,
                }],
                discount_type: None,
                discount_value: None,
                osca_pwd_id: None,
                notes: None,
                payments: vec![CreateCounterSalePaymentInput {
                    method: "cash".to_string(),
                    amount_centavos: 448000,
                    tendered_centavos: None,
                    reference_no: None,
                }],
                user_id: Some("u-1".to_string()),
                actor_name: Some("Cashier".to_string()),
            },
        )
        .is_err());

        // Guardrail: reject visit overpayment
        assert!(create_local_counter_sale(
            &mut conn,
            CreateCounterSaleInput {
                client_id: Some("c-1".to_string()),
                items: vec![CreateCounterSaleItemInput {
                    item_type: "service_record".to_string(),
                    product_id: None,
                    service_record_id: Some("sr-1".to_string()),
                    description: None,
                    quantity: None,
                    unit_price_centavos: None,
                    settlement_centavos: Some(60000),
                }],
                discount_type: None,
                discount_value: None,
                osca_pwd_id: None,
                notes: None,
                payments: vec![CreateCounterSalePaymentInput {
                    method: "cash".to_string(),
                    amount_centavos: 60000,
                    tendered_centavos: None,
                    reference_no: None,
                }],
                user_id: Some("u-1".to_string()),
                actor_name: Some("Cashier".to_string()),
            },
        )
        .is_err());

        // Mixed cart: 1x Whitening Kit (1120 -> VAT -120, SC -200 -> 800) + unpaid visit (500, NO double discount) = 1300
        // Split tender: Cash 800 (tendered 1000, change 200) + GCash 500
        let sale = create_local_counter_sale(
            &mut conn,
            CreateCounterSaleInput {
                client_id: Some("c-1".to_string()),
                items: vec![
                    CreateCounterSaleItemInput {
                        item_type: "product".to_string(),
                        product_id: Some("p-1".to_string()),
                        service_record_id: None,
                        description: None,
                        quantity: Some(1),
                        unit_price_centavos: None,
                        settlement_centavos: None,
                    },
                    CreateCounterSaleItemInput {
                        item_type: "service_record".to_string(),
                        product_id: None,
                        service_record_id: Some("sr-1".to_string()),
                        description: None,
                        quantity: None,
                        unit_price_centavos: None,
                        settlement_centavos: Some(50000),
                    },
                ],
                discount_type: Some("senior_citizen".to_string()),
                discount_value: None,
                osca_pwd_id: Some("OSCA-123".to_string()),
                notes: Some("Mixed cart test".to_string()),
                payments: vec![
                    CreateCounterSalePaymentInput {
                        method: "cash".to_string(),
                        amount_centavos: 80000,
                        tendered_centavos: Some(100000),
                        reference_no: None,
                    },
                    CreateCounterSalePaymentInput {
                        method: "gcash".to_string(),
                        amount_centavos: 50000,
                        tendered_centavos: None,
                        reference_no: Some("GC-8899".to_string()),
                    },
                ],
                user_id: Some("u-1".to_string()),
                actor_name: Some("Cashier".to_string()),
            },
        )
        .expect("create mixed counter sale");

        assert_eq!(sale.retail_gross_centavos, 112000);
        assert_eq!(sale.retail_vat_exempt_centavos, 12000);
        assert_eq!(sale.retail_discount_centavos, 20000);
        assert_eq!(sale.retail_net_centavos, 80000);
        assert_eq!(sale.service_settlement_centavos, 50000);
        assert_eq!(sale.grand_total_centavos, 130000);
        assert_eq!(sale.change_centavos, 20000);
        assert_eq!(sale.tax_status_snapshot, "vat");
        assert!(sale
            .provisional_slip_number
            .as_deref()
            .unwrap_or("")
            .starts_with("PROV-SLIP-"));

        // Stock deducted locally (3 -> 2)
        let stock_now: i64 = conn
            .query_row("SELECT stock_on_hand FROM products_cache WHERE id = 'p-1'", [], |r| r.get(0))
            .expect("stock after sale");
        assert_eq!(stock_now, 2);

        // Visit balance immediately drops to 0 via provisional linked payment
        let unpaid = get_client_unpaid_service_records(&conn, "c-1").expect("unpaid visits");
        assert!(unpaid.is_empty());

        let pays = list_payments(&conn, None, Some("c-1")).expect("list linked payments");
        assert_eq!(pays.len(), 1);
        assert_eq!(pays[0].counter_sale_id.as_deref(), Some(sale.id.as_str()));
        assert_eq!(pays[0].counter_sale_slip_number, sale.provisional_slip_number);

        // Exactly ONE outbox entry (counter_sale.create — zero duplicate movement/payment ops)
        let outbox = list_outbox_items(&conn, Some("pending")).expect("pending outbox");
        assert_eq!(outbox.len(), 1);
        assert_eq!(outbox[0].entity_type, "counter_sale");
        assert_eq!(outbox[0].action, "create");
        assert_eq!(outbox[0].entity_id, sale.id);
    }

    #[test]
    fn offline_create_then_void_enforces_permissions_restocks_and_reconciles_cleanly() {
        use crate::db::models::{
            CreateCounterSaleInput, CreateCounterSaleItemInput, CreateCounterSalePaymentInput,
            VoidCounterSaleInput,
        };
        use crate::db::mutations::{create_local_counter_sale, void_local_counter_sale};
        use crate::db::queries::{list_counter_sales, list_payments};

        let mut conn = setup_db();
        conn.execute(
            "INSERT INTO organization_cache (id, name, tax_status, default_currency, enabled_modules_json, updated_at)
             VALUES ('org-1', 'Clinic', 'non_vat', 'PHP', '[\"retail_inventory\",\"counter_checkout\"]', '2026-12-27T00:00:00Z')",
            [],
        )
        .expect("insert org");
        conn.execute(
            "INSERT INTO clients_cache (id, full_name, sync_state, updated_at)
             VALUES ('c-1', 'Maria', 'synced', '2026-12-27T00:00:00Z')",
            [],
        )
        .expect("insert client");
        conn.execute(
            "INSERT INTO products_cache (id, organization_id, name, unit, selling_price_centavos, track_inventory, stock_on_hand, low_stock_threshold, is_active, updated_at)
             VALUES ('p-1', 'org-1', 'Cream', 'tube', 25000, 1, 5, 1, 1, '2026-12-27T00:00:00Z')",
            [],
        )
        .expect("insert product");
        conn.execute(
            "INSERT INTO service_records_cache (id, client_id, service_name, gross_fee_centavos, net_payable_centavos, recorded_at, sync_state, updated_at)
             VALUES ('sr-1', 'c-1', 'Consult', 50000, 50000, '2026-12-27T08:00:00Z', 'synced', '2026-12-27T08:00:00Z')",
            [],
        )
        .expect("insert service record");

        let sale = create_local_counter_sale(
            &mut conn,
            CreateCounterSaleInput {
                client_id: Some("c-1".to_string()),
                items: vec![
                    CreateCounterSaleItemInput {
                        item_type: "product".to_string(),
                        product_id: Some("p-1".to_string()),
                        service_record_id: None,
                        description: None,
                        quantity: Some(2),
                        unit_price_centavos: None,
                        settlement_centavos: None,
                    },
                    CreateCounterSaleItemInput {
                        item_type: "service_record".to_string(),
                        product_id: None,
                        service_record_id: Some("sr-1".to_string()),
                        description: None,
                        quantity: None,
                        unit_price_centavos: None,
                        settlement_centavos: Some(50000),
                    },
                ],
                discount_type: None,
                discount_value: None,
                osca_pwd_id: None,
                notes: None,
                payments: vec![CreateCounterSalePaymentInput {
                    method: "cash".to_string(),
                    amount_centavos: 100000,
                    tendered_centavos: Some(100000),
                    reference_no: None,
                }],
                user_id: Some("u-staff".to_string()),
                actor_name: Some("Staff".to_string()),
            },
        )
        .expect("create offline sale");

        // Staff without void_payments cannot void
        conn.execute(
            "INSERT INTO app_meta (key, value) VALUES ('user_profile_json', ?1)",
            params![r#"{"id":"u-staff","role":"staff","permissions":{"void_payments":false}}"#],
        )
        .expect("set staff profile");
        assert!(void_local_counter_sale(
            &mut conn,
            VoidCounterSaleInput {
                sale_id: sale.id.clone(),
                reason: "Oops".to_string(),
                user_id: Some("u-staff".to_string()),
                actor_name: Some("Staff".to_string()),
            },
        )
        .is_err());

        // Owner with void_payments can void
        conn.execute(
            "UPDATE app_meta SET value = ?1 WHERE key = 'user_profile_json'",
            params![r#"{"id":"u-owner","role":"owner","permissions":{"void_payments":true}}"#],
        )
        .expect("set owner profile");

        let voided = void_local_counter_sale(
            &mut conn,
            VoidCounterSaleInput {
                sale_id: sale.id.clone(),
                reason: "Duplicate checkout".to_string(),
                user_id: Some("u-owner".to_string()),
                actor_name: Some("Owner".to_string()),
            },
        )
        .expect("void offline sale");
        assert_eq!(voided.status, "voided");

        // Duplicate void rejected
        assert!(void_local_counter_sale(
            &mut conn,
            VoidCounterSaleInput {
                sale_id: sale.id.clone(),
                reason: "Again".to_string(),
                user_id: Some("u-owner".to_string()),
                actor_name: Some("Owner".to_string()),
            },
        )
        .is_err());

        // Stock restocked locally (5 - 2 + 2 = 5) and linked payment voided
        let stock_after_void: i64 = conn
            .query_row("SELECT stock_on_hand FROM products_cache WHERE id = 'p-1'", [], |r| r.get(0))
            .expect("stock restocked");
        assert_eq!(stock_after_void, 5);
        assert_eq!(list_payments(&conn, None, Some("c-1")).expect("pays")[0].status, "voided");

        // Outbox has create + void in chronological order
        let pending = list_pending_outbox_chronological(&conn).expect("pending outbox");
        assert_eq!(pending.len(), 2);
        assert_eq!(pending[0].action, "create");
        assert_eq!(pending[1].action, "void");

        // Reconcile CREATE first -> remaps pending VOID's entity_id & payload.counter_sale_id AND preserves local voided status
        let srv_sale = "01j000000000000000000sale1";
        apply_sync_results(
            &mut conn,
            vec![SyncOperationResult {
                idempotency_key: pending[0].idempotency_key.clone(),
                entity_type: "counter_sale".to_string(),
                local_id: sale.id.clone(),
                server_id: Some(srv_sale.to_string()),
                status: "applied".to_string(),
                replayed: false,
                record: Some(json!({
                    "counter_sale": {
                        "id": srv_sale,
                        "client_id": "c-1",
                        "slip_number": "SLIP-20261227-0001",
                        "status": "completed",
                        "retail_gross_centavos": 50000,
                        "retail_net_centavos": 50000,
                        "service_settlement_centavos": 50000,
                        "grand_total_centavos": 100000,
                        "total_paid_centavos": 100000,
                        "completed_at": "2026-12-27T09:00:00Z",
                        "items": [],
                        "payments": []
                    },
                    "linked_payments": [{
                        "id": "srv-pay-1",
                        "service_record_id": "sr-1",
                        "counter_sale_id": srv_sale,
                        "client_id": "c-1",
                        "amount_centavos": 50000,
                        "method": "cash",
                        "status": "confirmed",
                        "paid_at": "2026-12-27T09:00:00Z"
                    }]
                })),
                error_code: None,
                message: None,
            }],
            None,
        )
        .expect("reconcile create while void pending");

        let still_pending = list_pending_outbox_chronological(&conn).expect("remaining void");
        assert_eq!(still_pending.len(), 1);
        assert_eq!(still_pending[0].entity_id, srv_sale);
        let void_payload: Value =
            serde_json::from_str(&still_pending[0].payload_json).expect("parse void payload");
        assert_eq!(
            void_payload.get("counter_sale_id").and_then(|v| v.as_str()),
            Some(srv_sale)
        );
        let mid_sales = list_counter_sales(&conn, None, None).expect("mid sales");
        assert_eq!(mid_sales[0].status, "voided");

        // Now reconcile VOID -> zero duplicate payments, movements synced, stock = 5
        apply_sync_results(
            &mut conn,
            vec![SyncOperationResult {
                idempotency_key: still_pending[0].idempotency_key.clone(),
                entity_type: "counter_sale".to_string(),
                local_id: srv_sale.to_string(),
                server_id: Some(srv_sale.to_string()),
                status: "applied".to_string(),
                replayed: false,
                record: Some(json!({
                    "counter_sale": {
                        "id": srv_sale,
                        "client_id": "c-1",
                        "slip_number": "SLIP-20261227-0001",
                        "status": "voided",
                        "void_reason": "Duplicate checkout",
                        "retail_gross_centavos": 50000,
                        "retail_net_centavos": 50000,
                        "service_settlement_centavos": 50000,
                        "grand_total_centavos": 100000,
                        "total_paid_centavos": 100000,
                        "completed_at": "2026-12-27T09:00:00Z",
                        "items": [],
                        "payments": []
                    },
                    "restocked_products": [{
                        "id": "p-1",
                        "name": "Cream",
                        "unit": "tube",
                        "selling_price_centavos": 25000,
                        "track_inventory": true,
                        "stock_on_hand": 5,
                        "low_stock_threshold": 1,
                        "is_active": true,
                        "updated_at": "2026-12-27T09:05:00Z"
                    }],
                    "linked_payments": [{
                        "id": "srv-pay-1",
                        "service_record_id": "sr-1",
                        "counter_sale_id": srv_sale,
                        "client_id": "c-1",
                        "amount_centavos": 50000,
                        "method": "cash",
                        "status": "voided",
                        "paid_at": "2026-12-27T09:00:00Z"
                    }]
                })),
                error_code: None,
                message: None,
            }],
            Some("2026-12-27T09:05:00Z".to_string()),
        )
        .expect("reconcile void");

        let final_pays = list_payments(&conn, None, Some("c-1")).expect("final payments");
        assert_eq!(final_pays.len(), 1);
        assert_eq!(final_pays[0].id, "srv-pay-1");
        assert_eq!(final_pays[0].status, "voided");

        let pending_movs: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM inventory_movements_cache WHERE sync_status = 'pending'",
                [],
                |r| r.get(0),
            )
            .expect("count pending movements");
        assert_eq!(pending_movs, 0);
    }

    #[test]
    fn daily_closeout_reconciles_standalone_payments_and_counter_sales_without_double_counting() {
        use crate::db::queries::get_daily_closeout_summary;

        let conn = setup_db();
        let target_date = "2026-12-27";
        let ts = format!("{target_date} 10:00:00");

        // Standalone confirmed service payment: Cash 1000
        conn.execute(
            "INSERT INTO payments_cache (id, service_record_id, counter_sale_id, client_id, amount_centavos, method, status, official_receipt_no, paid_at, sync_state, updated_at)
             VALUES ('p-standalone', 'sr-1', NULL, 'c-1', 100000, 'cash', 'confirmed', 'AR-1', ?1, 'synced', ?1)",
            params![ts],
        )
        .expect("insert standalone payment");

        // Linked payment under counter sale (MUST NOT be double counted!)
        conn.execute(
            "INSERT INTO payments_cache (id, service_record_id, counter_sale_id, client_id, amount_centavos, method, status, paid_at, sync_state, updated_at)
             VALUES ('p-linked', 'sr-2', 'cs-1', 'c-1', 50000, 'cash', 'confirmed', ?1, 'pending', ?1)",
            params![ts],
        )
        .expect("insert linked payment");

        // Completed counter sale: retail 800 + service 500 = 1300 (Cash 800 + GCash 500)
        conn.execute(
            "INSERT INTO counter_sales_cache (id, status, retail_gross_centavos, retail_net_centavos, service_settlement_centavos, grand_total_centavos, total_paid_centavos, completed_at, sync_status, updated_at)
             VALUES ('cs-1', 'completed', 80000, 80000, 50000, 130000, 130000, ?1, 'pending', ?1)",
            params![ts],
        )
        .expect("insert completed sale");
        conn.execute(
            "INSERT INTO counter_sale_payments_cache (id, counter_sale_id, method, amount_centavos, tendered_centavos, change_centavos)
             VALUES ('csp-1', 'cs-1', 'cash', 80000, 80000, 0), ('csp-2', 'cs-1', 'gcash', 50000, 50000, 0)",
            [],
        )
        .expect("insert split tenders");

        // Voided counter sale (MUST be excluded from totals, counted in voided_slips_count)
        conn.execute(
            "INSERT INTO counter_sales_cache (id, status, retail_gross_centavos, retail_net_centavos, service_settlement_centavos, grand_total_centavos, total_paid_centavos, completed_at, sync_status, updated_at)
             VALUES ('cs-void', 'voided', 99900, 99900, 0, 99900, 99900, ?1, 'synced', ?1)",
            params![ts],
        )
        .expect("insert voided sale");

        let summary = get_daily_closeout_summary(&conn, target_date).expect("closeout summary");
        assert_eq!(summary.service_revenue_centavos, 150000); // 1000 standalone + 500 linked
        assert_eq!(summary.retail_revenue_centavos, 80000);
        assert_eq!(summary.total_collected_centavos, 230000);
        assert_eq!(
            summary.service_revenue_centavos + summary.retail_revenue_centavos,
            summary.total_collected_centavos
        );
        let method_sum: i64 = summary.by_method.iter().map(|m| m.total_centavos).sum();
        assert_eq!(method_sum, 230000);
        assert_eq!(summary.by_method[0].method, "cash");
        assert_eq!(summary.by_method[0].total_centavos, 180000); // 1000 + 800
        assert_eq!(summary.by_method[1].method, "gcash");
        assert_eq!(summary.by_method[1].total_centavos, 50000);
        assert_eq!(summary.completed_slips_count, 1);
        assert_eq!(summary.voided_slips_count, 1);
        assert_eq!(summary.pending_counter_sales_count, 1);
    }
}
