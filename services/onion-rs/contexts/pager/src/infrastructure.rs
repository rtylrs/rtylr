use crate::{
    application::Venues,
    domain::{menu_order_types, PagerError, Settings, Venue},
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use onion_platform::config::env_trimmed;
use sqlx::{MySqlPool, Row};

pub fn push_key() -> String {
    let decode = |key| URL_SAFE_NO_PAD.decode(env_trimmed(key).trim_end_matches('='));
    let Ok(public) = decode("WEB_PUSH_VAPID_PUBLIC_KEY") else {
        return String::new();
    };
    if public.len() != 65
        || public[0] != 4
        || !decode("WEB_PUSH_VAPID_PRIVATE_KEY").is_ok_and(|k| k.len() == 32)
        || env_trimmed("WEB_PUSH_SUBJECT") == "mailto:"
    {
        return String::new();
    }
    URL_SAFE_NO_PAD.encode(public)
}

pub struct SqlxVenues(pub MySqlPool);

#[async_trait::async_trait]
impl Venues for SqlxVenues {
    async fn settings(&self, business: i64) -> Result<Settings, PagerError> {
        sqlx::query("SELECT enabled,label_mode,review_url,prep_minutes,customer_numbers,ringtone,
            menu_orders,menu_order_types,counter_orders,orders_per_15min,busy_extra_minutes,busy_until
            FROM pager_settings WHERE business_id=?")
            .bind(business).try_map(|r:sqlx::mysql::MySqlRow|Ok(Settings{
                enabled:r.try_get("enabled")?,label_mode:r.try_get("label_mode")?,
                review_url:r.try_get::<Option<String>,_>("review_url")?.unwrap_or_default(),
                prep_minutes:r.try_get("prep_minutes")?,customer_numbers:r.try_get("customer_numbers")?,
                ringtone:r.try_get("ringtone")?,menu_orders:r.try_get("menu_orders")?,
                menu_order_types:menu_order_types(r.try_get("menu_order_types")?).unwrap_or_default(),
                counter_orders:r.try_get("counter_orders")?,orders_per_15min:r.try_get("orders_per_15min")?,
                busy_extra_minutes:r.try_get("busy_extra_minutes")?,busy_until:r.try_get("busy_until")?,
            })).fetch_optional(&self.0).await.map(Option::unwrap_or_default).map_err(|_|PagerError::Internal)
    }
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
