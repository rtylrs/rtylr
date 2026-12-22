use super::*;
use crate::{
    application::push::{PushStore, Update},
    domain::delivery::Notice,
};
use onion_platform::webpush::Subscription;
use sqlx::{MySql, QueryBuilder, Row};

#[async_trait::async_trait]
impl PushStore for SqlxInbox {
    async fn due(&self, now: DateTime<Utc>) -> sqlx::Result<Vec<Notice>> {
        let rows = QueryBuilder::<MySql>::new(NOTICE_SELECT)
            .push(" FROM hub_notifications n WHERE push_due_at<=")
            .push_bind(now.naive_utc())
            .push(" AND pushed_at IS NULL ORDER BY business_id,user_id,id LIMIT 500")
            .build()
            .fetch_all(&self.0)
            .await?;
        decode(rows)
    }
    async fn delivery(&self, r: Recipient) -> sqlx::Result<DeliverySettings> {
        self.own_delivery_settings(r).await
    }
    async fn devices(&self, user: i64) -> sqlx::Result<Vec<(i64, Subscription)>> {
        Ok(sqlx::query_as::<_,(i64,String,String,String)>("SELECT id,CAST(endpoint AS CHAR),CAST(p256dh AS CHAR),CAST(auth AS CHAR) FROM hub_notification_push_subscriptions WHERE user_id=? ORDER BY updated_at DESC,id DESC")
            .bind(user).fetch_all(&self.0).await?.into_iter().map(|(id,endpoint,p256dh,auth)|(id,Subscription{endpoint,p256dh,auth})).collect())
    }
    async fn forget(&self, user: i64, id: i64) -> sqlx::Result<()> {
        sqlx::query("DELETE FROM hub_notification_push_subscriptions WHERE user_id=? AND id=?")
            .bind(user)
            .bind(id)
            .execute(&self.0)
            .await?;
        Ok(())
    }
    async fn language(&self, user: i64) -> sqlx::Result<String> {
        Ok(sqlx::query_scalar(
            "SELECT CAST(language AS CHAR) FROM hub_notification_profiles WHERE user_id=?",
        )
        .bind(user)
        .fetch_optional(&self.0)
        .await?
        .unwrap_or_default())
    }
    async fn update(&self, r: Recipient, rows: &[&Notice], change: Update) -> sqlx::Result<u64> {
        self.change_delivery(r, rows, change, false).await
    }
}
pub(super) fn decode(rows: Vec<sqlx::mysql::MySqlRow>) -> sqlx::Result<Vec<Notice>> {
    rows.into_iter()
        .map(|row| {
            let text = |key: &str| -> sqlx::Result<String> {
                match row.try_get::<Option<String>, _>(key) {
                    Ok(value) => Ok(value.unwrap_or_default()),
                    Err(_) => Ok(row
                        .try_get::<Option<Vec<u8>>, _>(key)?
                        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
                        .unwrap_or_default()),
                }
            };
            Ok(Notice {
                id: row.try_get("id")?,
                business: row.try_get("business_id")?,
                user: row.try_get("user_id")?,
                app: text("app")?,
                event: text("event_type")?,
                title: text("title")?,
                body: text("body")?,
                actor_id: row
                    .try_get::<Option<i64>, _>("actor_id")?
                    .unwrap_or_default(),
                actor: text("display_name")?,
                subject: text("subject_title")?,
                context: text("context_label")?,
                link: text("link")?,
                handled: row.try_get::<bool, _>("is_read")?
                    || row.try_get::<i64, _>("handled")? != 0,
                created: row.try_get("creation_time")?,
                breakthrough: row.try_get("breakthrough")?,
            })
        })
        .collect()
}
impl SqlxInbox {
    pub(super) async fn change_delivery(
        &self,
        r: Recipient,
        rows: &[&Notice],
        change: Update,
        email: bool,
    ) -> sqlx::Result<u64> {
        if rows.is_empty() {
            return Ok(0);
        }
        let mut q = QueryBuilder::<MySql>::new("UPDATE hub_notifications SET ");
        let (due, sent) = if email {
            ("email_due_at", "emailed_at")
        } else {
            ("push_due_at", "pushed_at")
        };
        match change {
            Update::Defer(until) => q.push(due).push("=").push_bind(until.naive_utc()),
            Update::Drop => q.push(due).push("=NULL"),
            Update::Claim(at) => q.push(sent).push("=").push_bind(at.naive_utc()),
            Update::Release => q.push(sent).push("=NULL"),
        };
        q.push(" WHERE business_id=")
            .push_bind(r.business)
            .push(" AND user_id=")
            .push_bind(r.user)
            .push(" AND id IN (");
        let mut ids = q.separated(",");
        for row in rows {
            ids.push_bind(row.id);
        }
        q.push(")");
        if matches!(change, Update::Claim(_)) {
            q.push(" AND ").push(sent).push(" IS NULL");
        }
        Ok(q.build().execute(&self.0).await?.rows_affected())
    }
}
