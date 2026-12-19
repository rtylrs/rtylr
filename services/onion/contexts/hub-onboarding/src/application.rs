use std::sync::Arc;

use async_trait::async_trait;

#[async_trait]
pub trait OnboardingRepository: Send + Sync {
    async fn mark_onboarded(&self, user_id: i64) -> Result<(), String>;
}

pub struct OnboardingService {
    repository: Arc<dyn OnboardingRepository>,
}

impl OnboardingService {
    pub fn new(repository: Arc<dyn OnboardingRepository>) -> Self {
        Self { repository }
    }

    pub async fn mark_onboarded(&self, user_id: i64) -> Result<(), String> {
        self.repository.mark_onboarded(user_id).await
    }
}
