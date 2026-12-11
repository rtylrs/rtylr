//! JSON files the register keeps on this device, under the app data
//! directory: per-business queues and per-location drawer, receipts, held
//! orders and the active cart.

use serde::{de::DeserializeOwned, Serialize};
use std::path::{Path, PathBuf};

pub fn dir() -> PathBuf {
    rtylr_core::settings::data_dir().join("pos")
}

pub fn queue_path(business: i64) -> PathBuf {
    dir().join(format!("queue-{business}.json"))
}

pub fn local_path(business: i64, location: i64) -> PathBuf {
    dir().join(format!("local-{business}-{location}.json"))
}

pub fn employee_path(business: i64) -> PathBuf {
    dir().join(format!("employee-{business}.json"))
}

pub fn read_json<T: DeserializeOwned>(path: &Path) -> Option<T> {
    let bytes = std::fs::read(path).ok()?;
    match serde_json::from_slice(&bytes) {
        Ok(v) => Some(v),
        Err(e) => {
            // Keep the unreadable file for recovery instead of overwriting it.
            log::error!("pos: could not read {}: {e}", path.display());
            let _ = std::fs::copy(path, path.with_extension("corrupt.json"));
            None
        }
    }
}

/// Atomic write (temp file, fsync, rename) readable only by this user.
pub fn write_json<T: Serialize>(path: &Path, value: &T) {
    let result = (|| -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let bytes = serde_json::to_vec_pretty(value).map_err(std::io::Error::other)?;
        let tmp = path.with_extension("tmp");
        {
            use std::io::Write;
            let mut opts = std::fs::OpenOptions::new();
            opts.write(true).create(true).truncate(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                opts.mode(0o600);
            }
            let mut f = opts.open(&tmp)?;
            f.write_all(&bytes)?;
            f.sync_all()?;
        }
        std::fs::rename(tmp, path)
    })();
    if let Err(e) = result {
        log::error!("pos: could not write {}: {e}", path.display());
    }
}

pub fn remove(path: &Path) {
    let _ = std::fs::remove_file(path);
}
