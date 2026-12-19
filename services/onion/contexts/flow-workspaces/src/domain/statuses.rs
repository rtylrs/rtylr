use crate::status::StatusTemplateItem as Item;
pub fn validate_task_order(task: i64, ids: &[i64]) -> Result<(), Error> {
    if ids.is_empty() {
        return Ok(());
    }
    let mut seen = std::collections::HashSet::new();
    if ids.len() > 500 || ids.iter().any(|&id| id <= 0 || !seen.insert(id)) || !seen.contains(&task)
    {
        return Err(Error::Invalid("Invalid ordered_task_ids"));
    }
    Ok(())
}
#[derive(Debug)]
pub enum Error {
    Conflict(&'static str),
    Missing,
    Duplicate,
    Invalid(&'static str),
    Denied,
    Storage,
}
pub struct TaskNotice {
    pub id: i64,
    pub project: i64,
    pub assignee: i64,
    pub reporter: i64,
    pub title: String,
    pub context: String,
    pub color: String,
}
pub fn shown(status: &str, name: &str) -> String {
    if !name.is_empty() {
        return name.into();
    }
    defaults()
        .into_iter()
        .find(|v| v.legacy_status == status)
        .map(|v| v.name)
        .unwrap_or_else(|| status.into())
}
impl From<sqlx::Error> for Error {
    fn from(e: sqlx::Error) -> Self {
        if e.as_database_error()
            .is_some_and(|e| e.is_unique_violation())
        {
            Self::Duplicate
        } else {
            eprintln!("Flow status storage error: {e}");
            Self::Storage
        }
    }
}
pub fn defaults() -> Vec<Item> {
    [
        ("Backlog", "backlog", "backlog", "#94a3b8", 0),
        ("To Do", "backlog", "todo", "#9ca3af", 10),
        ("In Progress", "active", "in_progress", "#3b82f6", 20),
        ("In Review", "active", "in_review", "#f59e0b", 30),
        ("Done", "done", "done", "#22c55e", 900),
        ("Cancelled", "cancelled", "cancelled", "#ef4444", 1000),
    ]
    .into_iter()
    .map(|(name, bucket, legacy, color, sort_order)| Item {
        name: name.into(),
        bucket: bucket.into(),
        legacy_status: legacy.into(),
        color: color.into(),
        sort_order,
    })
    .collect()
}
pub fn normalize(item: &mut Item) -> Result<(), Error> {
    item.name = item.name.trim().into();
    if item.name.is_empty() {
        return Err(Error::Invalid("Status name is required"));
    }
    let legacy = match item.bucket.as_str() {
        "active" => "in_progress",
        "backlog" | "done" | "cancelled" => item.bucket.as_str(),
        _ => {
            return Err(Error::Invalid(
                "bucket must be one of backlog, active, done, cancelled",
            ))
        }
    };
    if item.legacy_status.is_empty() {
        item.legacy_status = legacy.into()
    }
    if !matches!(
        item.legacy_status.as_str(),
        "backlog" | "todo" | "in_progress" | "in_review" | "done" | "cancelled"
    ) {
        return Err(Error::Invalid(
            "legacy_status must be one of backlog, todo, in_progress, in_review, done, cancelled",
        ));
    }
    if item.color.trim().is_empty() {
        item.color = "#6366f1".into()
    }
    Ok(())
}
pub fn template(items: &mut [Item]) -> Result<(), Error> {
    if !(1..=30).contains(&items.len()) {
        return Err(Error::Invalid(
            "The template needs between 1 and 30 statuses",
        ));
    }
    let mut seen = std::collections::HashSet::new();
    for (index, item) in items.iter_mut().enumerate() {
        normalize(item)?;
        if !seen.insert(item.name.to_lowercase()) {
            return Err(Error::Duplicate);
        }
        item.sort_order = index as i32 * 10;
    }
    if !items.iter().any(|i| i.bucket == "done") {
        return Err(Error::Invalid(
            "The template needs at least one done status",
        ));
    }
    Ok(())
}
