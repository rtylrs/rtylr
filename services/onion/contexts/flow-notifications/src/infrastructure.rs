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
        let total = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT COUNT(*) FROM hub_notifications n WHERE {VISIBLE}"
        )))
        .bind(recipient.business)
        .bind(recipient.user)
        .fetch_one(&self.0)
        .await
        .map_err(|e| e.to_string())?;
        let query = format!("SELECT n.id, n.type, n.title, COALESCE(n.body,'') AS body,
            n.actor_id, CAST(n.subject_type AS CHAR) AS subject_type, n.subject_id,
            n.subject_title, n.context_label, CAST(n.context_color AS CHAR) AS context_color,
            n.is_read, CAST(n.created_at AS DATETIME) AS created_at,
            COALESCE(NULLIF(u.full_name,''),u.email,'') AS actor_name
            FROM hub_notifications n LEFT JOIN users u ON u.id = n.actor_id AND u.id > 0
            AND EXISTS (SELECT 1 FROM businesses b WHERE b.id = n.business_id AND
                (b.owner_id = u.id OR u.business_id = b.id OR EXISTS (
                    SELECT 1 FROM authorization_business_members m WHERE m.business_id = b.id AND m.user_id = u.id)))
            WHERE {VISIBLE} ORDER BY n.created_at DESC, n.id DESC LIMIT ? OFFSET ?");
        let rows = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    #[ignore = "requires ONION_TEST_DATABASE_URL pointing to a migrated MySQL fixture"]
    async fn lists_flow_notices_for_only_the_current_recipient() -> Result<(), String> {
        let url = std::env::var("ONION_TEST_DATABASE_URL").expect("missing fixture URL");
        let pool = sqlx::mysql::MySqlPoolOptions::new()
            .max_connections(1)
            .connect(&url)
            .await
            .unwrap();
        sqlx::raw_sql(
            "CREATE TEMPORARY TABLE flow_fixture LIKE hub_notifications;
             INSERT INTO flow_fixture
                (id, owner_id, business_id, user_id, app, title, subject_type, subject_id,
                 context_color, created_at, show_in_app, snoozed_until)
             VALUES
                (1,1,10,1,'flow','Old task','task',42,'blue','2010-01-01',TRUE,NULL),
                (2,1,10,1,'flow','Legacy','',NULL,'',NULL,TRUE,NULL),
                (3,2,20,1,'flow','Other business','project',42,'',NULL,TRUE,NULL),
                (4,1,10,2,'flow','Other recipient','',NULL,'',NULL,TRUE,NULL),
                (5,1,10,1,'hub','Other app','',NULL,'',NULL,TRUE,NULL),
                (6,1,10,1,'flow','Hidden','',NULL,'',NULL,FALSE,NULL),
                (7,1,10,1,'flow','Later','',NULL,'',NULL,TRUE,NOW() + INTERVAL 1 DAY);
             ALTER TABLE flow_fixture RENAME TO hub_notifications;",
        )
        .execute(&pool)
        .await
        .unwrap();
        let store = SqlxInbox(pool);
        let recipient = Recipient {
            business: 10,
            user: 1,
        };
        let (rows, total) = store.list(recipient, &Page::new(1, 1)).await?;
        assert_eq!((total, rows.len(), rows[0].id), (2, 1, 1));
        assert_eq!(rows[0].task_id, Some(42));
        assert_eq!(rows[0].project_color, "blue");
        assert_eq!(rows[0].created.unwrap().to_string(), "2010-01-01 00:00:00");
        let (rows, _) = store.list(recipient, &Page::new(2, 1)).await?;
        assert_eq!(rows[0].id, 2);
        assert!(rows[0].created.is_none() && rows[0].actor_id.is_none());
        assert!(rows[0].description.is_empty() && rows[0].actor_name.is_empty());
        let page = Page::new(1, 50);
        let other_business = Recipient {
            business: 20,
            ..recipient
        };
        let (rows, total) = store.list(other_business, &page).await?;
        assert_eq!((total, rows[0].id, rows[0].task_id), (1, 3, None));
        let (rows, total) = store
            .list(
                Recipient {
                    user: 2,
                    ..recipient
                },
                &page,
            )
            .await?;
        assert_eq!((total, rows[0].id), (1, 4));
        let (rows, total) = store
            .list(
                Recipient {
                    user: 2,
                    ..other_business
                },
                &page,
            )
            .await?;
        assert!(rows.is_empty() && total == 0);
        Ok(())
    }
}
