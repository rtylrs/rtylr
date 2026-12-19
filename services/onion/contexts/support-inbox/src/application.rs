use std::sync::Arc;

use async_trait::async_trait;

use crate::domain::InboxItem;

#[async_trait]
pub trait InboxRepository: Send + Sync {
    async fn list(
        &self,
        business_id: i64,
        page: i32,
        page_size: i32,
    ) -> Result<(Vec<InboxItem>, i64), String>;
    async fn unread_count(&self, business_id: i64) -> Result<i64, String>;
}

pub struct SupportInboxService {
    repository: Arc<dyn InboxRepository>,
}

impl SupportInboxService {
    pub fn new(repository: Arc<dyn InboxRepository>) -> Self {
        Self { repository }
    }

    pub async fn list(
        &self,
        business_id: i64,
        page: i32,
        page_size: i32,
    ) -> Result<(Vec<InboxItem>, i64), String> {
        self.repository.list(business_id, page, page_size).await
    }

    pub async fn unread_count(&self, business_id: i64) -> Result<i64, String> {
        self.repository.unread_count(business_id).await
    }
}
