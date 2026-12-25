//! The project that holds the CRM follow-ups of a business.
use super::{statuses, PROJECT_KEY};
use sqlx::MySqlPool;

async fn find(pool: &MySqlPool, business: i64) -> sqlx::Result<Option<i64>> {
    sqlx::query_scalar("SELECT id FROM flow_projects WHERE business_id=? AND system_key=?")
        .bind(business)
        .bind(PROJECT_KEY)
        .fetch_optional(pool)
        .await
}

/// Returns the project, and makes it with its statuses for the first follow-up. It commits on its
/// own, so call it before the transaction that locks a lead or deal.
pub async fn project(pool: &MySqlPool, business: i64) -> sqlx::Result<i64> {
    if let Some(id) = find(pool, business).await? {
        return Ok(id);
    }
    let mut tx = pool.begin().await?;
    let owner: i64 = sqlx::query_scalar("SELECT owner_id FROM businesses WHERE id=?")
        .bind(business)
        .fetch_one(&mut *tx)
        .await?;
    let added = sqlx::query("INSERT INTO flow_projects(workspace_id,owner_id,business_id,name,visibility,created_by,system_key) VALUES(0,?,?,'CRM follow-ups','private',?,?)")
        .bind(owner)
        .bind(business)
        .bind(owner)
        .bind(PROJECT_KEY)
        .execute(&mut *tx)
        .await;
    let id = match added {
        Ok(added) => added.last_insert_id() as i64,
        // Another first follow-up made it at the same moment, and has committed it.
        Err(e)
            if e.as_database_error()
                .is_some_and(|e| e.is_unique_violation()) =>
        {
            tx.rollback().await?;
            return find(pool, business).await?.ok_or(e);
        }
        Err(e) => return Err(e),
    };
    statuses::seed(&mut tx, business, id, owner).await?;
    tx.commit().await?;
    Ok(id)
}
