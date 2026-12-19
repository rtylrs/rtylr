use crate::config::env_trimmed;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use std::time::Duration;
use web_push_native::{jwt_simple::algorithms::ES256KeyPair, p256::PublicKey, WebPushBuilder};

pub enum Delivery {
    Accepted,
    Gone,
}

pub struct Sender {
    client: reqwest::Client,
    key: ES256KeyPair,
    subject: String,
}

impl Sender {
    pub fn from_env() -> Option<Self> {
        if public_key().is_empty() {
            return None;
        }
        let private = URL_SAFE_NO_PAD
            .decode(env_trimmed("WEB_PUSH_VAPID_PRIVATE_KEY").trim_end_matches('='))
            .ok()?;
        let subject = env_trimmed("WEB_PUSH_SUBJECT");
        let subject = if subject.is_empty() {
            "mailto:info@voxire.com".into()
        } else if subject.starts_with("https:") || subject.starts_with("mailto:") {
            subject
        } else {
            format!("mailto:{subject}")
        };
        Some(Self {
            client: reqwest::Client::builder()
                .timeout(Duration::from_secs(10))
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .ok()?,
            key: ES256KeyPair::from_bytes(&private).ok()?,
            subject,
        })
    }
    fn request(
        &self,
        sub: &Subscription,
        payload: &[u8],
        topic: &str,
        ttl: Duration,
        urgency: &str,
    ) -> Result<reqwest::Request, &'static str> {
        if !sub.valid() {
            return Err("invalid subscription");
        }
        let decode = |s: &str| {
            URL_SAFE_NO_PAD
                .decode(s.trim().trim_end_matches('='))
                .map_err(|_| "invalid subscription key")
        };
        let key = PublicKey::from_sec1_bytes(&decode(&sub.p256dh)?)
            .map_err(|_| "invalid browser public key")?;
        let auth = decode(&sub.auth)?
            .try_into()
            .map_err(|_| "invalid browser secret")?;
        let mut request = WebPushBuilder::new(
            sub.endpoint.parse().map_err(|_| "invalid push endpoint")?,
            key,
            auth,
        )
        .with_valid_duration(ttl)
        .with_vapid(&self.key, &self.subject)
        .build(payload)
        .map_err(|_| "push encryption failed")?;
        request
            .headers_mut()
            .insert("urgency", urgency.parse().map_err(|_| "invalid urgency")?);
        if !topic.is_empty() {
            request
                .headers_mut()
                .insert("topic", topic.parse().map_err(|_| "invalid topic")?);
        }
        reqwest::Request::try_from(request).map_err(|_| "invalid push request")
    }
    pub async fn send(
        &self,
        sub: &Subscription,
        payload: &[u8],
        topic: &str,
        ttl: Duration,
        urgency: &str,
    ) -> Result<Delivery, &'static str> {
        let request = self.request(sub, payload, topic, ttl, urgency)?;
        let response = self
            .client
            .execute(request)
            .await
            .map_err(|_| "push request failed")?;
        match response.status().as_u16() {
            200..=299 => Ok(Delivery::Accepted),
            404 | 410 => Ok(Delivery::Gone),
            _ => Err("push rejected"),
        }
    }
}

pub struct Subscription {
    pub endpoint: String,
    pub p256dh: String,
    pub auth: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use web_push_native::p256::{elliptic_curve::sec1::ToSec1Point, SecretKey};

    #[test]
    fn builds_an_encrypted_request_only_for_browser_services() {
        let sender = Sender {
            client: reqwest::Client::new(),
            key: ES256KeyPair::from_bytes(&[7; 32]).unwrap(),
            subject: "mailto:test@example.invalid".into(),
        };
        let browser = SecretKey::from_slice(&[8; 32]).unwrap();
        let auth = [9; 16];
        let mut sub = Subscription {
            endpoint: "https://fcm.googleapis.com/example".into(),
            p256dh: URL_SAFE_NO_PAD.encode(browser.public_key().to_sec1_point(false).as_bytes()),
            auth: URL_SAFE_NO_PAD.encode(auth),
        };
        let payload = b"synthetic ticket";
        let request = sender
            .request(&sub, payload, "pager-1", Duration::from_secs(600), "high")
            .unwrap();
        assert!(request.headers().contains_key("authorization"));
        let encrypted = request.body().unwrap().as_bytes().unwrap();
        assert_eq!(
            web_push_native::decrypt(encrypted.to_vec(), &browser, &auth).unwrap(),
            payload
        );
        for endpoint in [
            "https://fcm.googleapis.com.invalid/test",
            "https://fcm.googleapis.com:443/test",
            "https://foo@web.push.apple.com/test",
            "http://web.push.apple.com/test",
        ] {
            sub.endpoint = endpoint.into();
            assert!(!sub.valid());
        }
    }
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
