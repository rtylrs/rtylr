//! The statuses every new project starts with.
use sqlx::{mysql::MySqlRow, MySqlConnection, QueryBuilder, Row};
use voxie_contracts::contracts::flow::status::v2::types::StatusTemplateItem;

/// How many rows one insert holds.
const BATCH: usize = 500;

/// The statuses of a business that has not chosen its own.
pub fn defaults() -> Vec<StatusTemplateItem> {
    [
        ("Backlog", "backlog", "backlog", "#94a3b8", 0),
        ("To Do", "backlog", "todo", "#9ca3af", 10),
        ("In Progress", "active", "in_progress", "#3b82f6", 20),
        ("In Review", "active", "in_review", "#f59e0b", 30),
        ("Done", "done", "done", "#22c55e", 900),
        ("Cancelled", "cancelled", "cancelled", "#ef4444", 1000),
    ]
    .into_iter()
    .map(
        |(name, bucket, legacy, color, sort_order)| StatusTemplateItem {
            name: name.into(),
            bucket: bucket.into(),
            legacy_status: legacy.into(),
            color: color.into(),
            sort_order,
        },
    )
    .collect()
}

/// The statuses new projects of this business start with.
pub async fn template(
    c: &mut MySqlConnection,
    business: i64,
) -> sqlx::Result<Vec<StatusTemplateItem>> {
    let rows = sqlx::query(
        "SELECT name,bucket,legacy_status,color,sort_order FROM flow_status_templates WHERE business_id=? ORDER BY sort_order,id",
    )
    .bind(business)
    .try_map(|r: MySqlRow| {
        Ok(StatusTemplateItem {
            name: r.try_get(0)?,
            bucket: r.try_get(1)?,
            legacy_status: r.try_get(2)?,
            color: r.try_get(3)?,
            sort_order: r.try_get(4)?,
        })
    })
    .fetch_all(c)
    .await?;
    Ok(if rows.is_empty() { defaults() } else { rows })
}

/// Gives a project without statuses its first ones. The first "todo" one is the default. The caller
/// makes sure that nobody else does the same at that moment.
pub async fn seed(
    c: &mut MySqlConnection,
    business: i64,
    project: i64,
    user: i64,
) -> sqlx::Result<()> {
    let items = template(c, business).await?;
    let mut assigned = false;
    for items in items.chunks(BATCH) {
        QueryBuilder::new("INSERT INTO flow_statuses(business_id,project_id,name,bucket,legacy_status,color,sort_order,is_default,created_by) ")
            .push_values(items, |mut row, i| {
                let default = !assigned && i.legacy_status == "todo";
                assigned |= default;
                row.push_bind(business)
                    .push_bind(project)
                    .push_bind(&i.name)
                    .push_bind(&i.bucket)
                    .push_bind(&i.legacy_status)
                    .push_bind(&i.color)
                    .push_bind(i.sort_order)
                    .push_bind(default)
                    .push_bind(user);
            })
            .build()
            .execute(&mut *c)
            .await?;
    }
    Ok(())
}
