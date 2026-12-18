use std::time::Duration;
use tokio::sync::Mutex;
use tokio::time::{sleep_until, Instant};

pub struct Mailer {
    client: reqwest::Client,
    key: String,
    next: Mutex<Instant>,
}

impl Mailer {
    pub fn new(key: String) -> Self {
        Self {
            client: reqwest::Client::new(),
            key,
            next: Mutex::new(Instant::now()),
        }
    }

    pub async fn send(
        &self,
        to: &str,
        subject: &str,
        html: &str,
        text: &str,
    ) -> Result<(), String> {
        if self.key.is_empty() {
            return Err("email sending disabled".into());
        }
        self.wait_for_slot().await;
        let response = self
            .client
            .post("https://api.resend.com/emails")
            .bearer_auth(&self.key)
            .json(&serde_json::json!({
                "from": "rtylr <noreply@voxire.com>",
                "to": [to], "subject": subject, "html": html, "text": text
            }))
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .map_err(|err| format!("failed to send email: {err}"))?;
        match response.json::<ProviderResponse>().await {
            Ok(sent) if !sent.id.is_empty() => Ok(()),
            _ => Err("failed to send email: missing delivery id".into()),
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
