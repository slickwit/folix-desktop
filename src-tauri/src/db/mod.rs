pub mod migrations;
pub mod models;
pub mod mutations;
pub mod queries;
pub mod reconcile;
pub mod token_store;

use rusqlite::Connection;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub struct DbState {
    pub conn: Mutex<Option<Connection>>,
    pub db_path: PathBuf,
}

/// Open (or create) `folix-desktop.db` inside `app_data_dir`, apply SQLite
/// pragmas, run versioned migrations, migrate any legacy plaintext token into
/// the OS keychain, and seed initial `app_meta` values.
pub fn init_db(app_data_dir: &Path) -> Result<(Connection, PathBuf), String> {
    std::fs::create_dir_all(app_data_dir)
        .map_err(|err| format!("Failed to create app data directory: {err}"))?;

    let db_path = app_data_dir.join("folix-desktop.db");
    let conn = open_and_initialize_db(&db_path)?;

    Ok((conn, db_path))
}

/// Open a SQLite file at `db_path`, configure WAL pragmas, run pending
/// migrations, migrate any legacy plaintext token, and ensure initial meta keys.
pub fn open_and_initialize_db(db_path: &Path) -> Result<Connection, String> {
    let mut conn = Connection::open(db_path)
        .map_err(|err| format!("Failed to open SQLite database: {err}"))?;

    configure_connection(&conn)?;
    migrations::run_migrations(&mut conn)?;
    token_store::migrate_legacy_token_from_meta(&conn)?;
    queries::ensure_initial_meta(&conn)?;

    Ok(conn)
}

pub fn configure_connection(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA foreign_keys = ON;
         PRAGMA busy_timeout = 5000;",
    )
    .map_err(|err| format!("Failed to configure SQLite pragmas: {err}"))
}
