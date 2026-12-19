use crate::infrastructure::Store;
use chrono::NaiveDate;
use onion_platform::{backplane::Backplane, tenant::TenantResolver};
use std::sync::Arc;
pub struct Schedules {
    pub tenant: Arc<dyn TenantResolver>,
    pub backplane: Arc<Backplane>,
    pub store: Store,
}
pub async fn invalidate(cache: &Backplane, b: i64) {
    cache
        .invalidate(&[format!("cache:recurring_invoices:{b}:*")])
        .await
}
pub async fn generate(
    pool: &sqlx::MySqlPool,
    cache: &Backplane,
    today: NaiveDate,
) -> sqlx::Result<()> {
    let s = Store(pool.clone());
    for (id, b) in s.due(today).await? {
        match s.generate(b, id, today).await {
            Ok(()) => invalidate(cache, b).await,
            Err(sqlx::Error::RowNotFound) => continue,
            Err(_) => eprintln!("Failed to generate recurring invoice for schedule {id}"),
        }
    }
    Ok(())
}
