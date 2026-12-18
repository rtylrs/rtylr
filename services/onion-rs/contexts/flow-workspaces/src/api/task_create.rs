use super::*;
pub async fn duplicate(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
    req: Request,
) -> Result<Response, Response> {
    let f: v2::DuplicateTaskRequest = contract_body(req).await?;
    let mut checks = ContractChecks::default();
    let id = checks.positive_path_id("id", &raw)?;
    checks.length("title", f.title.as_deref(), 0, 500);
    checks.finish()?;
    let c = caller(&s, &u, None).await?;
    if !s.store.task_writer(c, id, false).await.unwrap_or(false) {
        return Err(denied());
    }
    let task = s
        .duplicate_task(
            c,
            id,
            f.title.unwrap_or_default().trim(),
            u.has_app_permission(APP_FLOW, "flow:tasks:assign"),
        )
        .await
        .map_err(|e| match e {
            Error::Denied => denied(),
            _ => error(e, "Internal server error"),
        })?;
    s.task_event(c, task.project_id, task.id, "task.created")
        .await;
    s.backplane
        .publish_as(
            &format!("business:{}", c.business),
            "business.task_created",
            task.id,
            c.user,
        )
        .await;
    Ok(json_response(
        StatusCode::OK,
        &v2::DuplicateTaskResponse {
            task: Some(Box::new(task)),
        },
    ))
}
pub async fn import(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    let mut raw: serde_json::Value = contract_body(req).await?;
    if raw.is_null() {
        raw = serde_json::json!({})
    }
    let missing = raw.get("rows").is_none_or(|v| v.is_null());
    if missing && raw.is_object() {
        raw["rows"] = serde_json::json!([])
    }
    let f: v2::ImportTasksRequest =
        serde_json::from_value(raw).map_err(|_| bad("invalid request body"))?;
    let mut checks = ContractChecks::default();
    let p = f.project_id;
    checks.required_positive("project_id", Some(p));
    if missing {
        checks.required("rows", "")
    }
    checks.max_items("rows", f.rows.len(), 500);
    for r in &f.rows {
        let mut fields = ContractChecks::default();
        fields.required("title", &r.title);
        fields.length("title", Some(&r.title), 0, 500);
        fields.length("description", r.description.as_deref(), 0, 20000);
        if let Some(n) = r.effort_minutes {
            fields.required_nonnegative("effort_minutes", Some(n.into()))
        }
        fields.max_items("subtasks", r.subtasks.len(), 50);
        checks.nested("rows", fields);
    }
    checks.finish()?;
    let c = caller(&s, &u, None).await?;
    if !s.store.project_writer(c, p, false).await.unwrap_or(false) {
        return Err(denied());
    }
    s.check_import(c, p)
        .await
        .map_err(|e| error(e, "This project cannot take imported tasks"))?;
    let mut errors = vec![];
    let mut rows = vec![];
    for (index, r) in f.rows.into_iter().enumerate() {
        let title = r.title.trim().to_owned();
        let raw = r.priority.unwrap_or_default();
        let priority = raw.trim().to_lowercase();
        let due_date = r.due_date.unwrap_or_default().trim().to_owned();
        let problem = if title.is_empty() {
            Some("Title is empty".into())
        } else if !matches!(
            priority.as_str(),
            "" | "none" | "low" | "medium" | "high" | "urgent"
        ) {
            Some(format!(
                "Priority {raw:?} is not none, low, medium, high or urgent"
            ))
        } else if task_date(&due_date).is_err() {
            Some("Due date must be YYYY-MM-DD".into())
        } else if let Some(section) = r.section_id {
            (s.store.status_project(c.business, section).await.ok() != Some(p))
                .then(|| "Section is not a status of this project".into())
        } else {
            None
        };
        let problem = problem.or_else(|| {
            (r.assignee_id.is_some_and(|id| id != c.user)
                && !u.has_app_permission(APP_FLOW, "flow:tasks:assign"))
            .then(|| "You cannot assign tasks to other people".into())
        });
        if let Some(message) = problem {
            errors.push(v2::ImportRowError {
                row: index as i32 + 1,
                message,
            });
            continue;
        }
        let input = v2::CreateTaskRequest {
            project_id: p,
            title,
            description: r.description.unwrap_or_default(),
            assignee_id: r.assignee_id,
            section_id: r.section_id,
            priority,
            due_date,
            effort_minutes: r.effort_minutes.filter(|n| *n > 0),
            ..Default::default()
        };
        let subs = r
            .subtasks
            .into_iter()
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .collect();
        rows.push((input, subs));
    }
    let task_ids = if errors.is_empty() {
        s.import_rows(c, rows).await.map_err(|n| {
            failure(&format!(
                "Import stopped after {n} tasks; the rest were not created"
            ))
        })?
    } else {
        vec![]
    };
    Ok(json_response(
        StatusCode::OK,
        &v2::ImportTasksResponse {
            created: task_ids.len() as i32,
            task_ids,
            errors,
        },
    ))
}
pub async fn create(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    let f: v2::CreateTaskRequest = contract_body(req).await?;
    let mut checks = ContractChecks::default();
    checks.required("title", &f.title);
    if f.section_id.is_some() {
        checks.required_positive("section_id", f.section_id)
    }
    if let Some(n) = f.effort_minutes {
        checks.required_nonnegative("effort_minutes", Some(n.into()))
    }
    if let Some(n) = f.story_points {
        checks.required_nonnegative("story_points", Some(n.into()))
    }
    if f.milestone_id.is_some() {
        checks.required_positive("milestone_id", f.milestone_id)
    }
    for input in &f.field_values {
        let mut item = ContractChecks::default();
        item.required_positive("field_id", input.field_id);
        checks.nested("field_values", item);
    }
    if f.cycle_id.is_some() {
        checks.required_positive("cycle_id", f.cycle_id)
    }
    checks.finish()?;
    let c = caller(&s, &u, f.assignee_id).await?;
    let p = f.project_id;
    if p != 0 && !s.store.project_writer(c, p, false).await.unwrap_or(false) {
        return Err(denied());
    }
    if let Some(id) = f.section_id {
        if p == 0
            || s.store
                .status_project(c.business, id)
                .await
                .unwrap_or_default()
                != p
        {
            return Err(bad("Column must belong to the selected project"));
        }
    }
    if let Some(n) = f.story_points.filter(|n| *n != 0) {
        let scale = if p == 0 {
            String::new()
        } else {
            s.store
                .project(c.business, p)
                .await
                .map_err(|_| failure("Internal server error"))?
                .points_scale
        };
        if !crate::domain::hierarchy::story_points(&scale, n) {
            return Err(bad(
                "story_points must be a value on the project's points scale",
            ));
        }
    }
    if let Some(id) = f.milestone_id {
        if p == 0
            || s.store
                .milestone_project(c.business, id)
                .await
                .map_err(|_| failure("Failed to create task"))?
                != p
        {
            return Err(bad("Milestone must belong to the selected project"));
        }
    }
    if let Some(id) = f.cycle_id {
        let cycle = s
            .store
            .cycle_scope(c.business, id)
            .await
            .map_err(|_| failure("Failed to load cycle"))?;
        match cycle {
            Some((Some(project), done)) if p != 0 && project == p => {
                if done {
                    return Err(bad("The cycle is completed"));
                }
            }
            _ => return Err(bad("Cycle must belong to the task project")),
        }
    }
    dates(&f)?;
    if !f.status.is_empty() && !crate::domain::hierarchy::valid_status(&f.status) {
        return Err(bad("Invalid status"));
    }
    let (milestone, cycle, points) = (f.milestone_id, f.cycle_id, f.story_points);
    let mut task = s
        .create_task(c, 0, f)
        .await
        .map_err(|e| error(e, "Failed to create task"))?;
    s.store
        .attach_new_task(c.business, &mut task, milestone, cycle, points)
        .await;
    s.task_event(c, task.project_id, task.id, "task.created")
        .await;
    s.backplane
        .publish_as(
            &format!("business:{}", c.business),
            "business.task_created",
            task.id,
            c.user,
        )
        .await;
    Ok(json_response(
        StatusCode::OK,
        &v2::CreateTaskResponse {
            task: Some(Box::new(task)),
        },
    ))
}
use crate::domain::{fields::Error, hierarchy::task_date, Caller};
use voxie_contracts::contracts::flow::task::{v1::types as v1, v2::types as v2};
fn bad(msg: &str) -> Response {
    onekit_error_response(StatusCode::BAD_REQUEST, msg)
}
fn error(e: Error, msg: &str) -> Response {
    match e {
        Error::Missing => onekit_error_response(StatusCode::NOT_FOUND, "parent task not found"),
        Error::Invalid(s) => bad(&s),
        Error::Conflict(s) => onekit_error_response(StatusCode::CONFLICT, s),
        _ => failure(msg),
    }
}
async fn caller(s: &Workspaces, u: &AuthUser, user: Option<i64>) -> Result<Caller, Response> {
    let c = projects::caller(s, u, "flow:tasks:create").await?;
    if user.is_some_and(|v| v != c.user) && !u.has_app_permission(APP_FLOW, "flow:tasks:assign") {
        return Err(denied());
    }
    Ok(c)
}
fn dates(f: &v2::CreateTaskRequest) -> Result<(), Response> {
    task_date(&f.due_date).map_err(|_| bad("Invalid due_date"))?;
    task_date(&f.start_date).map_err(|_| bad("Invalid start_date"))?;
    Ok(())
}
fn required(checks: &mut ContractChecks, f: &v2::CreateTaskRequest) {
    checks.required("title", &f.title);
    checks.required("description", &f.description);
    checks.required("priority", &f.priority);
    checks.required("due_date", &f.due_date);
    checks.required("start_date", &f.start_date);
}
pub async fn subtask<const V2: bool>(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    let mut checks = ContractChecks::default();
    let (mut f, workspace) = if V2 {
        let r: v2::CreateSubtaskRequest = contract_body(req).await?;
        checks.required_positive("parent_task_id", r.parent_task_id);
        checks.required("title", &r.title);
        (
            v2::CreateTaskRequest {
                parent_task_id: r.parent_task_id,
                title: r.title,
                description: r.description,
                priority: r.priority,
                assignee_id: r.assignee_id,
                due_date: r.due_date,
                start_date: r.start_date,
                estimated_hours: r.estimated_hours,
                ..Default::default()
            },
            None,
        )
    } else {
        let r: v1::CreateSubtaskRequest = contract_body(req).await?;
        checks.required_positive("parent_task_id", r.parent_task_id);
        checks.required_positive("project_id", r.project_id);
        checks.required_positive("workspace_id", r.workspace_id);
        let f = v2::CreateTaskRequest {
            project_id: r.project_id.unwrap_or_default(),
            parent_task_id: r.parent_task_id,
            title: r.title,
            description: r.description,
            priority: r.priority,
            assignee_id: r.assignee_id,
            due_date: r.due_date,
            start_date: r.start_date,
            estimated_hours: r.estimated_hours,
            ..Default::default()
        };
        required(&mut checks, &f);
        (f, r.workspace_id)
    };
    checks.finish()?;
    let c = caller(&s, &u, f.assignee_id).await?;
    let parent = f.parent_task_id.unwrap_or_default();
    if !s.store.task_writer(c, parent, false).await.unwrap_or(false) {
        return Err(denied());
    }
    let (p, w) = s
        .store
        .parent_scope(c.business, parent)
        .await
        .map_err(|_| onekit_error_response(StatusCode::NOT_FOUND, "Parent task not found"))?;
    if f.project_id != 0 && f.project_id != p {
        return Err(bad("project_id must match the parent task"));
    }
    if workspace.is_some_and(|v| v != w) {
        return Err(bad("workspace_id must match the parent task"));
    }
    f.project_id = p;
    dates(&f)?;
    let task = s
        .create_task(c, w, f)
        .await
        .map_err(|e| error(e, "Failed to create subtask"))?;
    Ok(json_response(
        StatusCode::OK,
        &v2::CreateSubtaskResponse {
            task_id: task.id,
            message: "Subtask created successfully".into(),
        },
    ))
}
pub async fn legacy(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    let r: v1::CreateTaskRequest = contract_body(req).await?;
    let mut checks = ContractChecks::default();
    checks.required_positive("project_id", r.project_id);
    checks.required_positive("workspace_id", r.workspace_id);
    let f = v2::CreateTaskRequest {
        project_id: r.project_id.unwrap_or_default(),
        parent_task_id: r.parent_task_id,
        title: r.title,
        description: r.description,
        priority: r.priority,
        assignee_id: r.assignee_id,
        due_date: r.due_date,
        start_date: r.start_date,
        estimated_hours: r.estimated_hours,
        labels: r.labels,
        ..Default::default()
    };
    required(&mut checks, &f);
    checks.nonempty_list("labels", f.labels.is_empty());
    checks.finish()?;
    let c = caller(&s, &u, f.assignee_id).await?;
    let w = views::workspace(
        &s,
        c.business,
        c.user,
        &r.workspace_id.unwrap_or_default().to_string(),
    )
    .await
    .map_err(|_| bad("Invalid workspace_id"))?;
    if !s
        .store
        .project_writer(c, f.project_id, false)
        .await
        .unwrap_or(false)
    {
        return Err(denied());
    }
    dates(&f)?;
    let task = s
        .create_task(c, w, f)
        .await
        .map_err(|e| error(e, "Failed to create task"))?;
    s.task_event(c, task.project_id, task.id, "task.created")
        .await;
    Ok(json_response(
        StatusCode::OK,
        &v1::CreateTaskResponse {
            task: Some(Box::new(task_search::legacy(task, w))),
        },
    ))
}
