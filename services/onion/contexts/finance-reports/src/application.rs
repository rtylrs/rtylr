use crate::{domain::ZERO, infrastructure::Store, report};
use onion_finance_expenses::{domain::CategoryError, infrastructure::Store as Categories};
use onion_platform::{backplane::Backplane, tenant::TenantResolver};
use std::sync::Arc;
pub struct Reports {
    pub ledger: Arc<onion_finance_accounts::application::Accounts>,
    pub tenant: Arc<dyn TenantResolver>,
    pub backplane: Arc<Backplane>,
    pub store: Store,
}
impl Reports {
    pub async fn create_category(
        &self,
        b: i64,
        f: report::CreateExpenseCategoryDetailRequest,
    ) -> Result<report::ExpenseCategoryDetail, CategoryError> {
        let categories = Categories(self.store.0.clone());
        let result = categories
            .insert_with_icon(b, b, &f.name, &f.color, &f.icon)
            .await;
        self.backplane
            .invalidate(&[format!("cache:invoices:{b}:*")])
            .await;
        let id = match result {
            Err(CategoryError::Taken) => {
                categories
                    .find(b, &f.name)
                    .await?
                    .ok_or(CategoryError::Storage)?
                    .id
            }
            r => r?,
        };
        Ok(report::ExpenseCategoryDetail {
            id,
            owner_id: b,
            name: f.name,
            color: f.color,
            icon: f.icon,
            created_at: ZERO.into(),
        })
    }
}
