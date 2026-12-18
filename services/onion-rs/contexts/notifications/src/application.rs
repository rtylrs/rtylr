use crate::domain::UNSUBSCRIBE_LINK_LIFETIME;
use chrono::{DateTime, Utc};

#[async_trait::async_trait]
pub trait UnsubscribeLinks: Send + Sync {
    async fn delete_before(&self, cutoff: DateTime<Utc>) -> Result<(), String>;
}

pub async fn clean_unsubscribe_links(
    store: &dyn UnsubscribeLinks,
    now: DateTime<Utc>,
) -> Result<(), String> {
    store.delete_before(now - UNSUBSCRIBE_LINK_LIFETIME).await
}
