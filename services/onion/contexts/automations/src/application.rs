use crate::domain::{Automation, Definition};
use onion_platform::{backplane::Backplane, tenant::TenantResolver};
use std::sync::Arc;
#[async_trait::async_trait]
pub trait Repository: Send + Sync {
    async fn list(&self, b: i64) -> sqlx::Result<Vec<Automation>>;
    async fn create(&self, b: i64, actor: i64, f: Definition) -> sqlx::Result<i64>;
    async fn update(&self, b: i64, id: i64, f: Definition) -> sqlx::Result<bool>;
    async fn delete(&self, b: i64, id: i64) -> sqlx::Result<bool>;
}
pub struct Automations {
    pub tenant: Arc<dyn TenantResolver>,
    pub backplane: Arc<Backplane>,
    pub repo: Arc<dyn Repository>,
}
impl Automations {
    pub async fn invalidate(&self, b: i64) {
        self.backplane
            .invalidate(&[format!("cache:automations:{b}:*")])
            .await;
    }
}
