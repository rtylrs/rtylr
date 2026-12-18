use crate::domain::{Notice, Page};
use onion_platform::{auth::AuthUser, tenant::TenantResolver};
use std::sync::Arc;

pub struct Recipient {
    pub business: i64,
    pub user: i64,
}

#[async_trait::async_trait]
pub trait NotificationStore: Send + Sync {
    async fn list(&self, recipient: Recipient, page: &Page) -> Result<(Vec<Notice>, i64), String>;
    async fn mark_read(&self, recipient: Recipient, id: Option<i64>) -> Result<(), String>;
}

pub struct Inbox {
    pub(crate) store: Arc<dyn NotificationStore>,
    tenant: Arc<dyn TenantResolver>,
}

impl Inbox {
    pub fn new(store: Arc<dyn NotificationStore>, tenant: Arc<dyn TenantResolver>) -> Self {
        Self { store, tenant }
    }
    pub(crate) async fn recipient(&self, auth: &AuthUser) -> Result<Recipient, String> {
        let business = self
            .tenant
            .resolve_business_id(auth.business_id, auth.user_id)
            .await?;
        Ok(Recipient {
            business,
            user: auth.user_id,
        })
    }
}
