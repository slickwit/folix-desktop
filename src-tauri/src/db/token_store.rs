use rusqlite::{params, Connection, OptionalExtension};

const LEGACY_META_AUTH_TOKEN: &str = "auth_token";
#[cfg(not(test))]
const KEYRING_SERVICE: &str = "com.folix.desktop";
#[cfg(not(test))]
const KEYRING_ACCOUNT: &str = "auth_token";

#[cfg(not(test))]
mod backend {
    use super::{KEYRING_ACCOUNT, KEYRING_SERVICE};
    use keyring::{Entry, Error};

    fn entry() -> Result<Entry, String> {
        Entry::new(KEYRING_SERVICE, KEYRING_ACCOUNT)
            .map_err(|err| format!("Failed to initialize OS keychain entry: {err}"))
    }

    pub fn save(token: &str) -> Result<(), String> {
        entry()?
            .set_password(token)
            .map_err(|err| format!("Failed to store auth token in OS keychain: {err}"))
    }

    pub fn get() -> Result<Option<String>, String> {
        match entry()?.get_password() {
            Ok(token) if !token.trim().is_empty() => Ok(Some(token)),
            Ok(_) => Ok(None),
            Err(Error::NoEntry) => Ok(None),
            Err(err) => Err(format!("Failed to read auth token from OS keychain: {err}")),
        }
    }

    pub fn clear() -> Result<(), String> {
        match entry()?.delete_credential() {
            Ok(()) | Err(Error::NoEntry) => Ok(()),
            Err(err) => Err(format!("Failed to delete auth token from OS keychain: {err}")),
        }
    }
}

/// Deterministic thread-local store used exclusively under `#[cfg(test)]` so
/// unit tests never touch the developer's OS Credential Manager / Keychain.
#[cfg(test)]
mod backend {
    use std::cell::RefCell;

    thread_local! {
        static TEST_TOKEN: RefCell<Option<String>> = const { RefCell::new(None) };
    }

    pub fn save(token: &str) -> Result<(), String> {
        TEST_TOKEN.with(|slot| {
            *slot.borrow_mut() = Some(token.to_string());
        });
        Ok(())
    }

    pub fn get() -> Result<Option<String>, String> {
        TEST_TOKEN.with(|slot| {
            Ok(slot
                .borrow()
                .clone()
                .filter(|value| !value.trim().is_empty()))
        })
    }

    pub fn clear() -> Result<(), String> {
        TEST_TOKEN.with(|slot| {
            *slot.borrow_mut() = None;
        });
        Ok(())
    }
}

pub fn save_token(token: &str) -> Result<(), String> {
    backend::save(token)
}

pub fn get_token() -> Result<Option<String>, String> {
    backend::get()
}

pub fn clear_token() -> Result<(), String> {
    backend::clear()
}

/// One-time migration moving any legacy plaintext `app_meta['auth_token']`
/// into the OS keychain and deleting the SQLite row.
pub fn migrate_legacy_token_from_meta(conn: &Connection) -> Result<(), String> {
    let legacy: Option<String> = conn
        .query_row(
            "SELECT value FROM app_meta WHERE key = ?1",
            params![LEGACY_META_AUTH_TOKEN],
            |row| row.get(0),
        )
        .optional()
        .map_err(|err| format!("Failed checking legacy auth token: {err}"))?;

    if let Some(token) = legacy {
        let trimmed = token.trim();
        if !trimmed.is_empty() {
            save_token(trimmed)?;
        }
        conn.execute(
            "DELETE FROM app_meta WHERE key = ?1",
            params![LEGACY_META_AUTH_TOKEN],
        )
        .map_err(|err| format!("Failed deleting legacy auth token from app_meta: {err}"))?;
    }

    Ok(())
}
