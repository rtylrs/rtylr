use crate::{domain::ZERO, infrastructure::Store, report};
use chrono::NaiveDate;
use onion_erp_inventory::infrastructure::Store as Inventory;
use onion_finance_expenses::{domain::CategoryError, infrastructure::Store as Categories};
use onion_platform::{backplane::Backplane, tenant::TenantResolver};
use std::sync::Arc;
use voxie_contracts::contracts::finance::statement::v1::types::GetBalanceSheetResponse;
pub struct Reports {
    pub ledger: Arc<onion_finance_accounts::application::Accounts>,
    pub tenant: Arc<dyn TenantResolver>,
    pub backplane: Arc<Backplane>,
    pub store: Store,
}
impl Reports {
    /// The balance sheet with today's inventory value beside it. The value is
    /// read here so a Finance reader needs no ERP inventory permission for it.
    pub async fn sheet(&self, b: i64, date: NaiveDate) -> sqlx::Result<GetBalanceSheetResponse> {
        self.ledger.sync(b).await;
        let inventory = Inventory(self.store.0.clone());
        let (mut sheet, value) =
            tokio::try_join!(self.store.sheet(b, date), inventory.total_value(b))?;
        // Absent when the business holds no valued stock.
        sheet.inventory_value = (value != 0.0).then_some(value);
        Ok(sheet)
    }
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
