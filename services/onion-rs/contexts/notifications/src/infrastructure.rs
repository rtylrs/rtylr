use crate::{
    application::{InboxStore, ProfileStore, UnsubscribeLinks},
    domain::{BulkAction, Change, InboxError, ProfileError, Recipient},
};
use chrono::{DateTime, Utc};
use sqlx::MySqlPool;

pub struct SqlxInbox(pub MySqlPool);

impl SqlxInbox {
    async fn bulk(
        &self,
        recipient: Recipient,
        action: BulkAction,
        ids: Vec<i64>,
    ) -> Result<u64, InboxError> {
        let mut query = sqlx::QueryBuilder::<sqlx::MySql>::new("UPDATE hub_notifications SET ");
        // SQLx enables CLIENT_FOUND_ROWS. Match only rows whose stored value will change.
        let guard = match action {
            BulkAction::Read => {
                query.push("is_read=TRUE");
                "is_read=FALSE"
            }
            BulkAction::Unread => {
                query.push("is_read=FALSE");
                "is_read=TRUE"
            }
            BulkAction::Done => {
                query.push("resolved_at=CASE WHEN needs_action=TRUE THEN COALESCE(resolved_at,CURRENT_TIMESTAMP) ELSE resolved_at END, is_read=TRUE");
                "(is_read=FALSE OR (needs_action=TRUE AND resolved_at IS NULL))"
            }
            BulkAction::Snooze(end) => {
                query
                    .push("snoozed_until=")
                    .push_bind(end.naive_utc())
                    .push(", is_read=FALSE");
                "(is_read=TRUE OR NOT (snoozed_until <=> CAST("
            }
        };
        query
            .push(" WHERE business_id=")
            .push_bind(recipient.business)
            .push(" AND user_id=")
            .push_bind(recipient.user)
            .push(" AND ")
            .push(guard);
        if let BulkAction::Snooze(end) = action {
            query.push_bind(end.naive_utc()).push(" AS DATETIME(0))))");
        }
        query.push(" AND id IN (");
        let mut values = query.separated(",");
        for id in ids {
            values.push_bind(id);
        }
        query.push(")");
        Ok(query.build().execute(&self.0).await?.rows_affected())
    }
}

impl From<sqlx::Error> for InboxError {
    fn from(_: sqlx::Error) -> Self {
        Self::Storage
    }
}

#[async_trait::async_trait]
impl InboxStore for SqlxInbox {
    async fn apply(&self, recipient: Recipient, change: Change) -> Result<u64, InboxError> {
        let Recipient { business, user } = recipient;
        let statement = match change {
            Change::ReadAllForApp(app)=>sqlx::query(
                "UPDATE hub_notifications SET is_read=TRUE WHERE app=? AND business_id=? AND user_id=? AND is_read=FALSE"
            ).bind(app),
            Change::Read(id) => sqlx::query(
                "UPDATE hub_notifications SET is_read=TRUE WHERE id=? AND business_id=? AND user_id=?",
            ).bind(id),
            Change::ReadAll => sqlx::query(
                "UPDATE hub_notifications SET is_read=TRUE
                 WHERE business_id=? AND user_id=? AND is_read=FALSE",
            ),
            Change::Done(id) => sqlx::query(
                "UPDATE hub_notifications SET resolved_at=COALESCE(resolved_at,CURRENT_TIMESTAMP), is_read=TRUE
                 WHERE id=? AND business_id=? AND user_id=? AND needs_action=TRUE",
            ).bind(id),
            Change::Snooze(id, until) => {
                let matched = sqlx::query(
                    "UPDATE hub_notifications SET snoozed_until=?, is_read=FALSE
                     WHERE id=? AND business_id=? AND user_id=?",
                )
                    .bind(until.map(|end| end.naive_utc()))
                    .bind(id)
                    .bind(business)
                    .bind(user)
                    .execute(&self.0).await?.rows_affected();
                if matched == 0 {
                    return Err(InboxError::NotFound);
                }
                return Ok(matched);
            }
            Change::Bulk(action, ids) => return self.bulk(recipient, action, ids).await,
            Change::Pause { until, release } => {
                let mut tx = self.0.begin().await?;
                sqlx::query("INSERT INTO hub_notification_settings (business_id,user_id,paused_until)
                    VALUES (?,?,?) ON DUPLICATE KEY UPDATE paused_until=VALUES(paused_until)")
                    .bind(business)
                    .bind(user)
                    .bind(until.map(|end| end.naive_utc()))
                    .execute(&mut *tx).await?;
                for sql in [
                    "UPDATE hub_notifications SET email_due_at=GREATEST(created_at + INTERVAL 5 MINUTE,?)
                     WHERE business_id=? AND user_id=? AND emailed_at IS NULL AND email_due_at>?",
                    "UPDATE hub_notifications SET push_due_at=GREATEST(created_at + INTERVAL 1 MINUTE,?)
                     WHERE business_id=? AND user_id=? AND pushed_at IS NULL AND push_due_at>?",
                ] {
                    sqlx::query(sql)
                        .bind(release.naive_utc())
                        .bind(business)
                        .bind(user)
                        .bind(release.naive_utc())
                        .execute(&mut *tx).await?;
                }
                tx.commit().await?;
                return Ok(0);
            }
        };
        Ok(statement
            .bind(business)
            .bind(user)
            .execute(&self.0)
            .await?
            .rows_affected())
    }
}

pub struct SqlxProfiles(pub MySqlPool);

#[async_trait::async_trait]
impl ProfileStore for SqlxProfiles {
    async fn language(&self, user: i64) -> Result<Option<String>, ProfileError> {
        sqlx::query_scalar("SELECT language FROM hub_notification_profiles WHERE user_id = ?")
            .bind(user)
            .fetch_optional(&self.0)
            .await
            .map_err(|_| ProfileError::Storage)
    }
    async fn save(&self, user: i64, language: &str) -> Result<(), ProfileError> {
        sqlx::query("INSERT INTO hub_notification_profiles (user_id, language) VALUES (?, ?) ON DUPLICATE KEY UPDATE language = VALUES(language)")
            .bind(user).bind(language).execute(&self.0).await.map_err(|_|ProfileError::Storage)?;
        Ok(())
    }
}

pub struct SqlxUnsubscribeLinks(pub MySqlPool);

#[async_trait::async_trait]
impl UnsubscribeLinks for SqlxUnsubscribeLinks {
    async fn delete_before(&self, cutoff: DateTime<Utc>) -> Result<(), String> {
        sqlx::query(
            "DELETE FROM hub_notification_unsubscribe_tokens WHERE created_at < ? LIMIT 5000",
        )
        .bind(cutoff.naive_utc())
        .execute(&self.0)
        .await
        .map_err(|err| err.to_string())?;
        Ok(())
    }
}
