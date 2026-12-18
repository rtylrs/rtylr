use crate::{
    application::Venues,
    domain::{menu_order_types, PagerError, Settings, Venue},
};
use sqlx::{MySqlPool, Row};

pub struct SqlxVenues(pub MySqlPool);

#[async_trait::async_trait]
impl Venues for SqlxVenues {
    async fn join(
        &self,
        business: i64,
        ticket: &crate::domain::Scan,
        now: chrono::NaiveDateTime,
        prep: i16,
    ) -> Result<(), PagerError> {
        let since = now - chrono::Duration::hours(1);
        let count=sqlx::query_scalar::<_,i64>("SELECT COUNT(*) FROM pager_tickets WHERE business_id=? AND status IN ('waiting','ready') AND created_at>=? AND (label_kind IS NOT NULL OR created_at>=?)")
            .bind(business).bind(since).bind(now-chrono::Duration::minutes(15)).fetch_one(&self.0).await.map_err(|_|PagerError::Internal)?;
        if count >= 300 {
            return Err(PagerError::TooManyOpen);
        }
        sqlx::query("UPDATE pager_tickets SET status='expired' WHERE business_id=? AND open_number=? AND created_at<?")
            .bind(business).bind(&ticket.code).bind(since).execute(&self.0).await.map_err(|_|PagerError::Internal)?;
        let expected = (prep > 0).then(|| now + chrono::Duration::minutes(prep.into()));
        match sqlx::query("INSERT INTO pager_tickets (business_id,number,label,label_kind,status,source,public_token,phone_linked,created_at,expected_ready_at)
            VALUES (?,?,?,'number','waiting','customer',?,TRUE,?,?)")
            .bind(business).bind(&ticket.code).bind(&ticket.code).bind(&ticket.token).bind(now).bind(expected).execute(&self.0).await{
            Ok(_)=>Ok(()),
            Err(sqlx::Error::Database(e)) if e.is_unique_violation()=>Err(PagerError::LabelTaken),
            Err(_)=>Err(PagerError::Internal)
        }
    }
    async fn expire_unlabelled(
        &self,
        business: i64,
        since: chrono::NaiveDateTime,
    ) -> Result<(), PagerError> {
        // Read IDs first so concurrent scans don't lock the entire venue range.
        let ids=sqlx::query_scalar::<_,i64>("SELECT id FROM pager_tickets WHERE business_id=? AND status IN ('waiting','ready') AND label_kind IS NULL AND created_at<?")
            .bind(business).bind(since).fetch_all(&self.0).await.map_err(|_|PagerError::Internal)?;
        for id in ids {
            sqlx::query("UPDATE pager_tickets SET status='expired' WHERE id=? AND business_id=? AND status IN ('waiting','ready') AND label_kind IS NULL AND created_at<?")
                .bind(id).bind(business).bind(since).execute(&self.0).await.map_err(|_|PagerError::Internal)?;
        }
        Ok(())
    }
    async fn open_codes(
        &self,
        business: i64,
        since: chrono::NaiveDateTime,
    ) -> Result<Vec<String>, PagerError> {
        sqlx::query_scalar("SELECT COALESCE(match_number,match_word,match_code,'') FROM pager_tickets WHERE business_id=? AND status IN ('waiting','ready') AND label_kind IS NULL AND created_at>=?")
            .bind(business).bind(since).fetch_all(&self.0).await.map_err(|_|PagerError::Internal)
    }
    async fn insert_scan(
        &self,
        business: i64,
        scan: &crate::domain::Scan,
        now: chrono::NaiveDateTime,
    ) -> Result<bool, PagerError> {
        match sqlx::query("INSERT INTO pager_tickets (business_id,match_number,status,source,public_token,phone_linked,created_at) VALUES (?,?,'waiting','customer',?,TRUE,?)")
            .bind(business).bind(&scan.code).bind(&scan.token).bind(now).execute(&self.0).await{
            Ok(_)=>Ok(true),
            Err(sqlx::Error::Database(e)) if e.is_unique_violation()=>Ok(false),
            Err(_)=>Err(PagerError::Internal)
        }
    }
    async fn save_settings(&self, business: i64, s: &Settings) -> Result<(), PagerError> {
        sqlx::query("INSERT INTO pager_settings (business_id,enabled,label_mode,review_url,prep_minutes,customer_numbers,ringtone,
            menu_orders,menu_order_types,counter_orders,orders_per_15min,busy_extra_minutes,busy_until)
            VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?)
            ON DUPLICATE KEY UPDATE enabled=VALUES(enabled),label_mode=VALUES(label_mode),
            review_url=VALUES(review_url),prep_minutes=VALUES(prep_minutes),customer_numbers=VALUES(customer_numbers),
            ringtone=VALUES(ringtone),menu_orders=VALUES(menu_orders),menu_order_types=VALUES(menu_order_types),
            counter_orders=VALUES(counter_orders),orders_per_15min=VALUES(orders_per_15min),
            busy_extra_minutes=VALUES(busy_extra_minutes),busy_until=VALUES(busy_until)")
            .bind(business).bind(s.enabled).bind(&s.label_mode).bind((!s.review_url.is_empty()).then_some(&s.review_url))
            .bind(s.prep_minutes).bind(s.customer_numbers).bind(&s.ringtone).bind(s.menu_orders)
            .bind(s.menu_order_types.join(",")).bind(s.counter_orders).bind(s.orders_per_15min)
            .bind(s.busy_extra_minutes).bind(s.busy_until).execute(&self.0).await.map_err(|_|PagerError::Internal)?;
        Ok(())
    }
    async fn timezone(&self, business: i64) -> Result<String, PagerError> {
        sqlx::query_scalar("SELECT COALESCE(NULLIF(TRIM(timezone),''),'UTC') FROM businesses WHERE id=? AND is_active=TRUE")
            .bind(business).fetch_one(&self.0).await.map_err(|_|PagerError::Internal)
    }
    async fn tickets_since(
        &self,
        business: i64,
        since: chrono::NaiveDateTime,
    ) -> Result<Vec<crate::domain::stats::TicketTimes>, PagerError> {
        sqlx::query_as("SELECT created_at,ready_at FROM pager_tickets WHERE business_id=? AND label_kind IS NOT NULL AND created_at>=? ORDER BY id LIMIT 50000")
            .bind(business).bind(since).fetch_all(&self.0).await.map_err(|_|PagerError::Internal)
    }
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
        let row = sqlx::query_as::<_, (i64, String, String, Option<bool>, Option<bool>)>(
            "SELECT b.id,b.name, COALESCE(b.logo_url,''), p.enabled, p.customer_numbers
             FROM businesses b LEFT JOIN pager_settings p ON p.business_id=b.id
             WHERE b.slug=? AND b.is_active=TRUE LIMIT 1",
        )
        .bind(slug)
        .fetch_optional(&self.0)
        .await
        .map_err(|_| PagerError::Internal)?;
        Ok(row.map(
            |(business, name, logo_url, enabled, customer_numbers)| Venue {
                business,
                name,
                logo_url,
                enabled: enabled.unwrap_or(false),
                customer_numbers: customer_numbers.unwrap_or(false),
            },
        ))
    }
}
