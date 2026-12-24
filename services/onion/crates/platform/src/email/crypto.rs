use crate::config::env_trimmed;
use base64::{engine::general_purpose::STANDARD, Engine};
use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM};

const PREFIX: &str = "enc:v1:";
pub(super) struct Keys {
    current: Option<LessSafeKey>,
    previous: Vec<LessSafeKey>,
    configured: bool,
}
fn key(s: &str) -> Option<LessSafeKey> {
    let bytes = STANDARD
        .decode(s)
        .ok()
        .filter(|v| v.len() == 32)
        .or_else(|| hex::decode(s).ok())?;
    Some(LessSafeKey::new(
        UnboundKey::new(&AES_256_GCM, &bytes).ok()?,
    ))
}
impl Keys {
    pub fn load() -> Self {
        Self::new(
            &env_trimmed("EMAIL_ENCRYPTION_KEY"),
            &env_trimmed("EMAIL_ENCRYPTION_PREVIOUS_KEYS"),
        )
    }
    fn new(current: &str, previous: &str) -> Self {
        Self {
            current: key(current),
            previous: previous.split(',').filter_map(|s| key(s.trim())).collect(),
            configured: !current.is_empty() || !previous.is_empty(),
        }
    }
    pub fn seal(&self, body: &str) -> String {
        if body.is_empty() || body.starts_with(PREFIX) || !self.configured {
            return body.into();
        }
        self.encrypt(body)
            .unwrap_or_else(|| "enc:v1:invalid-key".into())
    }
    fn encrypt(&self, body: &str) -> Option<String> {
        let mut nonce = [0; 12];
        getrandom::fill(&mut nonce).ok()?;
        let mut bytes = body.as_bytes().to_vec();
        self.current
            .as_ref()?
            .seal_in_place_append_tag(
                Nonce::assume_unique_for_key(nonce),
                Aad::empty(),
                &mut bytes,
            )
            .ok()?;
        let mut sealed = nonce.to_vec();
        sealed.extend(bytes);
        Some(format!("{PREFIX}{}", STANDARD.encode(sealed)))
    }
    pub fn open(&self, body: &str) -> Option<String> {
        let Some(raw) = body.strip_prefix(PREFIX) else {
            return Some(body.into());
        };
        let bytes = STANDARD.decode(raw).ok()?;
        let (nonce, ciphertext) = bytes.split_at_checked(12)?;
        self.current.iter().chain(&self.previous).find_map(|k| {
            let mut buf = ciphertext.to_vec();
            let plain = k
                .open_in_place(
                    Nonce::try_assume_unique_for_key(nonce).ok()?,
                    Aad::empty(),
                    &mut buf,
                )
                .ok()?;
            String::from_utf8(plain.to_vec())
                .ok()
                .filter(|s| !s.is_empty())
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rotates_without_plaintext_fallback_on_invalid_configuration() {
        let old = Keys::new(&hex::encode([7; 32]), "");
        let new = Keys::new(&STANDARD.encode([8; 32]), &STANDARD.encode([7; 32]));
        let sealed = old.seal("مرحبا");
        assert_eq!(new.open(&sealed).as_deref(), Some("مرحبا"));
        assert!(old.open(&new.seal("message")).is_none());
        assert!(new
            .open(&Keys::new("invalid", "").seal("message"))
            .is_none());
        assert_eq!(new.open("legacy").as_deref(), Some("legacy"));
        assert!(new.open("enc:v1:AA==").is_none());
    }
}
