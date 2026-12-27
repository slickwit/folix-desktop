use chrono::Utc;
use rusqlite::{params, Connection};

pub const LATEST_SCHEMA_VERSION: i64 = 3;

const MIGRATIONS: &[(i64, &str, &str)] = &[
    (
        1,
        "001_initial_front_desk_schema",
        "
        CREATE TABLE IF NOT EXISTS app_meta (
            key TEXT PRIMARY KEY,
            value TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS organization_cache (
            id TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            slogan TEXT,
            address TEXT,
            contact_email TEXT,
            tax_status TEXT NOT NULL DEFAULT 'non_vat',
            terminology_json TEXT NOT NULL DEFAULT '{}',
            enabled_modules_json TEXT NOT NULL DEFAULT '[]',
            updated_at TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS providers_cache (
            id TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            role TEXT,
            is_active INTEGER NOT NULL DEFAULT 1,
            updated_at TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS services_cache (
            id TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            category TEXT,
            default_fee_centavos INTEGER NOT NULL DEFAULT 0,
            default_summary TEXT,
            default_notes TEXT,
            default_followup_days INTEGER,
            is_active INTEGER NOT NULL DEFAULT 1,
            updated_at TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS clients_cache (
            id TEXT PRIMARY KEY,
            full_name TEXT NOT NULL,
            phone TEXT,
            email TEXT,
            pinned_alert TEXT,
            metadata_json TEXT NOT NULL DEFAULT '{}',
            sync_state TEXT NOT NULL DEFAULT 'synced',
            updated_at TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS appointments_cache (
            id TEXT PRIMARY KEY,
            client_id TEXT NOT NULL,
            provider_id TEXT,
            service_id TEXT,
            scheduled_at TEXT NOT NULL,
            status TEXT NOT NULL DEFAULT 'scheduled',
            appointment_type TEXT NOT NULL DEFAULT 'scheduled',
            notes TEXT,
            sync_state TEXT NOT NULL DEFAULT 'synced',
            updated_at TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS service_records_cache (
            id TEXT PRIMARY KEY,
            client_id TEXT NOT NULL,
            appointment_id TEXT,
            provider_id TEXT,
            service_name TEXT NOT NULL,
            gross_fee_centavos INTEGER NOT NULL DEFAULT 0,
            vat_exempt_centavos INTEGER NOT NULL DEFAULT 0,
            discount_type TEXT NOT NULL DEFAULT 'none',
            discount_amount_centavos INTEGER NOT NULL DEFAULT 0,
            net_payable_centavos INTEGER NOT NULL DEFAULT 0,
            osca_pwd_id TEXT,
            summary TEXT,
            notes TEXT,
            dental_data_json TEXT,
            recorded_at TEXT NOT NULL,
            sync_state TEXT NOT NULL DEFAULT 'synced',
            updated_at TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS payments_cache (
            id TEXT PRIMARY KEY,
            service_record_id TEXT NOT NULL,
            client_id TEXT NOT NULL,
            amount_centavos INTEGER NOT NULL DEFAULT 0,
            method TEXT NOT NULL,
            status TEXT NOT NULL DEFAULT 'confirmed',
            provisional_receipt_no TEXT,
            official_receipt_no TEXT,
            paid_at TEXT NOT NULL,
            sync_state TEXT NOT NULL DEFAULT 'synced',
            updated_at TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS sync_outbox (
            id TEXT PRIMARY KEY,
            idempotency_key TEXT UNIQUE NOT NULL,
            entity_type TEXT NOT NULL,
            entity_id TEXT NOT NULL,
            action TEXT NOT NULL,
            payload_json TEXT NOT NULL,
            status TEXT NOT NULL DEFAULT 'pending',
            retry_count INTEGER NOT NULL DEFAULT 0,
            last_error TEXT,
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL
        );

        CREATE INDEX IF NOT EXISTS idx_sync_outbox_status_created
            ON sync_outbox (status, created_at);

        CREATE INDEX IF NOT EXISTS idx_clients_full_name
            ON clients_cache (full_name);

        CREATE INDEX IF NOT EXISTS idx_appointments_scheduled
            ON appointments_cache (scheduled_at);

        CREATE INDEX IF NOT EXISTS idx_service_records_client
            ON service_records_cache (client_id);

        CREATE INDEX IF NOT EXISTS idx_payments_record
            ON payments_cache (service_record_id);
        ",
    ),
    (
        2,
        "002_sync_reconciliation_columns",
        "
        ALTER TABLE organization_cache ADD COLUMN phone TEXT;
        ALTER TABLE organization_cache ADD COLUMN timezone TEXT NOT NULL DEFAULT 'Asia/Manila';
        ALTER TABLE organization_cache ADD COLUMN default_currency TEXT NOT NULL DEFAULT 'PHP';
        ALTER TABLE organization_cache ADD COLUMN payment_methods_json TEXT NOT NULL DEFAULT '{}';

        ALTER TABLE appointments_cache ADD COLUMN client_name TEXT NOT NULL DEFAULT '';
        ALTER TABLE appointments_cache ADD COLUMN client_phone TEXT;
        ALTER TABLE appointments_cache ADD COLUMN title TEXT NOT NULL DEFAULT 'Appointment';
        ALTER TABLE appointments_cache ADD COLUMN scheduled_end_at TEXT;
        ALTER TABLE appointments_cache ADD COLUMN service_record_id TEXT;

        ALTER TABLE service_records_cache ADD COLUMN service_id TEXT;
        ALTER TABLE service_records_cache ADD COLUMN discount_value REAL;
        ALTER TABLE service_records_cache ADD COLUMN is_vat_exempt_applied INTEGER NOT NULL DEFAULT 0;
        ALTER TABLE service_records_cache ADD COLUMN discount_reason TEXT;

        ALTER TABLE payments_cache ADD COLUMN currency TEXT NOT NULL DEFAULT 'PHP';
        ALTER TABLE payments_cache ADD COLUMN payer_type TEXT NOT NULL DEFAULT 'client';
        ALTER TABLE payments_cache ADD COLUMN payer_name TEXT;
        ALTER TABLE payments_cache ADD COLUMN provider_reference TEXT;

        ALTER TABLE sync_outbox ADD COLUMN error_code TEXT;
        ALTER TABLE sync_outbox ADD COLUMN conflict_payload_json TEXT;
        ",
    ),
    (
        3,
        "003_retail_inventory_and_counter_checkout",
        "
        ALTER TABLE payments_cache ADD COLUMN counter_sale_id TEXT;
        CREATE INDEX IF NOT EXISTS idx_payments_counter_sale
            ON payments_cache (counter_sale_id);

        CREATE TABLE IF NOT EXISTS products_cache (
            id TEXT PRIMARY KEY,
            organization_id TEXT NOT NULL DEFAULT '',
            name TEXT NOT NULL,
            sku TEXT,
            barcode TEXT,
            category TEXT,
            unit TEXT NOT NULL DEFAULT 'pcs',
            cost_price_centavos INTEGER,
            selling_price_centavos INTEGER NOT NULL DEFAULT 0,
            track_inventory INTEGER NOT NULL DEFAULT 1,
            stock_on_hand INTEGER NOT NULL DEFAULT 0,
            low_stock_threshold INTEGER NOT NULL DEFAULT 5,
            is_active INTEGER NOT NULL DEFAULT 1,
            notes TEXT,
            updated_at TEXT NOT NULL
        );

        CREATE INDEX IF NOT EXISTS idx_products_org_barcode
            ON products_cache (organization_id, barcode);
        CREATE INDEX IF NOT EXISTS idx_products_org_sku
            ON products_cache (organization_id, sku);
        CREATE INDEX IF NOT EXISTS idx_products_name
            ON products_cache (name);

        CREATE TABLE IF NOT EXISTS inventory_movements_cache (
            id TEXT PRIMARY KEY,
            server_id TEXT,
            organization_id TEXT NOT NULL DEFAULT '',
            product_id TEXT NOT NULL,
            user_id TEXT,
            actor_name TEXT,
            idempotency_key TEXT UNIQUE NOT NULL,
            type TEXT NOT NULL,
            quantity_delta INTEGER NOT NULL,
            balance_after INTEGER NOT NULL,
            unit_cost_centavos INTEGER,
            reference_type TEXT,
            reference_id TEXT,
            notes TEXT,
            occurred_at TEXT NOT NULL,
            sync_status TEXT NOT NULL DEFAULT 'synced'
        );

        CREATE INDEX IF NOT EXISTS idx_inventory_movements_product_occurred
            ON inventory_movements_cache (product_id, occurred_at DESC);

        CREATE TABLE IF NOT EXISTS counter_sales_cache (
            id TEXT PRIMARY KEY,
            server_id TEXT,
            organization_id TEXT NOT NULL DEFAULT '',
            client_id TEXT,
            user_id TEXT,
            idempotency_key TEXT UNIQUE,
            slip_number TEXT,
            provisional_slip_number TEXT,
            status TEXT NOT NULL DEFAULT 'completed',
            retail_gross_centavos INTEGER NOT NULL DEFAULT 0,
            retail_vat_exempt_centavos INTEGER NOT NULL DEFAULT 0,
            retail_discount_centavos INTEGER NOT NULL DEFAULT 0,
            retail_net_centavos INTEGER NOT NULL DEFAULT 0,
            service_settlement_centavos INTEGER NOT NULL DEFAULT 0,
            grand_total_centavos INTEGER NOT NULL DEFAULT 0,
            total_paid_centavos INTEGER NOT NULL DEFAULT 0,
            change_centavos INTEGER NOT NULL DEFAULT 0,
            discount_type TEXT NOT NULL DEFAULT 'none',
            discount_value REAL,
            osca_pwd_id TEXT,
            tax_status_snapshot TEXT NOT NULL DEFAULT 'non_vat',
            notes TEXT,
            completed_at TEXT NOT NULL,
            voided_at TEXT,
            voided_by TEXT,
            void_reason TEXT,
            sync_status TEXT NOT NULL DEFAULT 'synced',
            updated_at TEXT NOT NULL
        );

        CREATE INDEX IF NOT EXISTS idx_counter_sales_completed
            ON counter_sales_cache (completed_at DESC);

        CREATE TABLE IF NOT EXISTS counter_sale_items_cache (
            id TEXT PRIMARY KEY,
            counter_sale_id TEXT NOT NULL,
            item_type TEXT NOT NULL,
            product_id TEXT,
            service_record_id TEXT,
            description TEXT NOT NULL,
            sku_snapshot TEXT,
            unit_snapshot TEXT,
            quantity INTEGER NOT NULL DEFAULT 1,
            unit_price_centavos INTEGER NOT NULL DEFAULT 0,
            unit_cost_centavos INTEGER NOT NULL DEFAULT 0,
            line_total_centavos INTEGER NOT NULL DEFAULT 0
        );

        CREATE INDEX IF NOT EXISTS idx_counter_sale_items_sale
            ON counter_sale_items_cache (counter_sale_id);

        CREATE TABLE IF NOT EXISTS counter_sale_payments_cache (
            id TEXT PRIMARY KEY,
            counter_sale_id TEXT NOT NULL,
            method TEXT NOT NULL,
            amount_centavos INTEGER NOT NULL DEFAULT 0,
            tendered_centavos INTEGER,
            change_centavos INTEGER NOT NULL DEFAULT 0,
            reference_no TEXT
        );

        CREATE INDEX IF NOT EXISTS idx_counter_sale_payments_sale
            ON counter_sale_payments_cache (counter_sale_id);
        ",
    ),
];

pub fn run_migrations(conn: &mut Connection) -> Result<(), String> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS schema_migrations (
            version INTEGER PRIMARY KEY,
            name TEXT NOT NULL,
            applied_at TEXT NOT NULL
        );",
    )
    .map_err(|err| format!("Failed to create schema_migrations table: {err}"))?;

    for &(version, name, sql) in MIGRATIONS {
        let already_applied: bool = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM schema_migrations WHERE version = ?1)",
                params![version],
                |row| row.get(0),
            )
            .map_err(|err| format!("Failed checking migration {version}: {err}"))?;

        if already_applied {
            continue;
        }

        let tx = conn
            .transaction()
            .map_err(|err| format!("Failed starting transaction for migration {version}: {err}"))?;

        tx.execute_batch(sql)
            .map_err(|err| format!("Failed executing migration {version} ({name}): {err}"))?;

        tx.execute(
            "INSERT INTO schema_migrations (version, name, applied_at) VALUES (?1, ?2, ?3)",
            params![version, name, Utc::now().to_rfc3339()],
        )
        .map_err(|err| format!("Failed recording migration {version} ({name}): {err}"))?;

        tx.commit()
            .map_err(|err| format!("Failed committing migration {version} ({name}): {err}"))?;
    }

    Ok(())
}
