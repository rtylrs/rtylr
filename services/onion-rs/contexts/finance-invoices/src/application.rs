use crate::infrastructure::Store;
use onion_platform::{auth::AuthUser, authorization::APP_FINANCE, tenant::TenantResolver};
use std::sync::Arc;
pub struct Invoices {
    pub tenant: Arc<dyn TenantResolver>,
    pub store: Store,
}
impl Invoices {
    pub async fn business(&self, user: &AuthUser, permission: &str) -> Option<i64> {
        if !user.has_app_permission(APP_FINANCE, permission) {
            return None;
        }
        self.tenant
            .resolve_business_id(user.business_id, user.user_id)
            .await
            .ok()
    }
}
