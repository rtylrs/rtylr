use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use subtle::ConstantTimeEq;

pub enum Access {
    Signed,
    PublicOrTenant(Option<i64>),
}

pub(crate) fn escape(value: &str) -> String {
    url::form_urlencoded::byte_serialize(value.as_bytes())
        .collect::<String>()
        .replace('*', "%2A")
        .replace("%7E", "~")
}

pub fn signed(secret: &str, path: &str, raw: &str, now: i64) -> Result<bool, &'static str> {
    let pairs: Vec<_> = url::form_urlencoded::parse(raw.as_bytes()).collect();
    let first = |key: &str| {
        pairs
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.trim().to_owned())
            .unwrap_or_default()
    };
    let sig = first("sig");
    let expires = first("expires");
    if sig.is_empty() && expires.is_empty() {
        return Ok(false);
    }
    if sig.is_empty() || expires.is_empty() {
        return Err("invalid signed url");
    }
    if secret.is_empty() {
        return Err("signed delivery is not configured");
    }
    let expiry = expires
        .parse::<i64>()
        .ok()
        .filter(|v| *v > 0)
        .ok_or("invalid signed url expiry")?;
    if now > expiry {
        return Err("signed url expired");
    }
    let expected = signature(secret, path, pairs);
    if !bool::from(sig.as_bytes().ct_eq(expected.as_bytes())) {
        return Err("invalid signed url");
    }
    Ok(true)
}

pub(crate) fn signature(
    secret: &str,
    path: &str,
    mut pairs: Vec<(std::borrow::Cow<'_, str>, std::borrow::Cow<'_, str>)>,
) -> String {
    pairs.retain(|(key, _)| key != "sig");
    pairs.sort_unstable();
    let canonical = pairs
        .iter()
        .map(|(k, v)| format!("{}={}", escape(k), escape(v)))
        .collect::<Vec<_>>()
        .join("&");
    let mut mac =
        Hmac::<Sha256>::new_from_slice(secret.as_bytes()).expect("HMAC accepts any key length");
    mac.update(path.as_bytes());
    mac.update(b"\n");
    mac.update(canonical.as_bytes());
    URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes())
}

pub fn analysis_tag(id: &str, metric: &str) -> String {
    format!("\"{}\"", cache_key(&["image-analysis", id, metric]))
}

pub fn cache_key(parts: &[&str]) -> String {
    let mut digest = Sha256::new();
    for part in parts {
        digest.update(part.as_bytes());
        digest.update([0]);
    }
    format!("{:x}", digest.finalize())[..32].to_owned()
}

pub const INPUTS: &[&str] = &[
    "avif", "gif", "heic", "heif", "jpeg", "jxl", "png", "tiff", "webp",
];

pub const METRICS: &[&str] = &["info", "blurhash", "average-color", "phash"];
pub const VIDEO_TYPES: &[&str] = &["video/mp4", "video/webm", "video/quicktime"];

#[cfg(test)]
mod tests {
    use super::signed;

    #[test]
    fn delivery_grant_is_bound_to_resource_query_and_expiry() {
        let path = "/images/a/analyze";
        let query = "v=~&metric=phash&v=a%20b&v=*&expires=123&sig=tsjiJKzU0Mr51k9zU90Bt44oc_wXdaRpuLsPWGkHKF4";
        assert_eq!(signed("test-key", path, query, 123), Ok(true));
        assert!(signed("test-key", "/images/b/analyze", query, 123).is_err());
        assert!(signed("test-key", path, &query.replace("phash", "info"), 123).is_err());
        assert!(signed("test-key", path, query, 124).is_err());
        assert!(signed("test-key", path, "expires=123", 100).is_err());
        assert_eq!(signed("test-key", path, "metric=info", 100), Ok(false));
    }
}

pub fn presets() -> BTreeMap<&'static str, &'static str> {
    BTreeMap::from([
        ("thumb", "w_150,h_150,c_fill,g_auto,r_6,f_auto,q_auto"),
        ("thumbnail", "w_150,h_150,c_fill,g_auto,r_6,f_auto,q_auto"),
        ("micro", "w_48,h_48,c_fill,g_auto,r_4,f_auto,q_auto:eco"),
        ("icon", "w_96,h_96,c_pad,b_transparent,f_auto,q_auto"),
        ("avatar", "w_200,h_200,c_fill,g_auto,r_max,f_auto,q_auto"),
        (
            "avatar-large",
            "w_512,h_512,c_fill,g_auto,r_max,f_auto,q_auto",
        ),
        ("card", "w_400,h_300,c_fill,g_auto,f_auto,q_auto"),
        ("card-2x", "w_800,h_600,c_fill,g_auto,f_auto,q_auto"),
        ("gallery", "w_1200,h_900,c_fill,g_auto,f_auto,q_auto"),
        (
            "gallery-thumb",
            "w_320,h_240,c_fill,g_auto,f_auto,q_auto:eco",
        ),
        ("hero", "w_1600,h_600,c_fill,g_auto,f_auto,q_auto"),
        ("hero-tall", "w_1600,h_900,c_fill,g_auto,f_auto,q_auto"),
        ("banner", "w_1920,h_640,c_fill,g_auto,f_auto,q_auto"),
        ("og", "w_1200,h_630,c_fill,g_auto,f_auto,q_auto"),
        ("story", "w_1080,h_1920,c_fill,g_auto,f_auto,q_auto"),
        ("email", "w_720,c_limit,f_auto,q_auto:eco"),
        ("email-hero", "w_1200,h_480,c_fill,g_auto,f_auto,q_auto:eco"),
        ("blur", "w_64,c_fit,e_blur:1000,f_auto,q_auto:low"),
        ("lqip", "w_32,c_fit,e_blur:1200,f_auto,q_auto:low"),
        ("placeholder", "w_48,c_fit,e_blur:1000,f_auto,q_auto:low"),
        ("square", "w_800,h_800,c_fill,g_auto,f_auto,q_auto"),
        ("product", "w_900,h_900,c_pad,b_ffffff,f_auto,q_auto"),
        (
            "product-thumb",
            "w_300,h_300,c_pad,b_ffffff,f_auto,q_auto:eco",
        ),
        ("product-card", "w_600,h_600,c_pad,b_ffffff,f_auto,q_auto"),
        ("pos", "w_640,h_640,c_pad,b_ffffff,f_auto,q_auto"),
        ("pos-thumb", "w_180,h_180,c_pad,b_ffffff,f_auto,q_auto:eco"),
        ("pos-detail", "w_1024,h_1024,c_pad,b_ffffff,f_auto,q_auto"),
        ("receipt", "w_512,c_fit,b_ffffff,f_auto,q_auto:eco"),
        ("logo", "w_512,c_limit,b_transparent,f_auto,q_auto"),
        ("favicon", "w_64,h_64,c_pad,b_transparent,f_auto,q_auto"),
    ])
}
