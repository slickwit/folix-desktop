use chrono::Utc;
use rusqlite::{params, Connection};

pub const LATEST_SCHEMA_VERSION: i64 = 2;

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
