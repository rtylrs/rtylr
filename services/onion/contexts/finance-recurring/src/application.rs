use crate::infrastructure::{Store, UNPRICEABLE};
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
            // Paused, and already logged with its reason: the Portal must show it paused.
            Err(sqlx::Error::Protocol(ref reason)) if reason == UNPRICEABLE => {
                invalidate(cache, b).await
            }
            Err(_) => eprintln!("Failed to generate recurring invoice for schedule {id}"),
        }
    }
    Ok(())
}
