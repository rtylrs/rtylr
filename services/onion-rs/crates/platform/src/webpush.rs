use crate::config::env_trimmed;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};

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
