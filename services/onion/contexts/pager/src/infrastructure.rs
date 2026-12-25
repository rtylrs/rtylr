use crate::domain::ticket::Ticket;
use crate::{
    application::{Lifetime, Venues},
    domain::{menu_order_types, PagerError, Settings, Venue},
};
use chrono::{Duration, NaiveDateTime};
use sqlx::{MySqlPool, Row};

const TICKETS:&str="SELECT id,business_id,label,CAST(label_kind AS CHAR) AS label_kind,COALESCE(CAST(match_number AS CHAR),CAST(match_word AS CHAR),CAST(match_code AS CHAR),'') AS code,
    status,CAST(public_token AS CHAR) AS public_token,CAST(created_at AS DATETIME) AS created_at,CAST(ready_at AS DATETIME) AS ready_at,CAST(reminded_at AS DATETIME) AS reminded_at,CAST(acknowledged_at AS DATETIME) AS acknowledged_at,CAST(expected_ready_at AS DATETIME) AS expected_ready_at,CAST(phone_seen_at AS DATETIME) AS phone_seen_at,
    source,pos_order_id,CAST(order_status AS CHAR) AS order_status,CAST(alert_at AS DATETIME) AS alert_at,CAST(accepted_at AS DATETIME) AS accepted_at,cancel_reason FROM pager_tickets";

fn ticket(r: sqlx::mysql::MySqlRow) -> Result<Ticket, sqlx::Error> {
    let text = |field: &str| {
        r.try_get::<Option<String>, _>(field)
            .map(Option::unwrap_or_default)
    };
    Ok(Ticket {
        accepted: r.try_get("accepted_at")?,
        token: r.try_get("public_token")?,
        id: r.try_get("id")?,
        business: r.try_get("business_id")?,
        label: text("label")?,
        kind: text("label_kind")?,
        code: text("code")?,
        status: r.try_get("status")?,
        created: r.try_get("created_at")?,
        ready: r.try_get("ready_at")?,
        reminded: r.try_get("reminded_at")?,
        acknowledged: r.try_get("acknowledged_at")?,
        expected: r.try_get("expected_ready_at")?,
        seen: r.try_get("phone_seen_at")?,
        push: false,
        order: r
            .try_get::<Option<i64>, _>("pos_order_id")?
            .filter(|id| *id > 0),
        order_status: text("order_status")?,
        source: r.try_get("source")?,
        alert: r.try_get("alert_at")?,
        cancel_reason: text("cancel_reason")?,
    })
}

pub struct SqlxVenues(pub MySqlPool);

impl SqlxVenues {
    async fn release_number(
        &self,
        business: i64,
        number: &str,
        since: NaiveDateTime,
    ) -> Result<(), PagerError> {
        sqlx::query("UPDATE pager_tickets SET status='expired' WHERE business_id=? AND open_number=? AND created_at<?")
            .bind(business).bind(number).bind(since).execute(&self.0).await.map_err(|_|PagerError::Internal)?;
        Ok(())
    }
}

#[async_trait::async_trait]
impl Venues for SqlxVenues {
    async fn transition(
        &self,
        t: &Ticket,
        action: crate::domain::ticket::Action,
        now: NaiveDateTime,
    ) -> Result<(), PagerError> {
        use crate::domain::ticket::Action;
        let query=match action{
            Action::Ready=>sqlx::query("UPDATE pager_tickets SET status='ready',ready_at=?,reminded_at=NULL,acknowledged_at=NULL
                WHERE id=? AND business_id=? AND status='waiting' AND label_kind IS NOT NULL AND created_at>=?")
                .bind(now).bind(t.id).bind(t.business).bind(t.since(now)),
            Action::Undo=>sqlx::query("UPDATE pager_tickets SET status='waiting',ready_at=NULL,reminded_at=NULL,acknowledged_at=NULL
                WHERE id=? AND business_id=? AND status='ready' AND created_at>=?")
                .bind(t.id).bind(t.business).bind(t.since(now)),
            Action::Collect=>sqlx::query("UPDATE pager_tickets SET status='collected' WHERE id=? AND business_id=? AND status IN ('waiting','ready')
                AND created_at>=? AND (label_kind IS NOT NULL OR created_at>=?)")
                .bind(t.id).bind(t.business).bind(t.since(now)).bind(now-Duration::minutes(15)),
        };
        query
            .execute(&self.0)
            .await
            .map_err(|_| PagerError::Internal)?;
        Ok(())
    }
    async fn order_ticket(&self, business: i64, id: i64) -> Result<Option<Ticket>, PagerError> {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "{TICKETS} WHERE business_id=? AND pos_order_id=?"
        )))
        .bind(business)
        .bind(id)
        .try_map(ticket)
        .fetch_optional(&self.0)
        .await
        .map_err(|_| PagerError::Internal)
    }
    async fn create_order(&self, t: &Ticket, fulfillment: &str) -> Result<Option<i64>, PagerError> {
        match sqlx::query("INSERT INTO pager_tickets (business_id,label,label_kind,status,source,public_token,phone_linked,created_at,
            expected_ready_at,pos_order_id,order_status,fulfillment,alert_at,accepted_at) VALUES (?,?,'number',?,?,?,FALSE,?,?,?,?,?,?,?)")
            .bind(t.business).bind(&t.label).bind(&t.status).bind(&t.source).bind(&t.token).bind(t.created).bind(t.expected)
            .bind(t.order).bind(&t.order_status).bind((!fulfillment.is_empty()).then_some(fulfillment)).bind(t.alert).bind(t.accepted)
            .execute(&self.0).await{
            Ok(result)=>Ok(Some(result.last_insert_id() as i64)),
            Err(sqlx::Error::Database(e)) if e.is_unique_violation()=>Ok(None),
            Err(_)=>Err(PagerError::Internal)
        }
    }
    async fn save_step(&self, t: &Ticket) -> Result<(), PagerError> {
        sqlx::query("UPDATE pager_tickets SET status=?,order_status=?,alert_at=?,acknowledged_at=?,ready_at=?,reminded_at=?,
            accepted_at=?,expected_ready_at=?,cancel_reason=? WHERE id=? AND business_id=? AND pos_order_id IS NOT NULL")
            .bind(&t.status).bind(&t.order_status).bind(t.alert).bind(t.acknowledged).bind(t.ready).bind(t.reminded)
            .bind(t.accepted).bind(t.expected).bind((!t.cancel_reason.is_empty()).then_some(&t.cancel_reason))
            .bind(t.id).bind(t.business).execute(&self.0).await.map_err(|_|PagerError::Internal)?;
        Ok(())
    }
    async fn forget(&self, t: &Ticket) -> Result<(), PagerError> {
        sqlx::query("DELETE FROM pager_push_subscriptions WHERE business_id=? AND ticket_id=?")
            .bind(t.business)
            .bind(t.id)
            .execute(&self.0)
            .await
            .map_err(|_| PagerError::Internal)?;
        Ok(())
    }
    async fn prep(&self, business: i64, location: i64, items: &[i64]) -> Result<i64, PagerError> {
        if items.is_empty() {
            return Ok(0);
        }
        let mut sql = sqlx::QueryBuilder::new(
            "SELECT MAX(minutes) FROM (SELECT COALESCE(MAX(CASE WHEN location_id=",
        );
        sql.push_bind(location.max(0)).push(" THEN prep_minutes END),MAX(prep_minutes)) AS minutes FROM hub_menu_branch_items WHERE business_id=")
            .push_bind(business).push(" AND location_id IN (0,").push_bind(location.max(0)).push(") AND prep_minutes IS NOT NULL AND menu_item_id IN (");
        let mut ids = sql.separated(",");
        for id in items {
            ids.push_bind(*id);
        }
        sql.push(") GROUP BY menu_item_id) AS item_times");
        sql.build_query_scalar::<Option<i64>>()
            .fetch_one(&self.0)
            .await
            .map(Option::unwrap_or_default)
            .map_err(|_| PagerError::Internal)
    }
    async fn load(&self, business: i64, now: NaiveDateTime, slot: i64) -> Result<i64, PagerError> {
        let start = now + Duration::minutes(slot * 15);
        sqlx::query_scalar("SELECT COUNT(*) FROM pager_tickets WHERE business_id=? AND status='waiting' AND pos_order_id IS NOT NULL
            AND created_at>=? AND expected_ready_at>=? AND expected_ready_at<?").bind(business).bind(now-Duration::hours(6))
            .bind(start).bind(start+Duration::minutes(15)).fetch_one(&self.0).await.map_err(|_|PagerError::Internal)
    }
    async fn remind(&self, t: &Ticket, now: NaiveDateTime) -> Result<(), PagerError> {
        sqlx::query("UPDATE pager_tickets SET reminded_at=?,acknowledged_at=NULL WHERE id=? AND business_id=? AND status='ready' AND created_at>=?")
            .bind(now).bind(t.id).bind(t.business).bind(t.since(now)).execute(&self.0).await.map_err(|_|PagerError::Internal)?;
        Ok(())
    }
    async fn browsers(
        &self,
        t: &Ticket,
    ) -> Result<Vec<(i64, onion_platform::webpush::Subscription)>, PagerError> {
        sqlx::query("SELECT id,CAST(endpoint AS CHAR),CAST(p256dh AS CHAR),CAST(auth AS CHAR) FROM pager_push_subscriptions WHERE business_id=? AND ticket_id=? ORDER BY id")
            .bind(t.business).bind(t.id).try_map(|r:sqlx::mysql::MySqlRow|Ok((r.try_get("id")?,onion_platform::webpush::Subscription{
                endpoint:r.try_get("endpoint")?,p256dh:r.try_get("p256dh")?,auth:r.try_get("auth")?,
            }))).fetch_all(&self.0).await.map_err(|_|PagerError::Internal)
    }
    async fn delete_browser(&self, business: i64, id: i64) -> Result<(), PagerError> {
        sqlx::query("DELETE FROM pager_push_subscriptions WHERE id=? AND business_id=?")
            .bind(id)
            .bind(business)
            .execute(&self.0)
            .await
            .map_err(|_| PagerError::Internal)?;
        Ok(())
    }
    async fn staff_ticket(&self, business: i64, id: i64) -> Result<Ticket, PagerError> {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "{TICKETS} WHERE business_id=? AND id=?"
        )))
        .bind(business)
        .bind(id)
        .try_map(ticket)
        .fetch_optional(&self.0)
        .await
        .map_err(|_| PagerError::Internal)?
        .ok_or(PagerError::TicketNotFound)
    }
    async fn label(
        &self,
        t: &Ticket,
        label: &str,
        kind: &str,
        minutes: i32,
        now: NaiveDateTime,
    ) -> Result<(), PagerError> {
        let since = now - Duration::hours(1);
        let number = (kind == "number").then_some(label);
        if let Some(n) = number {
            self.release_number(t.business, n, since).await?;
        }
        let expected = (minutes > 0).then(|| now + Duration::minutes(minutes.into()));
        match sqlx::query("UPDATE pager_tickets SET label=?,label_kind=?,number=?,expected_ready_at=?
            WHERE id=? AND business_id=? AND status='waiting' AND created_at>=? AND (label_kind IS NOT NULL OR created_at>=?)")
            .bind(label).bind(kind).bind(number).bind(expected).bind(t.id).bind(t.business).bind(since)
            .bind(now-Duration::minutes(15)).execute(&self.0).await{
            Ok(_)=>Ok(()),
            Err(sqlx::Error::Database(e)) if e.is_unique_violation()=>Err(PagerError::LabelTaken),
            Err(_)=>Err(PagerError::Internal)
        }
    }
    async fn eta(&self, t: &Ticket, minutes: i32, now: NaiveDateTime) -> Result<(), PagerError> {
        sqlx::query("UPDATE pager_tickets SET expected_ready_at=?,alert_at=?,acknowledged_at=NULL WHERE id=? AND business_id=? AND status='waiting'")
            .bind(now+Duration::minutes(minutes.into())).bind(now).bind(t.id).bind(t.business).execute(&self.0).await.map_err(|_|PagerError::Internal)?;
        Ok(())
    }
    async fn businesses(&self) -> Result<Vec<i64>, PagerError> {
        sqlx::query_scalar("SELECT business_id FROM pager_settings")
            .fetch_all(&self.0)
            .await
            .map_err(|_| PagerError::Internal)
    }
    async fn cleanup_subscriptions(&self, now: NaiveDateTime) -> Result<(), PagerError> {
        let since = now - Duration::hours(6);
        sqlx::query("DELETE FROM pager_push_subscriptions WHERE created_at<? AND (created_at<? OR ticket_id NOT IN (
            SELECT t.id FROM pager_tickets t WHERE t.pos_order_id IS NOT NULL AND t.created_at>=?)) LIMIT 500")
            .bind(now-Duration::hours(1)).bind(since).bind(since).execute(&self.0).await.map_err(|_|PagerError::Internal)?;
        Ok(())
    }
    async fn subscribe(
        &self,
        t: &Ticket,
        sub: &onion_platform::webpush::Subscription,
        now: NaiveDateTime,
    ) -> Result<(), PagerError> {
        use sha2::{Digest, Sha256};
        self.cleanup_subscriptions(now).await?;
        let count = sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM pager_push_subscriptions WHERE business_id=? AND ticket_id=?",
        )
        .bind(t.business)
        .bind(t.id)
        .fetch_one(&self.0)
        .await
        .map_err(|_| PagerError::Internal)?;
        if count >= 20 {
            return Err(PagerError::TooManyPushes);
        }
        sqlx::query("INSERT INTO pager_push_subscriptions (business_id,ticket_id,endpoint,endpoint_hash,p256dh,auth,created_at)
            VALUES (?,?,?,?,?,?,?) ON DUPLICATE KEY UPDATE p256dh=VALUES(p256dh),auth=VALUES(auth)")
            .bind(t.business).bind(t.id).bind(&sub.endpoint).bind(Sha256::digest(sub.endpoint.as_bytes()).to_vec())
            .bind(&sub.p256dh).bind(&sub.auth).bind(now).execute(&self.0).await.map_err(|_|PagerError::Internal)?;
        Ok(())
    }
    async fn board(&self, business: i64, now: NaiveDateTime) -> Result<Vec<Ticket>, PagerError> {
        let since = now - Duration::hours(6);
        let sql=format!("{TICKETS} WHERE business_id=? AND status IN ('waiting','ready')
            AND ((pos_order_id IS NULL AND created_at>=? AND (label_kind IS NOT NULL OR created_at>=?))
            OR (pos_order_id IS NOT NULL AND created_at>=?)) ORDER BY id");
        let mut rows = sqlx::query(sqlx::AssertSqlSafe(sql.as_str()))
            .bind(business)
            .bind(now - Duration::hours(1))
            .bind(now - Duration::minutes(15))
            .bind(since)
            .try_map(ticket)
            .fetch_all(&self.0)
            .await
            .map_err(|_| PagerError::Internal)?;
        if !rows.is_empty() {
            let pushed:std::collections::HashSet<i64>=sqlx::query_scalar("SELECT DISTINCT ticket_id FROM pager_push_subscriptions WHERE business_id=? AND created_at>=?")
                .bind(business).bind(since).fetch_all(&self.0).await.map_err(|_|PagerError::Internal)?.into_iter().collect();
            for t in &mut rows {
                t.push = pushed.contains(&t.id)
            }
        }
        Ok(rows)
    }
    async fn by_token(&self, token: &str) -> Result<Ticket, PagerError> {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "{TICKETS} WHERE public_token=?"
        )))
        .bind(token)
        .try_map(ticket)
        .fetch_optional(&self.0)
        .await
        .map_err(|_| PagerError::Internal)?
        .ok_or(PagerError::TicketNotFound)
    }
    async fn profile(&self, business: i64) -> Result<(String, String), PagerError> {
        sqlx::query_as(
            "SELECT name,COALESCE(logo_url,'') FROM businesses WHERE id=? AND is_active=TRUE",
        )
        .bind(business)
        .fetch_optional(&self.0)
        .await
        .map_err(|_| PagerError::Internal)?
        .ok_or(PagerError::TicketNotFound)
    }
    async fn touch(&self, t: &Ticket, now: NaiveDateTime) -> Result<(), PagerError> {
        sqlx::query("UPDATE pager_tickets SET phone_seen_at=? WHERE id=? AND business_id=?")
            .bind(now)
            .bind(t.id)
            .bind(t.business)
            .execute(&self.0)
            .await
            .map_err(|_| PagerError::Internal)?;
        Ok(())
    }
    async fn ahead(&self, t: &Ticket, now: NaiveDateTime) -> Result<i32, PagerError> {
        sqlx::query_scalar::<_,i64>("SELECT COUNT(*) FROM pager_tickets WHERE business_id=? AND status='waiting' AND label_kind IS NOT NULL AND created_at>=? AND id<?")
            .bind(t.business).bind(t.since(now)).bind(t.id).fetch_one(&self.0).await.map(|n|n as i32).map_err(|_|PagerError::Internal)
    }
    async fn acknowledge(&self, t: &Ticket, now: NaiveDateTime) -> Result<(), PagerError> {
        sqlx::query("UPDATE pager_tickets SET acknowledged_at=? WHERE id=? AND business_id=? AND acknowledged_at IS NULL
            AND (status='ready' OR (status='waiting' AND pos_order_id IS NOT NULL AND alert_at IS NOT NULL)) AND created_at>=?")
            .bind(now).bind(t.id).bind(t.business).bind(t.since(now)).execute(&self.0).await.map_err(|_|PagerError::Internal)?;
        Ok(())
    }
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
        self.release_number(business, &ticket.code, since).await?;
        let expected = (prep > 0).then(|| now + chrono::Duration::minutes(prep.into()));
        match sqlx::query("INSERT INTO pager_tickets (business_id,number,label,label_kind,status,source,public_token,phone_linked,created_at,expected_ready_at)
            VALUES (?,?,?,'number','waiting','customer',?,TRUE,?,?)")
            .bind(business).bind(&ticket.code).bind(&ticket.code).bind(&ticket.token).bind(now).bind(expected).execute(&self.0).await{
            Ok(_)=>Ok(()),
            Err(sqlx::Error::Database(e)) if e.is_unique_violation()=>Err(PagerError::LabelTaken),
            Err(_)=>Err(PagerError::Internal)
        }
    }
    async fn expire_stale(
        &self,
        business: i64,
        kind: Lifetime,
        since: chrono::NaiveDateTime,
    ) -> Result<(), PagerError> {
        let filter = match kind {
            Lifetime::Unlabelled => "label_kind IS NULL",
            Lifetime::Labelled => "label_kind IS NOT NULL AND pos_order_id IS NULL",
            Lifetime::Order => "pos_order_id IS NOT NULL",
        };
        let condition = format!(
            "business_id=? AND status IN ('waiting','ready') AND {filter} AND created_at<?"
        );
        // Read IDs first so concurrent scans don't lock the entire venue range.
        let ids = sqlx::query_scalar::<_, i64>(sqlx::AssertSqlSafe(format!(
            "SELECT id FROM pager_tickets WHERE {condition}"
        )))
        .bind(business)
        .bind(since)
        .fetch_all(&self.0)
        .await
        .map_err(|_| PagerError::Internal)?;
        let update =
            format!("UPDATE pager_tickets SET status='expired' WHERE id=? AND {condition}");
        for id in ids {
            sqlx::query(sqlx::AssertSqlSafe(update.as_str()))
                .bind(id)
                .bind(business)
                .bind(since)
                .execute(&self.0)
                .await
                .map_err(|_| PagerError::Internal)?;
        }
        Ok(())
    }
    async fn open_codes(
        &self,
        business: i64,
        since: chrono::NaiveDateTime,
    ) -> Result<Vec<String>, PagerError> {
        sqlx::query_scalar("SELECT CAST(COALESCE(match_number,match_word,match_code,'') AS CHAR) FROM pager_tickets WHERE business_id=? AND status IN ('waiting','ready') AND label_kind IS NULL AND created_at>=?")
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
        sqlx::query_as("SELECT CAST(created_at AS DATETIME) AS created_at,CAST(ready_at AS DATETIME) AS ready_at FROM pager_tickets WHERE business_id=? AND label_kind IS NOT NULL AND created_at>=? ORDER BY id LIMIT 50000")
            .bind(business).bind(since).fetch_all(&self.0).await.map_err(|_|PagerError::Internal)
    }
    async fn settings(&self, business: i64) -> Result<Settings, PagerError> {
        sqlx::query("SELECT enabled,CAST(label_mode AS CHAR) AS label_mode,review_url,prep_minutes,customer_numbers,CAST(ringtone AS CHAR) AS ringtone,
            menu_orders,CAST(menu_order_types AS CHAR) AS menu_order_types,counter_orders,orders_per_15min,busy_extra_minutes,CAST(busy_until AS DATETIME) AS busy_until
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
