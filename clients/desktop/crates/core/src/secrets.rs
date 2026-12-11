//! Session token storage: the OS keychain on macOS and Windows, a file only the
//! user can read elsewhere (Linux has no keychain every register can rely on).

use rtylr_api::Tokens;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
struct Stored {
    access: String,
    refresh: Option<String>,
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
mod backend {
    const SERVICE: &str = "com.rtylr.desktop";
    const ACCOUNT: &str = "session";

    fn entry() -> Option<keyring::Entry> {
        keyring::Entry::new(SERVICE, ACCOUNT).ok()
    }

    pub fn read() -> Option<String> {
        entry()?.get_password().ok()
    }

    pub fn write(value: &str) {
        if let Some(e) = entry() {
            if let Err(err) = e.set_password(value) {
                log::warn!("could not store session in keychain: {err}");
            }
        }
    }

    pub fn clear() {
        if let Some(e) = entry() {
            let _ = e.delete_credential();
        }
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
mod backend {
    fn path() -> std::path::PathBuf {
        crate::settings::data_dir().join("session.json")
    }

    pub fn read() -> Option<String> {
        std::fs::read_to_string(path()).ok()
    }

    pub fn write(value: &str) {
        if let Err(e) = crate::settings::write_private(&path(), value.as_bytes()) {
            log::warn!("could not store session: {e}");
        }
    }

    pub fn clear() {
        let _ = std::fs::remove_file(path());
    }
}

pub fn load_tokens() -> Option<Tokens> {
    let raw = backend::read()?;
    let s: Stored = serde_json::from_str(&raw).ok()?;
    (!s.access.is_empty()).then_some(Tokens {
        access: s.access,
        refresh: s.refresh,
    })
}

pub fn save_tokens(tokens: &Tokens) {
    let stored = Stored {
        access: tokens.access.clone(),
        refresh: tokens.refresh.clone(),
    };
    if let Ok(json) = serde_json::to_string(&stored) {
        backend::write(&json);
    }
}

pub fn clear_tokens() {
    backend::clear();
}
