use crate::{application::BillsService, infrastructure::SqlxBillRepository};
use std::sync::Arc;

struct Tenant;
#[async_trait::async_trait]
impl onion_platform::tenant::TenantResolver for Tenant {
    async fn resolve_business_id(&self, business_id: i64, _: i64) -> Result<i64, String> {
        Ok(business_id)
    }
}

#[tokio::test]
#[ignore = "isolated Finance schema"]
async fn filtered_pages_keep_order_and_business() -> sqlx::Result<()> {
    let pool = sqlx::MySqlPool::connect("mysql://root:fixture@127.0.0.1:33306/quotes").await?;
    sqlx::query("INSERT INTO finance_bills(id,owner_id,business_id,supplier_id,purchase_order_id,amount,due_date) VALUES
        (1,1,1,7,70,10,'2026-03-01'),(2,1,1,7,NULL,10,'2026-01-01'),(3,1,1,8,70,10,'2026-01-01'),
        (4,1,1,7,70,10,'2026-01-01'),(5,1,1,NULL,NULL,10,'2026-01-01'),(6,2,2,7,70,10,'2026-01-01')")
        .execute(&pool).await?;
    let service = BillsService::new(Arc::new(SqlxBillRepository::new(pool)), Arc::new(Tenant));
    for (supplier, order, page, size, ids, more) in [
        (Some(7), None, 1, 2, vec![2, 4], true),
        (Some(7), None, 2, 2, vec![1], false),
        (Some(7), None, 1, 3, vec![2, 4, 1], false),
        (Some(7), None, 9, 2, vec![], false),
        (None, Some(70), 1, 50, vec![3, 4, 1], false),
        (Some(7), Some(70), 1, 50, vec![4, 1], false),
        (None, None, 1, 50, vec![2, 3, 4, 5, 1], false),
    ] {
        let result = service
            .list_filtered_page(1, supplier, order, page, size)
            .await
            .unwrap();
        assert_eq!(result.bills.iter().map(|b| b.id).collect::<Vec<_>>(), ids);
        assert_eq!(result.has_more, more);
        assert!(result.bills.iter().all(|b| b.created_at.is_some()));
    }
    Ok(())
}
