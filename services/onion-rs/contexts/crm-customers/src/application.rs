use crate::{customer::*, dashboard::GetDashboardResponse};
use onion_platform::{backplane::Backplane, tenant::TenantResolver};
use std::sync::Arc;
#[async_trait::async_trait]
pub trait Repository: Send + Sync {
    async fn timeline(
        &self,
        b: i64,
        id: i64,
        cursor: Option<crate::domain::Cursor>,
        limit: i32,
    ) -> sqlx::Result<crate::domain::Timeline>;
    async fn create(
        &self,
        b: i64,
        actor: i64,
        input: CreateCustomerRequest,
        tags_present: bool,
        consent_present: bool,
    ) -> sqlx::Result<i64>;
    async fn update(&self, b: i64, c: Customer) -> sqlx::Result<bool>;
    async fn delete(&self, b: i64, id: i64) -> sqlx::Result<bool>;
    async fn list(&self, b: i64, f: ListCustomersRequest) -> sqlx::Result<ListCustomersResponse>;
    async fn get(&self, b: i64, id: i64) -> sqlx::Result<Option<Customer>>;
    async fn dashboard(&self, b: i64) -> sqlx::Result<GetDashboardResponse>;
}
impl Customers {
    pub async fn invalidate(&self, b: i64) {
        self.backplane
            .invalidate(&[
                format!("cache:customer:{b}:*"),
                format!("crm:dashboard:{b}|domain=v2"),
            ])
            .await;
    }
}
pub struct Customers {
    pub repo: Arc<dyn Repository>,
    pub tenant: Arc<dyn TenantResolver>,
    pub backplane: Arc<Backplane>,
}
