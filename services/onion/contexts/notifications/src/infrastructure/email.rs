use super::*;
use crate::{
    application::{
        email::{MailStore, Target},
        push::Update,
    },
    domain::delivery::Notice,
};
use chrono::NaiveDateTime;
use onion_platform::email::queue::{enqueue, Message};
use sqlx::{MySql, QueryBuilder};

#[async_trait::async_trait]
impl MailStore for SqlxInbox {
    async fn pending(&self, now: DateTime<Utc>) -> sqlx::Result<Vec<Notice>> {
        push::decode(
            QueryBuilder::<MySql>::new(NOTICE_SELECT)
                .push(" FROM hub_notifications n WHERE email_due_at<=")
                .push_bind(now.naive_utc())
                .push(" AND emailed_at IS NULL ORDER BY business_id,user_id,id LIMIT 500")
                .build()
                .fetch_all(&self.0)
                .await?,
        )
    }
    async fn targets(&self, offset: i64) -> sqlx::Result<Vec<Target>> {
        let rows=sqlx::query_as::<_,(i64,i64,String,String,Option<NaiveDateTime>,Option<NaiveDateTime>)>("SELECT business_id,user_id,CAST(digest_time AS CHAR),CAST(timezone AS CHAR),CAST(last_digest_at AS DATETIME),CAST(paused_until AS DATETIME) FROM hub_notification_settings WHERE email_mode='digest' ORDER BY business_id,user_id LIMIT 200 OFFSET ?").bind(offset).fetch_all(&self.0).await?;
        Ok(rows
            .into_iter()
            .map(
                |(business, user, digest_time, timezone, last, pause)| Target {
                    recipient: Recipient { business, user },
                    last: last.map(|v| v.and_utc()),
                    settings: DeliverySettings {
                        digest_time,
                        timezone,
                        paused_until: pause.map(|v| v.and_utc().to_rfc3339()),
                        ..defaults()
                    },
                },
            )
            .collect())
    }
    async fn summary(&self, r: Recipient, since: DateTime<Utc>) -> sqlx::Result<Vec<Notice>> {
        push::decode(QueryBuilder::<MySql>::new(NOTICE_SELECT).push(" FROM hub_notifications n WHERE business_id=").push_bind(r.business).push(" AND user_id=").push_bind(r.user).push(" AND email_wanted=TRUE AND emailed_at IS NULL AND is_read=FALSE AND resolved_at IS NULL AND created_at>").push_bind(since.naive_utc()).push(" ORDER BY id DESC LIMIT 50").build().fetch_all(&self.0).await?)
    }
    async fn summarized(&self, r: Recipient, now: DateTime<Utc>) -> sqlx::Result<()> {
        sqlx::query("UPDATE hub_notification_settings SET last_digest_at=? WHERE business_id=? AND user_id=?").bind(now.naive_utc()).bind(r.business).bind(r.user).execute(&self.0).await?;
        Ok(())
    }
    async fn mark(&self, r: Recipient, rows: &[&Notice], change: Update) -> sqlx::Result<u64> {
        self.change_delivery(r, rows, change, true).await
    }
    async fn address(&self, r: Recipient) -> sqlx::Result<Option<(String, String)>> {
        sqlx::query_as("SELECT u.email,IF(b.is_active,COALESCE(b.name,''),'') FROM users u JOIN businesses b ON b.id=? WHERE u.id=? AND COALESCE(b.is_active,TRUE)=TRUE AND (b.owner_id=u.id OR EXISTS(SELECT 1 FROM authorization_business_members m WHERE m.business_id=b.id AND m.user_id=u.id AND m.status='active'))").bind(r.business).bind(r.user).fetch_optional(&self.0).await
    }
    async fn token(&self, r: Recipient, event: &str) -> sqlx::Result<String> {
        let mut random = [0; 24];
        getrandom::fill(&mut random)
            .map_err(|_| sqlx::Error::Protocol("notification token generation failed".into()))?;
        let token = hex::encode(random);
        sqlx::query("INSERT INTO hub_notification_unsubscribe_tokens(token_hash,business_id,user_id,event_type) VALUES(?,?,?,?)").bind(secret_hash(&token)).bind(r.business).bind(r.user).bind(event).execute(&self.0).await?;
        Ok(token)
    }
    async fn queue(&self, msg: &Message) -> sqlx::Result<()> {
        enqueue(&self.0, msg).await
    }
}
