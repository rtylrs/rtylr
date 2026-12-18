//! Signed self-update, compatible with the manifest and minisign key the Tauri
//! POS already publishes at `pos-downloads.rtylr.com/latest.json`.
//!
//! Nothing is installed unless its signature verifies against the embedded
//! public key, and nothing is installed without the person's consent.

use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const MANIFEST_URL: &str = "https://pos-downloads.rtylr.com/latest.json";
/// Base64 of the minisign public key, as in `clients/pos/core/tauri.conf.json`.
const PUBLIC_KEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IEIxQTcyNUVDNzE1NDU5MDIKUldRQ1dWUng3Q1duc2N1c3Z3aDVINU9jRkdxRm1MNmF2VVZzUEQ0Vmo5RERTOCtQcEw3VWZpWkoK";
const MAX_ARTIFACT_BYTES: u64 = 512 * 1024 * 1024;

#[derive(Debug, Deserialize)]
pub struct Manifest {
    pub version: String,
    #[serde(default)]
    pub notes: Option<String>,
    pub platforms: BTreeMap<String, PlatformAsset>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PlatformAsset {
    pub url: String,
    pub signature: String,
}

#[derive(Debug)]
pub struct Update {
    pub version: String,
    pub notes: Option<String>,
    pub artifact: PathBuf,
}

/// Manifest keys to try for this build, most specific first.
fn platform_keys() -> Vec<String> {
    let os = match std::env::consts::OS {
        "macos" => "darwin",
        other => other,
    };
    let arch = std::env::consts::ARCH;
    let base = format!("{os}-{arch}");
    match os {
        "windows" => vec![format!("{base}-nsis"), base.clone(), format!("{base}-msi")],
        "linux" => vec![format!("{base}-appimage"), base],
        "darwin" => vec![format!("{base}-app"), base],
        _ => vec![base],
    }
}

fn parse_version(v: &str) -> Option<(u64, u64, u64)> {
    let core = v.trim().trim_start_matches('v').split(['-', '+']).next()?;
    let mut parts = core.split('.').map(|p| p.parse::<u64>().ok());
    Some((
        parts.next()??,
        parts.next().flatten().unwrap_or(0),
        parts.next().flatten().unwrap_or(0),
    ))
}

pub fn is_newer(candidate: &str, current: &str) -> bool {
    match (parse_version(candidate), parse_version(current)) {
        (Some(c), Some(cur)) => c > cur,
        _ => false,
    }
}

/// Tauri and cargo-packager publish keys and signatures base64-encoded;
/// accept the raw minisign text too.
fn decode_b64_text(b64: &str) -> Result<String, String> {
    use base64::Engine as _;
    if b64.trim_start().starts_with("untrusted comment:") {
        return Ok(b64.to_string());
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(b64.trim())
        .map_err(|e| format!("invalid base64: {e}"))?;
    String::from_utf8(bytes).map_err(|e| format!("invalid key text: {e}"))
}

/// Verifies `data` against a Tauri-style signature (base64 of the minisign
/// signature file) and public key (base64 of the minisign key file).
pub fn verify(data: &[u8], signature_b64: &str, public_key_b64: &str) -> Result<(), String> {
    let key = minisign_verify::PublicKey::decode(&decode_b64_text(public_key_b64)?)
        .map_err(|e| format!("bad public key: {e}"))?;
    let sig = minisign_verify::Signature::decode(&decode_b64_text(signature_b64)?)
        .map_err(|e| format!("bad signature: {e}"))?;
    key.verify(data, &sig, false)
        .map_err(|e| format!("signature mismatch: {e}"))
}

fn http() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(300)))
        .user_agent(concat!("rtylr-desktop/", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

/// Blocking: fetches the manifest and, when a newer signed build exists for
/// this platform, downloads and verifies it. Call from a background task.
pub fn check_and_download() -> Result<Option<Update>, String> {
    let agent = http();
    let manifest: Manifest = agent
        .get(MANIFEST_URL)
        .call()
        .map_err(|e| e.to_string())?
        .body_mut()
        .read_json()
        .map_err(|e| e.to_string())?;
    if !is_newer(&manifest.version, env!("CARGO_PKG_VERSION")) {
        return Ok(None);
    }
    let Some(asset) = platform_keys()
        .iter()
        .find_map(|k| manifest.platforms.get(k))
        .cloned()
    else {
        return Ok(None);
    };
    if !asset.url.starts_with("https://") {
        return Err("update URL is not HTTPS".into());
    }
    let bytes = agent
        .get(&asset.url)
        .call()
        .map_err(|e| e.to_string())?
        .body_mut()
        .with_config()
        .limit(MAX_ARTIFACT_BYTES)
        .read_to_vec()
        .map_err(|e| e.to_string())?;
    verify(&bytes, &asset.signature, PUBLIC_KEY)?;

    let name = asset
        .url
        .rsplit('/')
        .next()
        .filter(|n| !n.is_empty())
        .unwrap_or("rtylr-update");
    let dir = rtylr_core::settings::data_dir().join("updates");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let artifact = dir.join(name);
    std::fs::write(&artifact, &bytes).map_err(|e| e.to_string())?;
    Ok(Some(Update {
        version: manifest.version,
        notes: manifest.notes,
        artifact,
    }))
}

/// Hands a verified artifact to the platform installer. On success the caller
/// quits so the installer (or the relaunched app) can take over.
pub fn install(artifact: &Path) -> Result<(), String> {
    let name = artifact
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if cfg!(target_os = "windows") {
        let mut cmd = if name.ends_with(".msi") {
            let mut c = std::process::Command::new("msiexec");
            c.arg("/i").arg(artifact).arg("/passive");
            c
        } else {
            let mut c = std::process::Command::new(artifact);
            c.arg("/P").arg("/R");
            c
        };
        cmd.spawn().map(|_| ()).map_err(|e| e.to_string())
    } else if cfg!(target_os = "linux") {
        // An AppImage replaces itself; other installs update through the
        // package manager they came from.
        let target = std::env::var_os("APPIMAGE")
            .ok_or("this install isn't an AppImage; update it with your package manager")?;
        let target = PathBuf::from(target);
        let staged = target.with_extension("new");
        std::fs::copy(artifact, &staged).map_err(|e| e.to_string())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&staged, std::fs::Permissions::from_mode(0o755))
                .map_err(|e| e.to_string())?;
        }
        std::fs::rename(&staged, &target).map_err(|e| e.to_string())?;
        std::process::Command::new(&target)
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    } else if cfg!(target_os = "macos") {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let bundle = exe
            .ancestors()
            .find(|p| p.extension().is_some_and(|e| e == "app"))
            .ok_or("not running from an .app bundle")?
            .to_path_buf();
        let parent = bundle.parent().ok_or("bundle has no parent directory")?;
        let staging = parent.join(".rtylr-update");
        let _ = std::fs::remove_dir_all(&staging);
        std::fs::create_dir_all(&staging).map_err(|e| e.to_string())?;
        let status = std::process::Command::new("tar")
            .arg("-xzf")
            .arg(artifact)
            .arg("-C")
            .arg(&staging)
            .status()
            .map_err(|e| e.to_string())?;
        if !status.success() {
            return Err("could not unpack the update".into());
        }
        let new_app = std::fs::read_dir(&staging)
            .map_err(|e| e.to_string())?
            .flatten()
            .map(|e| e.path())
            .find(|p| p.extension().is_some_and(|e| e == "app"))
            .ok_or("update archive has no .app")?;
        let backup = bundle.with_extension("app.old");
        let _ = std::fs::remove_dir_all(&backup);
        std::fs::rename(&bundle, &backup).map_err(|e| e.to_string())?;
        if let Err(e) = std::fs::rename(&new_app, &bundle) {
            let _ = std::fs::rename(&backup, &bundle);
            return Err(e.to_string());
        }
        let _ = std::fs::remove_dir_all(&backup);
        let _ = std::fs::remove_dir_all(&staging);
        std::process::Command::new("open")
            .arg("-n")
            .arg(&bundle)
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    } else {
        Err("self-update isn't supported on this platform".into())
    }
}

#[cfg(test)]
mod tests {
    use super::{is_newer, platform_keys, verify, PUBLIC_KEY};

    #[test]
    fn compares_versions_numerically() {
        assert!(is_newer("0.10.0", "0.9.9"));
        assert!(is_newer("v1.0.0", "0.99.0"));
        assert!(!is_newer("0.1.0", "0.1.0"));
        assert!(!is_newer("0.1.0-beta", "0.1.0"));
        assert!(!is_newer("garbage", "0.1.0"));
    }

    #[test]
    fn always_offers_the_bare_platform_key() {
        let keys = platform_keys();
        let bare = format!(
            "{}-{}",
            if std::env::consts::OS == "macos" {
                "darwin"
            } else {
                std::env::consts::OS
            },
            std::env::consts::ARCH
        );
        assert!(keys.contains(&bare));
    }

    // A throwaway minisign keypair; the private half was discarded.
    const TEST_KEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXkgRTMwRTg0OTJFQkZCOEVFMApSV1RnanZ2cmtvUU80N2pzd3pmMkZGbjZWbVpMSzZLNGNKcHN0Tm1NZzM3S2RNa0lRME1hN2VGcwo=";
    const TEST_SIG: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIG1pbmlzaWduIHNlY3JldCBrZXkKUlVUZ2p2dnJrb1FPNHp0VGlVelhFOEk3OVBuNnE2ZXBxVDFWN2Q2cERTaVIrQ1VJYlZmT2p1V2dlZGkwNmJVV3lPZStFaVR0c21DajhVSGUwNDEvYXNDNWtDL3FqdHRlOWdFPQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk2OTExNTQ3CWZpbGU6cGF5bG9hZC5iaW4JaGFzaGVkClFrR2xJSExROStXZGExT0NTbHc0VktDWWVoQmRXU3ZqSVVZK0ZNNTg2eXNKWGNxM2dTbkVTbC9BbjdLTE12MDVKUU8rM0FmM2hnTUVpTFdRKytibERnPT0K";

    #[test]
    fn accepts_only_the_exact_signed_payload_and_key() {
        assert_eq!(verify(b"rtylr update payload", TEST_SIG, TEST_KEY), Ok(()));
        assert!(verify(b"rtylr update payload!", TEST_SIG, TEST_KEY).is_err());
        assert!(verify(b"rtylr update payload", TEST_SIG, PUBLIC_KEY).is_err());
    }

    #[test]
    fn rejects_tampered_or_malformed_signatures() {
        assert!(verify(b"payload", "not-base64!", PUBLIC_KEY).is_err());
        assert!(verify(b"payload", PUBLIC_KEY, PUBLIC_KEY).is_err());
    }
}
