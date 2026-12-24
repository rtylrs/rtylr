use crate::{infrastructure::Store, wire::*};
use onion_platform::{backplane::Backplane, tenant::TenantResolver};
use std::sync::Arc;
pub struct Accounts {
    pub store: Store,
    pub backplane: Arc<Backplane>,
    pub tenant: Arc<dyn TenantResolver>,
}
impl Accounts {
    pub async fn invalidate(&self, b: i64) {
        self.backplane
            .invalidate(&[format!("cache:accounts:{b}:*")])
            .await
    }
    pub async fn sync(&self, b: i64) {
        let posted = self.store.sync(b).await.unwrap_or_else(|_| {
            eprintln!("Finance ledger synchronization failed");
            false
        });
        if posted {
            self.backplane
                .invalidate(&[
                    format!("cache:accounts:{b}:*"),
                    format!("cache:journal:{b}:*"),
                ])
                .await;
        }
    }
    pub async fn list(&self, b: i64, page: i64, size: i64) -> sqlx::Result<ListAccountsResponse> {
        let page = page.max(1);
        let page_size = if size < 1 { 50 } else { size.min(500) };
        self.sync(b).await;
        let mut accounts = self
            .store
            .list(b, page_size + 1, (page - 1).wrapping_mul(page_size))
            .await?;
        let has_more = accounts.len() > page_size as usize;
        accounts.truncate(page_size as usize);
        Ok(ListAccountsResponse {
            accounts,
            page,
            page_size,
            has_more,
        })
    }
}
