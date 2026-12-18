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
        let scheduled = {
            let mut next = self.next.lock().await;
            let slot = (*next).max(Instant::now());
            *next = slot + Duration::from_millis(100);
            slot
        };
        sleep_until(scheduled).await;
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
        #[derive(serde::Deserialize)]
        struct Sent {
            id: String,
        }
        match response.json::<Sent>().await {
            Ok(sent) if !sent.id.is_empty() => Ok(()),
            _ => Err("failed to send email: missing delivery id".into()),
        }
    }
}
