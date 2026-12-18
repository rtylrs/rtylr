use crate::{customer::*, dashboard::GetDashboardResponse};
use onion_platform::{backplane::Backplane, tenant::TenantResolver};
use std::sync::Arc;
#[async_trait::async_trait]
pub trait Repository: Send + Sync {
    async fn email_exists(&self, b: i64, email: &str) -> sqlx::Result<bool>;
    async fn merge(&self, b: i64, actor: i64, primary: i64, secondary: i64) -> sqlx::Result<()>;
    async fn transactions(
        &self,
        b: i64,
        id: i64,
        page: i64,
        page_size: i64,
    ) -> sqlx::Result<crate::loyalty::ListLoyaltyTransactionsResponse>;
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
    pub async fn import(
        &self,
        b: i64,
        actor: i64,
        items: Vec<(CreateCustomerRequest, bool)>,
        dedupe: bool,
    ) -> (usize, usize) {
        if items.is_empty() {
            return (0, 0);
        }
        let (mut imported, mut failed) = (0, 0);
        for (item, tags) in items {
            if dedupe && !item.email.is_empty() {
                match self.repo.email_exists(b, &item.email).await {
                    Ok(true) => continue,
                    Ok(false) => {}
                    Err(_) => {
                        failed += 1;
                        continue;
                    }
                }
            }
            match self.repo.create(b, actor, item, tags, false).await {
                Ok(_) => imported += 1,
                Err(_) => failed += 1,
            }
        }
        self.invalidate(b).await;
        (imported, failed)
    }
    pub async fn history(
        &self,
        b: i64,
        id: i64,
        export: bool,
    ) -> sqlx::Result<(
        Vec<crate::loyalty::LoyaltyTransaction>,
        Vec<crate::domain::Entry>,
    )> {
        let mut transactions = Vec::new();
        for page in 1.. {
            match self
                .repo
                .transactions(b, id, page, if export { 100 } else { 10 })
                .await
            {
                Ok(batch) => {
                    if batch.transactions.is_empty() {
                        break;
                    }
                    transactions.extend(batch.transactions);
                    if !export || transactions.len() as i64 >= batch.total {
                        break;
                    }
                }
                Err(e) if export => return Err(e),
                Err(_) => {
                    eprintln!("crm: failed to load loyalty history for customer detail");
                    break;
                }
            }
        }
        let visits = match self.repo.timeline(b, id, None, 100).await {
            Ok(page) => page.entries,
            Err(e) if export => return Err(e),
            Err(_) => {
                eprintln!("crm: failed to load visits for customer detail");
                Vec::new()
            }
        };
        Ok((transactions, visits))
    }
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
