pub mod migrations;
pub mod models;
pub mod mutations;
pub mod queries;
pub mod reconcile;

use rusqlite::Connection;
use std::path::Path;
use std::sync::Mutex;

pub struct DbState(pub Mutex<Connection>);

/// Open (or create) `folix-desktop.db` inside `app_data_dir`, apply SQLite
/// pragmas, run versioned migrations, and seed initial `app_meta` values.
pub fn init_db(app_data_dir: &Path) -> Result<Connection, String> {
    std::fs::create_dir_all(app_data_dir)
        .map_err(|err| format!("Failed to create app data directory: {err}"))?;

    let db_path = app_data_dir.join("folix-desktop.db");
    let mut conn = Connection::open(&db_path)
        .map_err(|err| format!("Failed to open SQLite database: {err}"))?;

    configure_connection(&conn)?;
    migrations::run_migrations(&mut conn)?;
    queries::ensure_initial_meta(&conn)?;

    Ok(conn)
}

fn configure_connection(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA foreign_keys = ON;
         PRAGMA busy_timeout = 5000;",
    )
    .map_err(|err| format!("Failed to configure SQLite pragmas: {err}"))
}
