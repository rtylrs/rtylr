use crate::domain::{direct_status, OrderError, Snapshot};
use onion_platform::backplane::Backplane;
use std::sync::Arc;

#[async_trait::async_trait]
pub trait Repository: Send + Sync {
    async fn snapshot(&self, business: i64, id: i64) -> Result<Snapshot, OrderError>;
    async fn set_status(&self, business: i64, id: i64, status: &str) -> Result<(), OrderError>;
}

#[derive(Clone)]
pub struct Orders {
    pub repository: Arc<dyn Repository>,
    pub backplane: Arc<Backplane>,
}

impl Orders {
    pub async fn set_status(&self, business: i64, id: i64, status: &str) -> Result<(), OrderError> {
        direct_status(status)?;
        self.repository.set_status(business, id, status).await?;
        self.backplane
            .invalidate(&[format!("cache:order:{business}:*")])
            .await;
        self.backplane
            .publish(&format!("business:{business}"), "pos:order:updated", id)
            .await;
        Ok(())
    }
}
