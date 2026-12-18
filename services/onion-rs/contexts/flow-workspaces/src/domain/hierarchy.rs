use super::statuses::Error;
use voxie_contracts::contracts::flow::task::v2::types::{
    CreateTaskRequest, FlowTask, TaskFieldValueInput,
};
pub fn copy_input(src: &FlowTask, keep: bool, parent: Option<i64>) -> CreateTaskRequest {
    let mut f = CreateTaskRequest {
        project_id: src.project_id,
        title: src.title.clone(),
        description: src.description.clone(),
        priority: src.priority.clone(),
        assignee_id: src.assignee_id.filter(|_| keep),
        due_date: src.due_date.clone().unwrap_or_default(),
        start_date: src.start_date.clone().unwrap_or_default(),
        estimated_hours: src.estimated_hours,
        effort_minutes: src.effort_minutes,
        labels: src.labels.clone(),
        parent_task_id: parent,
        ..Default::default()
    };
    if parent.is_none() {
        f.parent_task_id = src.parent_task_id.or(src.epic_id);
        f.task_type = src.task_type.clone();
        f.epic_color = src.epic_color.clone();
        f.field_values = src
            .field_values
            .iter()
            .map(|(id, v)| TaskFieldValueInput {
                field_id: id.parse().ok(),
                value: v.value.clone(),
                values: v.values.clone(),
            })
            .collect();
    }
    f
}
pub fn valid_status(status: &str) -> bool {
    matches!(
        status,
        "backlog" | "todo" | "in_progress" | "in_review" | "done" | "cancelled"
    )
}
pub fn story_points(scale: &str, points: i32) -> bool {
    match scale {
        "linear" => (1..=10).contains(&points),
        "tshirt" => matches!(points, 1 | 2 | 3 | 5 | 8),
        _ => matches!(points, 1 | 2 | 3 | 5 | 8 | 13),
    }
}
pub fn task_date(raw: &str) -> Result<Option<chrono::NaiveDate>, ()> {
    if matches!(raw, "" | "-") {
        return Ok(None);
    }
    onion_platform::dates::parse_date_strict(raw)
        .or_else(|| {
            chrono::NaiveDateTime::parse_from_str(raw, "%Y-%m-%dT%H:%M:%SZ")
                .ok()
                .map(|v| v.date())
        })
        .map(Some)
        .ok_or(())
}
pub fn prepare(
    f: &mut voxie_contracts::contracts::flow::task::v2::types::CreateTaskRequest,
) -> Result<(), &'static str> {
    if f.task_type.is_empty() {
        f.task_type = "task".into()
    }
    super::task_type(&f.task_type)?;
    f.epic_color = f.epic_color.trim().into();
    if f.epic_color.len() > 20 {
        return Err("epic_color must be at most 20 characters");
    }
    if !f.epic_color.is_empty() && f.task_type != "epic" {
        return Err("epic_color can only be set on an epic");
    }
    if f.status.is_empty() {
        f.status = "todo".into()
    }
    if f.priority.is_empty() {
        f.priority = "none".into()
    }
    Ok(())
}
pub struct Node {
    pub id: i64,
    pub project: i64,
    pub epic: bool,
    pub parent: Option<i64>,
}
impl Node {
    pub fn place(
        &self,
        parent: &Self,
        has_children: bool,
    ) -> Result<(Option<i64>, Option<i64>), Error> {
        if self.epic {
            return Err(Error::Invalid("an epic cannot have a parent"));
        }
        let cycle = Error::Invalid("a task cannot be its own parent or ancestor");
        if self.id == parent.id {
            return Err(cycle);
        }
        if self.project != parent.project {
            return Err(Error::Invalid("parent must be in the same project"));
        }
        if parent.epic {
            return Ok((None, Some(parent.id)));
        }
        if parent.parent == Some(self.id) {
            return Err(cycle);
        }
        if parent.parent.is_some() || has_children {
            return Err(Error::Invalid(
                "the hierarchy is limited to epic, task and subtask",
            ));
        }
        Ok((Some(parent.id), None))
    }
}
