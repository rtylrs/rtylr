use crate::domain::{Filter, Recipient};
use chrono::NaiveDateTime;
use sqlx::{MySql, MySqlPool, QueryBuilder, Row};
use voxie_contracts::contracts::hub::notification::v1::types::{
    ListNotificationsResponse, Notification,
};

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
    let mut q=QueryBuilder::<MySql>::new("SELECT n.*,CAST(n.created_at AS DATETIME(6)) creation_time,CAST(n.resolved_at IS NOT NULL AS SIGNED) handled,
        (SELECT COALESCE(NULLIF(u.full_name,''),u.email) FROM users u JOIN businesses b ON b.id=n.business_id
         WHERE u.id=n.actor_id AND (b.owner_id=u.id OR u.business_id=b.id OR EXISTS(SELECT 1 FROM authorization_business_members m WHERE m.business_id=b.id AND m.user_id=u.id))) display_name");
    conditions(&mut q, r, &f);
    if let Some((at, id)) = cursor {
        q.push(" AND (n.created_at,n.id)<(")
            .push_bind(at)
            .push(",")
            .push_bind(id)
            .push(")");
    }
    q.push(" ORDER BY n.created_at DESC,n.id DESC LIMIT ")
        .push_bind(f.limit + 1);
    let mut rows = q.build().fetch_all(pool).await?;
    let mut next_cursor = String::new();
    if rows.len() > f.limit as usize {
        rows.pop();
        if let Some(last) = rows.last() {
            next_cursor =
                onion_platform::cursor::encode(last.try_get("creation_time")?, last.try_get("id")?);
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
        let text = |key: &str| {
            row.try_get::<Option<String>, _>(key)
                .map(Option::unwrap_or_default)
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
                .try_get::<NaiveDateTime, _>("creation_time")?
                .format("%Y-%m-%dT%H:%M:%SZ")
                .to_string(),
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
