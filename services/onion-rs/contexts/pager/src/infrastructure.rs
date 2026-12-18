use crate::{
    application::Venues,
    domain::{PagerError, Venue},
};
use sqlx::MySqlPool;

pub struct SqlxVenues(pub MySqlPool);

#[async_trait::async_trait]
impl Venues for SqlxVenues {
    async fn active_by_slug(&self, slug: &str) -> Result<Option<Venue>, PagerError> {
        let row = sqlx::query_as::<_, (String, String, Option<bool>, Option<bool>)>(
            "SELECT b.name, COALESCE(b.logo_url,''), p.enabled, p.customer_numbers
             FROM businesses b LEFT JOIN pager_settings p ON p.business_id=b.id
             WHERE b.slug=? AND b.is_active=TRUE LIMIT 1",
        )
        .bind(slug)
        .fetch_optional(&self.0)
        .await
        .map_err(|_| PagerError::Internal)?;
        Ok(
            row.map(|(name, logo_url, enabled, customer_numbers)| Venue {
                name,
                logo_url,
                enabled: enabled.unwrap_or(false),
                customer_numbers: customer_numbers.unwrap_or(false),
            }),
        )
    }
}
