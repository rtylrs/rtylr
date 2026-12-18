use crate::{
    application::{NotificationStore, Recipient},
    domain::{Notice, Page},
};
use sqlx::{MySqlPool, Row};

pub struct SqlxInbox(pub MySqlPool);

const VISIBLE: &str = "n.business_id = ? AND n.user_id = ? AND n.app = 'flow'
    AND n.show_in_app = TRUE AND (n.snoozed_until IS NULL OR n.snoozed_until <= CURRENT_TIMESTAMP)";

#[async_trait::async_trait]
impl NotificationStore for SqlxInbox {
    async fn list(&self, recipient: Recipient, page: &Page) -> Result<(Vec<Notice>, i64), String> {
        let total = sqlx::query_scalar(&format!(
            "SELECT COUNT(*) FROM hub_notifications n WHERE {VISIBLE}"
        ))
        .bind(recipient.business)
        .bind(recipient.user)
        .fetch_one(&self.0)
        .await
        .map_err(|e| e.to_string())?;
        let query = format!("SELECT n.id, n.type, n.title, COALESCE(n.body,'') AS body,
            n.actor_id, n.subject_type, n.subject_id, n.subject_title, n.context_label,
            n.context_color, n.is_read, n.created_at,
            COALESCE(NULLIF(u.full_name,''),u.email,'') AS actor_name
            FROM hub_notifications n LEFT JOIN users u ON u.id = n.actor_id AND u.id > 0
            AND EXISTS (SELECT 1 FROM businesses b WHERE b.id = n.business_id AND
                (b.owner_id = u.id OR u.business_id = b.id OR EXISTS (
                    SELECT 1 FROM authorization_business_members m WHERE m.business_id = b.id AND m.user_id = u.id)))
            WHERE {VISIBLE} ORDER BY n.created_at DESC, n.id DESC LIMIT ? OFFSET ?");
        let rows = sqlx::query(&query)
            .bind(recipient.business)
            .bind(recipient.user)
            .bind(page.limit)
            .bind(page.offset().min(i64::from(i32::MAX)))
            .try_map(|r: sqlx::mysql::MySqlRow| {
                let task =
                    r.try_get::<Option<String>, _>("subject_type")?.as_deref() == Some("task");
                Ok(Notice {
                    id: r.try_get("id")?,
                    kind: r.try_get("type")?,
                    title: r.try_get("title")?,
                    description: r.try_get("body")?,
                    task_id: r
                        .try_get::<Option<i64>, _>("subject_id")?
                        .filter(|id| task && *id > 0),
                    task_title: r
                        .try_get::<Option<String>, _>("subject_title")?
                        .unwrap_or_default(),
                    actor_id: r
                        .try_get::<Option<i64>, _>("actor_id")?
                        .filter(|id| *id > 0),
                    actor_name: r.try_get("actor_name")?,
                    project: r
                        .try_get::<Option<String>, _>("context_label")?
                        .unwrap_or_default(),
                    project_color: r
                        .try_get::<Option<String>, _>("context_color")?
                        .unwrap_or_default(),
                    read: r.try_get("is_read")?,
                    created: r.try_get("created_at")?,
                })
            })
            .fetch_all(&self.0)
            .await
            .map_err(|e| e.to_string())?;
        Ok((rows, total))
    }

    async fn mark_read(&self, recipient: Recipient, id: Option<i64>) -> Result<(), String> {
        use onion_notifications::{application::InboxStore, domain::Change};
        if let Some(id) = id {
            return onion_notifications::infrastructure::SqlxInbox(self.0.clone())
                .apply(recipient, Change::Read(id))
                .await
                .map(|_| ())
                .map_err(|_| "failed to mark notification read".into());
        }
        sqlx::query("UPDATE hub_notifications SET is_read = TRUE WHERE business_id = ? AND user_id = ? AND app = 'flow' AND is_read = FALSE")
            .bind(recipient.business)
            .bind(recipient.user)
            .execute(&self.0)
            .await
            .map_err(|e| e.to_string())?;
        Ok(())
    }
}
