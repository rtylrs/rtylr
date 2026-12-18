use crate::{domain::CategoryError, infrastructure::Store, wire::ExpenseCategory};
use onion_platform::{backplane::Backplane, tenant::TenantResolver};
use std::sync::Arc;
pub struct Expenses {
    pub files: onion_cdn::file_links::FileLinks,
    pub store: Store,
    pub tenant: Arc<dyn TenantResolver>,
    pub backplane: Arc<Backplane>,
}
impl Expenses {
    pub async fn invalidate(&self, b: i64) {
        self.backplane
            .invalidate(&[
                format!("cache:expenses:{b}:*"),
                format!("cache:invoices:{b}:*"),
            ])
            .await;
    }
    pub async fn create_category(
        &self,
        b: i64,
        actor: i64,
        name: &str,
        color: &str,
    ) -> Result<(ExpenseCategory, bool), CategoryError> {
        if let Some(existing) = self.store.find(b, name).await? {
            return Ok((existing, false));
        }
        let id = match self.store.insert(b, actor, name, color).await {
            Err(CategoryError::Taken) => {
                return Ok((
                    self.store
                        .find(b, name)
                        .await?
                        .ok_or(CategoryError::Storage)?,
                    false,
                ))
            }
            result => result?,
        };
        self.invalidate(b).await;
        Ok((self.store.category(b, id).await?, true))
    }
}
