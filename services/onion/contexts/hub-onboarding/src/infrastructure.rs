use async_trait::async_trait;
use sqlx::mysql::MySqlPool;

use crate::application::OnboardingRepository;

#[derive(Clone)]
pub struct SqlxOnboardingRepository {
    pool: MySqlPool,
}

impl SqlxOnboardingRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl OnboardingRepository for SqlxOnboardingRepository {
    async fn mark_onboarded(&self, user_id: i64) -> Result<(), String> {
        sqlx::query("UPDATE users SET onboarded = TRUE WHERE id = ?")
            .bind(user_id)
            .execute(&self.pool)
            .await
            .map_err(|error| error.to_string())?;
        Ok(())
    }
}
