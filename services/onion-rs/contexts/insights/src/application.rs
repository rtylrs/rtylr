pub mod dashboard;
use crate::infrastructure::Store;
use onion_platform::{auth::AuthUser, authorization::APP_INSIGHTS, tenant::TenantResolver};
use std::sync::Arc;
pub struct Insights {
    pub tenant: Arc<dyn TenantResolver>,
    pub store: Store,
}
impl Insights {
    pub async fn business(&self, u: &AuthUser, key: &str) -> Option<i64> {
        if !u.has_app_permission(APP_INSIGHTS, key) {
            return None;
        }
        self.tenant
            .resolve_business_id(u.business_id, u.user_id)
            .await
            .ok()
    }
}
