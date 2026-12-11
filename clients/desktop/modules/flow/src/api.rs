//! Flow's API boundary: paging helpers over the generated clients, plus the
//! partial task update, which the generated `UpdateTaskBody` cannot express
//! (it always serializes title/status/priority/labels, and an empty value
//! would overwrite the task). That one call goes through `send_json` with only
//! the keys being changed, exactly like the web's `flowApi.updateTask`.

use crate::model::{Priority, Task};
use rtylr_api::contracts::flow::task::v2 as task_api;
use rtylr_api::{ApiError, Client, Int64, Method};
use serde_json::{json, Map, Value};

const PAGE: i32 = 500;

pub fn my_tasks(c: &Client) -> Result<Vec<Task>, ApiError> {
    let mut all = Vec::new();
    for page in 1.. {
        let q = task_api::GetMyTasksQuery {
            page: Some(page),
            limit: Some(PAGE),
            ..Default::default()
        };
        let res = task_api::TaskServiceClient(c).get_my_tasks(&q)?;
        let n = res.tasks.len();
        all.extend(res.tasks);
        if !res.pagination.has_next || n == 0 || page >= 100 {
            break;
        }
    }
    Ok(all)
}

/// Every task the caller can see, optionally in one project.
pub fn tasks(c: &Client, project_id: Option<i64>) -> Result<Vec<Task>, ApiError> {
    let mut all = Vec::new();
    for page in 1.. {
        let q = task_api::ListTasksQuery {
            project_id: project_id.map(Int64),
            page: Some(page),
            limit: Some(PAGE),
            ..Default::default()
        };
        let res = task_api::TaskServiceClient(c).list_tasks(&q)?;
        let n = res.tasks.len();
        all.extend(res.tasks);
        if !res.pagination.has_next || n == 0 || page >= 100 {
            break;
        }
    }
    Ok(all)
}

/// A partial task update: only the keys set here are sent.
#[derive(Default, Clone, Debug)]
pub struct TaskPatch(Map<String, Value>);

impl TaskPatch {
    pub fn new() -> Self {
        Self::default()
    }

    fn set(mut self, k: &str, v: Value) -> Self {
        self.0.insert(k.to_string(), v);
        self
    }

    pub fn title(self, v: &str) -> Self {
        self.set("title", json!(v))
    }
    pub fn description(self, v: &str) -> Self {
        self.set("description", json!(v))
    }
    pub fn status(self, v: &str) -> Self {
        self.set("status", json!(v))
    }
    pub fn priority(self, p: Priority) -> Self {
        self.set("priority", json!(p.wire()))
    }
    /// `None` unassigns ('0' on the wire).
    pub fn assignee(self, id: Option<i64>) -> Self {
        self.set("assignee_id", json!(id.unwrap_or(0).to_string()))
    }
    /// Empty clears the date.
    pub fn due_date(self, v: &str) -> Self {
        self.set("due_date", json!(v))
    }
    pub fn start_date(self, v: &str) -> Self {
        self.set("start_date", json!(v))
    }
    pub fn archived(self, v: bool) -> Self {
        self.set("archived", json!(v))
    }
    pub fn focus_pin(self, v: bool) -> Self {
        self.set("focus_pin", json!(v))
    }
    pub fn effort_minutes(self, v: i32) -> Self {
        self.set("effort_minutes", json!(v))
    }
    pub fn estimated_hours(self, v: f64) -> Self {
        self.set("estimated_hours", json!(v))
    }
    pub fn story_points(self, v: i32) -> Self {
        self.set("story_points", json!(v))
    }
    pub fn waiting_on(self, v: &str) -> Self {
        self.set("waiting_on", json!(v))
    }
    pub fn decision_note(self, v: &str) -> Self {
        self.set("decision_note", json!(v))
    }
    /// `None` returns the task to the backlog.
    pub fn cycle(self, id: Option<i64>) -> Self {
        self.set("cycle_id", json!(id.unwrap_or(0).to_string()))
    }
    /// `None` removes it from its milestone.
    pub fn milestone(self, id: Option<i64>) -> Self {
        self.set("milestone_id", json!(id.unwrap_or(0).to_string()))
    }
    pub fn section(self, id: Option<i64>) -> Self {
        self.set("section_id", json!(id.unwrap_or(0).to_string()))
    }

    pub fn into_value(self) -> Value {
        Value::Object(self.0)
    }
}

pub fn update_task(c: &Client, id: i64, patch: TaskPatch) -> Result<(), ApiError> {
    let path = format!("/flow/task/v2/tasks/{id}");
    let _: Value = c.send_json(
        Method::Put,
        &path,
        &[],
        rtylr_api::Body::Json(patch.into_value()),
    )?;
    Ok(())
}

pub fn set_status_id(c: &Client, task_id: i64, status_id: i64) -> Result<(), ApiError> {
    use rtylr_api::contracts::flow::status::v2 as s;
    s::StatusServiceClient(c)
        .set_task_status(&s::SetTaskStatusRequest {
            task_id: Int64(task_id),
            status_id: Int64(status_id),
        })
        .map(|_| ())
}

pub fn statuses(
    c: &Client,
    project_id: i64,
) -> Result<Vec<rtylr_api::contracts::flow::status::v2::Status>, ApiError> {
    use rtylr_api::contracts::flow::status::v2 as s;
    let mut list = s::StatusServiceClient(c)
        .list_statuses(&s::ListStatusesQuery {
            project_id: Some(Int64(project_id)),
        })?
        .statuses;
    list.sort_by_key(|s| (s.sort_order, s.id));
    Ok(list)
}

pub fn projects(
    c: &Client,
) -> Result<Vec<rtylr_api::contracts::flow::project::v2::Project>, ApiError> {
    use rtylr_api::contracts::flow::project::v2 as p;
    let q = p::ListProjectsQuery {
        page: Some(1),
        limit: Some(100),
        ..Default::default()
    };
    Ok(p::ProjectServiceClient(c).list_projects(&q)?.projects)
}

pub fn members(
    c: &Client,
    project_id: i64,
) -> Result<Vec<rtylr_api::contracts::flow::project::v2::ProjectMember>, ApiError> {
    use rtylr_api::contracts::flow::project::v2 as p;
    let q = p::ListProjectMembersQuery {
        project_id: Some(Int64(project_id)),
        page: Some(1),
        limit: Some(500),
        ..Default::default()
    };
    Ok(p::ProjectServiceClient(c).list_project_members(&q)?.members)
}

pub fn labels(c: &Client) -> Result<Vec<rtylr_api::contracts::flow::label::v2::Label>, ApiError> {
    use rtylr_api::contracts::flow::label::v2 as l;
    let q = l::ListLabelsQuery {
        page: Some(1),
        limit: Some(200),
        ..Default::default()
    };
    Ok(l::LabelServiceClient(c).list_labels(&q)?.labels)
}

pub fn cycles(
    c: &Client,
    project_id: i64,
) -> Result<Vec<rtylr_api::contracts::flow::cycle::v2::Cycle>, ApiError> {
    use rtylr_api::contracts::flow::cycle::v2 as cy;
    let q = cy::ListCyclesQuery {
        project_id: Some(Int64(project_id)),
        page: Some(1),
        limit: Some(200),
        ..Default::default()
    };
    Ok(cy::CycleServiceClient(c).list_cycles(&q)?.cycles)
}

pub fn milestones(
    c: &Client,
    project_id: Option<i64>,
) -> Result<Vec<rtylr_api::contracts::flow::milestone::v2::Milestone>, ApiError> {
    use rtylr_api::contracts::flow::milestone::v2 as m;
    let q = m::ListMilestonesQuery {
        project_id: project_id.map(Int64),
        page: Some(1),
        limit: Some(200),
        ..Default::default()
    };
    Ok(m::MilestoneServiceClient(c).list_milestones(&q)?.milestones)
}

/// Quick-create: `project_id` 0 lets the server use the caller's Inbox
/// project, as the web's quick create does.
/// Optional create fields the generated body would send as `""` are left out,
/// as the web client does.
pub fn create_task(c: &Client, body: task_api::CreateTaskRequest) -> Result<Task, ApiError> {
    let value = serde_json::to_value(&body).map_err(|e| ApiError::Encode(e.to_string()))?;
    let res: task_api::CreateTaskResponse = c.send_json(
        Method::Post,
        "/flow/task/v2/tasks",
        &[],
        rtylr_api::Body::Json(strip_empty(value)),
    )?;
    Ok(res.task)
}

pub fn new_task(project_id: i64, title: &str) -> task_api::CreateTaskRequest {
    task_api::CreateTaskRequest {
        project_id: Int64(project_id),
        title: title.to_string(),
        priority: Priority::Medium.wire().to_string(),
        ..Default::default()
    }
}

/// Drops empty strings and empty arrays from a top-level JSON object, keeping
/// required keys the server reads even when empty.
fn strip_empty(value: Value) -> Value {
    const KEEP: &[&str] = &[
        "project_id",
        "title",
        "description",
        "due_date",
        "start_date",
    ];
    match value {
        Value::Object(map) => Value::Object(
            map.into_iter()
                .filter(|(k, v)| {
                    KEEP.contains(&k.as_str())
                        || !matches!(v, Value::String(s) if s.is_empty())
                            && !matches!(v, Value::Array(a) if a.is_empty())
                })
                .collect(),
        ),
        other => other,
    }
}
