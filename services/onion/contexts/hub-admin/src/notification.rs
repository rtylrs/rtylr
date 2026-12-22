use onion_platform::backplane::Backplane;
use sqlx::mysql::MySqlPool;
use sqlx::{MySql, QueryBuilder};

pub async fn create_notifications(
    pool: &MySqlPool,
    backplane: &Backplane,
    owner_id: i64,
    business_id: i64,
    user_ids: &[i64],
    title: &str,
    body: &str,
    notification_type: &str,
    link: &str,
) -> Result<(), String> {
    let user_ids: Vec<i64> = user_ids.iter().copied().filter(|id| *id > 0).collect();
    if owner_id <= 0 || business_id <= 0 || user_ids.is_empty() {
        return Err("notification owner, business, and recipient are required".into());
    }
    if title.is_empty() || notification_type.is_empty() {
        return Err("notification title and type are required".into());
    }
    let mut query = QueryBuilder::<MySql>::new(
        "INSERT INTO hub_notifications (owner_id, business_id, user_id, title, body, type, link) ",
    );
    query.push_values(&user_ids, |mut row, user_id| {
        row.push_bind(owner_id)
            .push_bind(business_id)
            .push_bind(*user_id)
            .push_bind(title.to_string())
            .push_bind((!body.is_empty()).then(|| body.to_string()))
            .push_bind(notification_type.to_string())
            .push_bind((!link.is_empty()).then(|| link.to_string()));
    });
    query
        .build()
        .execute(pool)
        .await
        .map_err(|error| error.to_string())?;
    let patterns: Vec<String> = user_ids
        .iter()
        .flat_map(|user_id| {
            [
                format!("cache:user:{user_id}:*"),
                format!("cache:notifications:{business_id}:user:{user_id}*"),
            ]
        })
        .collect();
    backplane.invalidate(&patterns).await;
    Ok(())
}

pub async fn record_team_audit(
    pool: &MySqlPool,
    business_id: i64,
    actor_id: i64,
    entity_type: &str,
    entity_id: i64,
    action: &str,
    description: &str,
) {
    let entries = [(entity_id, description.to_string())];
    record_team_audits(pool, business_id, actor_id, entity_type, action, &entries).await;
}

/// The same action on several entities, given as ids and descriptions.
pub async fn record_team_audits(
    pool: &MySqlPool,
    business_id: i64,
    actor_id: i64,
    entity_type: &str,
    action: &str,
    entries: &[(i64, String)],
) {
    let entries: Vec<_> = entries.iter().filter(|(id, _)| *id > 0).collect();
    if business_id <= 0 || entries.is_empty() {
        return;
    }
    let now = chrono::Utc::now().naive_utc();
    let mut query = QueryBuilder::<MySql>::new(
        "INSERT INTO team_outbox (business_id, event_type, subject_type, subject_id, payload, dedupe_key, occurred_at) ",
    );
    query.push_values(entries, |mut row, (entity_id, description)| {
        let payload = serde_json::json!({
            "app": "hub",
            "actor_id": actor_id,
            "action": action,
            "description": description,
            "old_values": null,
            "new_values": null,
            "ip_address": "",
        });
        row.push_bind(business_id)
            .push("'entity_mutated'")
            .push_bind(entity_type.to_string())
            .push_bind(*entity_id)
            .push_bind(payload.to_string())
            .push_bind(format!("mutation:{}", uuid::Uuid::new_v4()))
            .push_bind(now);
    });
    query.push(" ON DUPLICATE KEY UPDATE id = id");
    let _ = query.build().execute(pool).await;
}
