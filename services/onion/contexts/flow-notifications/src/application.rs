use crate::domain::{Notice, Page};
use onion_notifications::{application::Inbox as SharedInbox, domain::Change};
use onion_platform::auth::AuthUser;
use std::sync::Arc;

pub use onion_notifications::domain::Recipient;

#[async_trait::async_trait]
pub trait NotificationStore: Send + Sync {
    async fn list(&self, recipient: Recipient, page: &Page) -> Result<(Vec<Notice>, i64), String>;
}

pub struct Inbox {
    pub(crate) store: Arc<dyn NotificationStore>,
    shared: SharedInbox,
}

impl Inbox {
    pub fn new(store: Arc<dyn NotificationStore>, shared: SharedInbox) -> Self {
        Self { store, shared }
    }
    pub(crate) async fn recipient(&self, auth: &AuthUser) -> Result<Recipient, String> {
        self.shared.recipient(auth).await
    }
    pub(crate) async fn mark_read(
        &self,
        recipient: Recipient,
        id: Option<i64>,
    ) -> Result<(), String> {
        let action = id
            .map(Change::Read)
            .unwrap_or(Change::ReadAllForApp("flow"));
        self.shared
            .apply(recipient, action)
            .await
            .map(|_| ())
            .map_err(|_| "failed to mark notifications read".into())
    }
}
