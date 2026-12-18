use crate::infrastructure::Store;
use onion_platform::{auth::AuthUser, authorization::APP_FINANCE, tenant::TenantResolver};
use std::sync::Arc;
pub struct Invoices {
    pub inbox: onion_notifications::application::Inbox,
    pub backplane: Arc<onion_platform::backplane::Backplane>,
    pub tenant: Arc<dyn TenantResolver>,
    pub store: Store,
}
impl Invoices {
    pub async fn invalidate(&self, b: i64) {
        self.backplane
            .invalidate(&[format!("cache:invoices:{b}:*")])
            .await;
    }
    pub async fn resolve(&self, b: i64, id: i64) {
        if self
            .inbox
            .resolve(onion_notifications::domain::Resolution {
                business: b,
                app: "finance",
                subject_type: "finance_invoice",
                id,
                user: None,
                event: Some("finance.invoice.overdue"),
            })
            .await
            .is_err()
        {
            eprintln!("Failed to clear overdue notice for invoice {id}");
        }
    }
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
