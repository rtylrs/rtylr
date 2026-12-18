use crate::infrastructure::Store;
use onion_identity::application::IdentityService;
use onion_platform::{auth::AuthUser, backplane::Backplane};
use std::sync::Arc;
pub struct Workspaces {
    pub identity: Arc<IdentityService>,
    pub store: Store,
    pub backplane: Arc<Backplane>,
}
impl Workspaces {
    pub async fn admin(&self, b: i64, id: i64, u: &AuthUser) -> bool {
        let bypass = u
            .effective_access
            .as_ref()
            .is_some_and(|a| a.is_admin || a.is_owner);
        self.store
            .admin(b, id, u.user_id, bypass)
            .await
            .unwrap_or(false)
    }
    pub async fn invalidate(&self, b: i64) {
        self.backplane
            .invalidate(&[format!("cache:workspaces:{b}:*")])
            .await;
    }
}
