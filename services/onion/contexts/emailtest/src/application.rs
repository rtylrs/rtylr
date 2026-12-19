use std::sync::Arc;

use serde_json::Value;

use crate::domain;

#[async_trait::async_trait]
pub trait EmailQueue: Send + Sync {
    async fn enqueue(&self, message: &onion_platform::email::queue::Message) -> Result<(), String>;
}

#[derive(Clone)]
pub struct EmailTestService {
    queue: Arc<dyn EmailQueue>,
}

impl EmailTestService {
    pub fn new(queue: Arc<dyn EmailQueue>) -> Self {
        Self { queue }
    }

    pub fn templates(&self) -> Vec<String> {
        domain::available()
            .iter()
            .map(|template| (*template).to_string())
            .collect()
    }

    pub async fn send(
        &self,
        template: &str,
        to: &str,
        subject: &str,
        data: &Value,
    ) -> Result<(), String> {
        let html = domain::render(template, data)?;
        let text = domain::html_to_text(&html);
        self.queue
            .enqueue(&onion_platform::email::queue::Message {
                to: to.to_string(),
                subject: subject.to_string(),
                html,
                text,
                priority: 1,
                ..Default::default()
            })
            .await
    }
}
