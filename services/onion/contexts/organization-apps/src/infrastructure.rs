use std::collections::HashMap;

use async_trait::async_trait;
use sqlx::mysql::MySqlPool;

use crate::application::AppRepository;

#[derive(Clone)]
pub struct SqlxAppRepository {
    pool: MySqlPool,
}

impl SqlxAppRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl AppRepository for SqlxAppRepository {
    async fn get_enabled_addons(&self, business_id: i64) -> Result<HashMap<String, bool>, String> {
        let ids = sqlx::query_scalar::<_, String>(
            "SELECT addon_id FROM business_addons \
             WHERE business_id = ? AND is_enabled = 1 LIMIT 100",
        )
        .bind(business_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(ids.into_iter().map(|id| (id, true)).collect())
    }
}
