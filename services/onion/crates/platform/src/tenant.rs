#[async_trait::async_trait]
pub trait TenantResolver: Send + Sync {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String>;
}

pub async fn active_users(
    pool: &sqlx::MySqlPool,
    business: i64,
) -> sqlx::Result<Vec<(i64, String, String)>> {
    sqlx::query_as("SELECT u.id,COALESCE(u.full_name,''),u.email FROM users u JOIN businesses b ON b.id=? AND COALESCE(b.is_active,TRUE)=TRUE
        WHERE b.owner_id=u.id OR EXISTS(SELECT 1 FROM authorization_business_members m WHERE m.business_id=b.id AND m.user_id=u.id AND m.status='active')
        ORDER BY COALESCE(u.full_name,''),u.id").bind(business).fetch_all(pool).await
}
