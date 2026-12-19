use async_trait::async_trait;
use sqlx::mysql::MySqlPool;

use crate::application::EmailQueue;

pub struct SqlxEmailQueue {
    pool: MySqlPool,
}

impl SqlxEmailQueue {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl EmailQueue for SqlxEmailQueue {
    async fn enqueue(&self, message: &onion_platform::email::queue::Message) -> Result<(), String> {
        onion_platform::email::queue::enqueue(&self.pool, message)
            .await
            .map_err(|error| error.to_string())
    }
}
