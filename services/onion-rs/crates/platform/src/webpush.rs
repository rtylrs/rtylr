use crate::config::env_trimmed;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};

pub struct Subscription {
    pub endpoint: String,
    pub p256dh: String,
    pub auth: String,
}

impl Subscription {
    pub fn valid(&self) -> bool {
        let Some((scheme, rest)) = self.endpoint.split_once("://") else {
            return false;
        };
        let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
        if self.endpoint.len() > 1024
            || !scheme.eq_ignore_ascii_case("https")
            || authority.contains(['@', ':', '\\'])
            || self.endpoint.contains(['\r', '\n', '\t'])
        {
            return false;
        }
        let Ok(url) = url::Url::parse(&self.endpoint) else {
            return false;
        };
        let Some(host) = url.host_str() else {
            return false;
        };
        let known = matches!(host, "fcm.googleapis.com" | "web.push.apple.com")
            || host.ends_with(".push.services.mozilla.com")
            || host.ends_with(".notify.windows.com");
        let decode = |s: &str| URL_SAFE_NO_PAD.decode(s.trim().trim_end_matches('='));
        known
            && host.eq_ignore_ascii_case(authority)
            && decode(&self.p256dh).is_ok_and(|b| b.len() == 65 && b[0] == 4)
            && decode(&self.auth).is_ok_and(|b| b.len() == 16)
    }
}

pub fn public_key() -> String {
    let decode = |key| URL_SAFE_NO_PAD.decode(env_trimmed(key).trim_end_matches('='));
    let Ok(public) = decode("WEB_PUSH_VAPID_PUBLIC_KEY") else {
        return String::new();
    };
    if public.len() != 65
        || public[0] != 4
        || !decode("WEB_PUSH_VAPID_PRIVATE_KEY").is_ok_and(|k| k.len() == 32)
        || env_trimmed("WEB_PUSH_SUBJECT") == "mailto:"
    {
        return String::new();
    }
    URL_SAFE_NO_PAD.encode(public)
}
