//! Per-device preferences, stored as JSON in the OS config directory.

use crate::i18n::Language;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub const DEFAULT_API_URL: &str = "https://api.voxire.com";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemePreference {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub language: Language,
    pub theme: ThemePreference,
    /// Overridden by `RTYLR_API_URL` for development.
    pub api_url: String,
    pub sidebar_collapsed: bool,
    /// Last route, restored on launch.
    pub last_route: Option<String>,
    /// Module-owned preferences (POS register, printer, …), keyed by module.
    pub modules: serde_json::Map<String, serde_json::Value>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: Language::En,
            theme: ThemePreference::System,
            api_url: DEFAULT_API_URL.into(),
            sidebar_collapsed: false,
            last_route: None,
            modules: Default::default(),
        }
    }
}

pub fn data_dir() -> PathBuf {
    let dir = dirs::config_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("rtylr");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

fn path() -> PathBuf {
    data_dir().join("settings.json")
}

impl Settings {
    pub fn load() -> Self {
        let mut s: Settings = std::fs::read(path())
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        if let Ok(url) = std::env::var("RTYLR_API_URL") {
            if !url.trim().is_empty() {
                s.api_url = url;
            }
        }
        s
    }

    pub fn save(&self) {
        match serde_json::to_vec_pretty(self) {
            Ok(bytes) => {
                if let Err(e) = write_private(&path(), &bytes) {
                    log::warn!("could not save settings: {e}");
                }
            }
            Err(e) => log::warn!("could not encode settings: {e}"),
        }
    }

    pub fn module<T: for<'de> Deserialize<'de> + Default>(&self, key: &str) -> T {
        self.modules
            .get(key)
            .and_then(|v| serde_json::from_value(v.clone()).ok())
            .unwrap_or_default()
    }

    pub fn set_module<T: Serialize>(&mut self, key: &str, value: &T) {
        if let Ok(v) = serde_json::to_value(value) {
            self.modules.insert(key.to_string(), v);
        }
    }
}

/// Writes a file readable only by the current user.
pub(crate) fn write_private(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension("tmp");
    #[cfg(unix)]
    {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
    }
    #[cfg(not(unix))]
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(tmp, path)
}
