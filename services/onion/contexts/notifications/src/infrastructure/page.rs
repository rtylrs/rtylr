use crate::domain::{Filter, Recipient};
use chrono::NaiveDateTime;
use sqlx::{MySql, MySqlPool, QueryBuilder, Row};
use voxie_contracts::contracts::hub::notification::v1::types::{
    ListNotificationsResponse, Notification,
};

// MySQL TIMESTAMP starts one second after the epoch. Reserve the epoch for undated rows in cursors.
const UNDATED: NaiveDateTime = chrono::DateTime::UNIX_EPOCH.naive_utc();

fn conditions(q: &mut QueryBuilder<MySql>, r: Recipient, f: &Filter) {
    q.push(" FROM hub_notifications n WHERE n.business_id=").push_bind(r.business).push(" AND n.user_id=").push_bind(r.user)
        .push(" AND n.show_in_app=TRUE AND (n.snoozed_until IS NULL OR n.snoozed_until<=CURRENT_TIMESTAMP)");
    if !f.app.is_empty() {
        q.push(" AND n.app=").push_bind(f.app.clone());
    }
    if !f.kind.is_empty() {
        q.push(" AND (n.event_type LIKE ")
            .push_bind(format!("%.{}", f.kind));
        if f.kind == "mentioned" {
            q.push(" OR n.event_type LIKE '%.keyword'");
        }
        q.push(")");
    }
    if f.unread {
        q.push(" AND n.is_read=FALSE");
    }
    if f.done {
        q.push(" AND n.needs_action=TRUE AND n.resolved_at>=")
            .push_bind((chrono::Utc::now() - chrono::TimeDelta::days(30)).naive_utc());
    }
    if f.needs_you {
        q.push(" AND n.needs_action=TRUE AND n.resolved_at IS NULL");
    }
}
pub async fn list(
    pool: &MySqlPool,
    r: Recipient,
    f: Filter,
    cursor: Option<(NaiveDateTime, i64)>,
) -> sqlx::Result<ListNotificationsResponse> {
    let mut q = QueryBuilder::<MySql>::new(super::NOTICE_SELECT);
    conditions(&mut q, r, &f);
    if let Some((at, id)) = cursor {
        if at == UNDATED {
            q.push(" AND n.created_at IS NULL AND n.id<").push_bind(id);
        } else {
            q.push(" AND (n.created_at IS NULL OR (n.created_at,n.id)<(")
                .push_bind(at)
                .push(",")
                .push_bind(id)
                .push("))");
        }
    }
    q.push(" ORDER BY n.created_at DESC,n.id DESC LIMIT ")
        .push_bind(f.limit + 1);
    let mut rows = q.build().fetch_all(pool).await?;
    let mut next_cursor = String::new();
    if rows.len() > f.limit as usize {
        rows.pop();
        if let Some(last) = rows.last() {
            next_cursor = onion_platform::cursor::encode(
                last.try_get::<Option<NaiveDateTime>, _>("creation_time")?
                    .unwrap_or(UNDATED),
                last.try_get("id")?,
            );
        }
    }
    let needs_you_count = if f.needs_you {
        let mut count = QueryBuilder::<MySql>::new("SELECT COUNT(*)");
        conditions(&mut count, r, &f);
        count
            .build_query_scalar::<i64>()
            .fetch_one(pool)
            .await?
            .min(i32::MAX.into()) as i32
    } else {
        0
    };
    let mut notifications = Vec::with_capacity(rows.len());
    for row in rows {
        let text = |key: &str| -> sqlx::Result<String> {
            match row.try_get::<Option<String>, _>(key) {
                Ok(value) => Ok(value.unwrap_or_default()),
                Err(_) => Ok(row
                    .try_get::<Option<Vec<u8>>, _>(key)?
                    .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
                    .unwrap_or_default()),
            }
        };
        let subject_title = text("subject_title")?;
        let body = text("body")?;
        notifications.push(Notification {
            id: row.try_get("id")?,
            title: text("title")?,
            body: if body.is_empty() {
                subject_title.clone()
            } else {
                body
            },
            r#type: text("type")?,
            app: text("app")?,
            read: row.try_get("is_read")?,
            link: text("link")?,
            event_type: text("event_type")?,
            created_at: row
                .try_get::<Option<NaiveDateTime>, _>("creation_time")?
                .map(|at| at.format("%Y-%m-%dT%H:%M:%SZ").to_string())
                .unwrap_or_default(),
            actor_id: row
                .try_get::<Option<i64>, _>("actor_id")?
                .unwrap_or_default(),
            actor_name: text("display_name")?,
            subject_type: text("subject_type")?,
            subject_id: row
                .try_get::<Option<i64>, _>("subject_id")?
                .unwrap_or_default(),
            subject_title,
            context_label: text("context_label")?,
            context_color: text("context_color")?,
            needs_action: row.try_get("needs_action")?,
            done: row.try_get::<i64, _>("handled")? != 0,
        });
    }
    Ok(ListNotificationsResponse {
        notifications,
        next_cursor,
        needs_you_count,
    })
}

#[cfg(test)]
mod tests {
    use crate::{application::InboxStore, domain::Recipient, infrastructure::SqlxInbox};

    #[tokio::test]
    #[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
    async fn inbox_pages_include_undated_notifications_for_only_the_recipient() -> sqlx::Result<()>
    {
        let pool = sqlx::mysql::MySqlPoolOptions::new()
            .max_connections(1)
            .connect(
                &std::env::var("ONION_TEST_DATABASE_URL").expect("set ONION_TEST_DATABASE_URL"),
            )
            .await?;
        sqlx::raw_sql(
            "CREATE TEMPORARY TABLE inbox_fixture LIKE hub_notifications;
             INSERT INTO inbox_fixture
                 (id, owner_id, business_id, user_id, title, app, subject_type, context_color, created_at)
             VALUES
                 (1,1,1,1,'First','flow','task','blue','2020-01-02 12:00:00'),
                 (2,1,1,1,'Older','flow','task','blue',NULL),
                 (3,1,1,1,'Undated','flow','task','blue',NULL),
                 (4,2,2,1,'Other business','flow','task','blue',NULL),
                 (5,1,1,2,'Other user','flow','task','blue',NULL);
             ALTER TABLE inbox_fixture RENAME TO hub_notifications;",
        )
        .execute(&pool)
        .await?;
        let inbox = SqlxInbox(pool);
        let filter = |limit| crate::domain::Filter {
            app: String::new(),
            kind: String::new(),
            unread: false,
            done: false,
            needs_you: false,
            limit,
        };
        let owner = Recipient {
            business: 1,
            user: 1,
        };
        let page = inbox.list(owner, filter(100), None).await?;
        assert_eq!(page.notifications.len(), 3);
        let first = &page.notifications[0];
        assert_eq!(first.created_at, "2020-01-02T12:00:00Z");
        assert_eq!(first.subject_type, "task");
        assert_eq!(first.context_color, "blue");
        assert!(page.notifications[1].created_at.is_empty());

        let mut cursor = None;
        for id in [1, 3, 2] {
            let page = inbox.list(owner, filter(1), cursor).await?;
            assert_eq!(page.notifications.len(), 1);
            assert_eq!(page.notifications[0].id, id);
            cursor = onion_platform::cursor::decode(&page.next_cursor).unwrap();
            assert_eq!(cursor.is_some(), id != 2);
        }
        for (business, user, expected) in [(2, 1, vec![4]), (1, 2, vec![5]), (2, 2, vec![])] {
            let page = inbox
                .list(Recipient { business, user }, filter(100), None)
                .await?;
            assert_eq!(
                page.notifications.iter().map(|n| n.id).collect::<Vec<_>>(),
                expected
            );
        }
        Ok(())
    }
}
