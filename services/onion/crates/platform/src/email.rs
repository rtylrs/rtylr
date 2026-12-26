use std::time::Duration;
mod crypto;
pub mod queue;
pub fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&#34;")
        .replace('\'', "&#39;")
}

/// Whether two addresses are equal, ignoring capitals and outer spaces.
pub fn same_address(left: &str, right: &str) -> bool {
    let left = left.trim().to_lowercase();
    !left.is_empty() && left == right.trim().to_lowercase()
}

use tokio::sync::Mutex;
use tokio::time::{sleep_until, Instant};

pub struct Mailer {
    client: reqwest::Client,
    base_url: String,
    key: String,
    next: Mutex<Instant>,
}

impl Mailer {
    pub fn new(key: String) -> Self {
        Self::with_base_url(key, "https://api.resend.com".into())
    }

    /// Points the mailer at another provider address, so tests never reach Resend.
    pub fn with_base_url(key: String, base_url: String) -> Self {
        Self {
            client: reqwest::Client::new(),
            base_url,
            key,
            next: Mutex::new(Instant::now()),
        }
    }

    pub fn enabled(&self) -> bool {
        !self.key.is_empty()
    }

    pub async fn send(
        &self,
        to: &str,
        subject: &str,
        html: &str,
        text: &str,
    ) -> Result<(), String> {
        let message = queue::Message {
            to: to.into(),
            subject: subject.into(),
            html: html.into(),
            text: text.into(),
            ..Default::default()
        };
        self.deliver(&message, "")
            .await
            .map(|_| ())
            .map_err(|e| e.message)
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn send_with(
        &self,
        to: &[String],
        subject: &str,
        html: &str,
        text: &str,
        from: &str,
        reply_to: &str,
    ) -> Result<String, String> {
        if self.key.is_empty() {
            return Err("email sending disabled".into());
        }
        if to.is_empty() {
            return Ok(String::new());
        }
        self.wait_for_slot().await;
        let mut body = serde_json::json!({
            "from": if from.is_empty(){"rtylr <noreply@voxire.com>"}else{from},
            "to": to,
            "subject": subject,
            "html": html,
            "text": text
        });
        if !reply_to.is_empty() {
            body["reply_to"] = reply_to.into();
        }
        let response = self
            .client
            .post(format!("{}/emails", self.base_url))
            .bearer_auth(&self.key)
            .json(&body)
            .send()
            .await
            .map_err(|err| format!("failed to send email: {err}"))?;
        if response.status().as_u16() == 429 {
            return Err("email provider rate limited the request".into());
        }
        let response = response
            .error_for_status()
            .map_err(|err| format!("failed to send email: {err}"))?;
        match response.json::<ProviderResponse>().await {
            Ok(sent) if !sent.id.is_empty() => Ok(sent.id),
            _ => Err("failed to send email: missing delivery id".into()),
        }
    }

    /// Returns the provider's message id. Resend answers a repeated
    /// `idempotency_key` with the first send's id for 24 hours instead of
    /// sending again.
    async fn deliver(
        &self,
        message: &queue::Message,
        idempotency_key: &str,
    ) -> Result<String, SendError> {
        if self.key.is_empty() {
            return Err(SendError::new("email sending disabled"));
        }
        self.wait_for_slot().await;
        let mut body = serde_json::json!({
            "from": if message.from.is_empty(){"rtylr <noreply@voxire.com>"}else{&message.from},
            "to":[message.to],"subject":message.subject,"html":message.html,"text":message.text
        });
        if !message.reply_to.is_empty() {
            body["reply_to"] = message.reply_to.clone().into();
        }
        let mut request = self
            .client
            .post(format!("{}/emails", self.base_url))
            .bearer_auth(&self.key)
            .json(&body);
        if !idempotency_key.is_empty() {
            request = request.header("Idempotency-Key", idempotency_key);
        }
        let response = request
            .send()
            .await
            .map_err(|err| SendError::new(format!("failed to send email: {err}")))?;
        if response.status().as_u16() == 429 {
            let delay = response
                .headers()
                .get("retry-after")
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.parse::<i64>().ok())
                .filter(|n| *n > 0)
                .unwrap_or(60);
            return Err(SendError {
                message: "email provider rate limited the request".into(),
                retry: Some(delay),
            });
        }
        let response = response
            .error_for_status()
            .map_err(|err| SendError::new(format!("failed to send email: {err}")))?;
        match response.json::<ProviderResponse>().await {
            Ok(sent) if !sent.id.is_empty() => Ok(sent.id),
            _ => Err(SendError::new("failed to send email: missing delivery id")),
        }
    }

    async fn wait_for_slot(&self) {
        let scheduled = {
            let mut next = self.next.lock().await;
            let slot = (*next).max(Instant::now());
            *next = slot + Duration::from_millis(100);
            slot
        };
        sleep_until(scheduled).await;
    }

    pub async fn add_contact(&self, audience: &str, email: &str) -> Result<String, ContactError> {
        if self.key.is_empty() {
            return Err(ContactError::Credentials);
        }
        self.wait_for_slot().await;
        let response = self
            .client
            .post(format!(
                "https://api.resend.com/audiences/{audience}/contacts"
            ))
            .bearer_auth(&self.key)
            .json(&serde_json::json!({"email":email.trim().to_lowercase(),"audience_id":audience}))
            .send()
            .await
            .map_err(|e| ContactError::Rejected(e.without_url().to_string()))?;
        let status = response.status();
        if matches!(status.as_u16(), 401 | 403) {
            return Err(ContactError::Credentials);
        }
        let result = response
            .json::<ProviderResponse>()
            .await
            .map_err(|_| ContactError::Rejected(format!("invalid Resend response ({status})")))?;
        if status.is_success() {
            return Ok(result.id);
        }
        let details = format!("{} {}", result.name, result.message).to_ascii_lowercase();
        if [
            "401",
            "403",
            "unauthorized",
            "forbidden",
            "restricted to only send emails",
            "restricted_api_key",
            "invalid api key",
            "api key is invalid",
        ]
        .iter()
        .any(|token| details.contains(*token))
        {
            return Err(ContactError::Credentials);
        }
        Err(ContactError::Rejected(if result.message.is_empty() {
            status.to_string()
        } else {
            result.message
        }))
    }
}
struct SendError {
    message: String,
    retry: Option<i64>,
}
impl SendError {
    fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            retry: None,
        }
    }
}

#[derive(Default, serde::Deserialize)]
#[serde(default)]
struct ProviderResponse {
    id: String,
    name: String,
    message: String,
}

pub enum ContactError {
    Credentials,
    Rejected(String),
}

#[cfg(test)]
mod tests {
    use super::same_address;

    #[test]
    fn addresses_are_equal_ignoring_capitals_and_outer_spaces() {
        assert!(same_address("Sam@Example.test", " sam@example.test "));
        assert!(!same_address("sam@example.test", "kim@example.test"));
        assert!(!same_address("", " "));
    }
}
