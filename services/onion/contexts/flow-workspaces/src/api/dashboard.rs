use super::*;
pub async fn assigned_v2(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    let page = page(q.as_deref())?;
    let c = projects::caller(&s, &u, "flow:tasks:view").await?;
    let fail = || failure("Failed to get my tasks");
    let (ids, total) = s
        .store
        .assigned_ids(c.business, c.user, &page)
        .await
        .map_err(|_| fail())?;
    let mut tasks = s
        .store
        .task_page(c.business, c.user, &ids)
        .await
        .map_err(|_| fail())?;
    if !tasks.is_empty() {
        let (name, _) = s
            .store
            .contact(c.business, c.user)
            .await
            .map_err(|_| fail())?
            .unwrap_or_default();
        let initials = crate::domain::task_initials(&name);
        for task in &mut tasks {
            task.assignee_name.clone_from(&name);
            task.assignee_initials.clone_from(&initials);
        }
    }
    hierarchy::crm_tasks(&s, &u, c.business, &mut tasks)
        .await
        .map_err(|_| fail())?;
    let pagination = Some(Box::new(page.response(total, tasks.len())));
    Ok(json_response(
        StatusCode::OK,
        &voxie_contracts::contracts::flow::task::v2::types::GetMyTasksResponse {
            tasks,
            pagination,
        },
    ))
}
use voxie_contracts::contracts::flow::task::v1::types::{GetMyTasksResponse, Task};
pub async fn assigned(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    let page = page(q.as_deref())?;
    if !u.has_app_permission(APP_FLOW, "flow:tasks:view") || !u.has_any_app_scope(APP_FLOW) {
        return Err(denied());
    }
    let b = business(&s, &u).await?;
    let (mut tasks, total) = s
        .store
        .assigned_tasks(b, u.user_id, None, page.limit.into(), page.offset())
        .await
        .map_err(|_| failure("Failed to get my tasks"))?;
    identify(&s, b, u.user_id, &mut tasks)
        .await
        .map_err(|_| failure("Failed to get my tasks"))?;
    let pagination = Some(Box::new(page.response(total, tasks.len())));
    Ok(json_response(
        StatusCode::OK,
        &GetMyTasksResponse { tasks, pagination },
    ))
}
async fn identify(s: &Workspaces, b: i64, user: i64, tasks: &mut [Task]) -> sqlx::Result<()> {
    if tasks.is_empty() {
        return Ok(());
    }
    let (name, _) = s.store.contact(b, user).await?.unwrap_or_default();
    let initials = crate::domain::task_initials(&name);
    for t in tasks {
        t.assignee_name.clone_from(&name);
        t.assignee_initials.clone_from(&initials);
    }
    Ok(())
}
use voxie_contracts::contracts::flow::dashboard::v2::types::{
    DashboardTask, GetFlowDashboardResponse,
};
pub async fn get_dashboard<const V2: bool>(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    let w = if V2 {
        None
    } else {
        let id = optional(q.as_deref(), "workspace_id")?;
        let mut checks = ContractChecks::default();
        checks.required_positive("workspace_id", id);
        checks.finish()?;
        id
    };
    let b = business(&s, &u).await?;
    if let Some(id) = w {
        views::workspace(&s, b, u.user_id, &id.to_string())
            .await
            .map_err(|_| onekit_error_response(StatusCode::BAD_REQUEST, "Invalid workspace_id"))?;
    }
    let mut stats = s
        .store
        .dashboard(b, u.user_id, w)
        .await
        .map_err(|_| failure("Failed to get dashboard"))?;
    identify(&s, b, u.user_id, &mut stats.my_tasks)
        .await
        .map_err(|_| failure("Failed to get dashboard"))?;
    if !V2 {
        return Ok(json_response(StatusCode::OK, &stats));
    }
    let my_tasks = stats
        .my_tasks
        .into_iter()
        .map(|t| DashboardTask {
            id: t.id,
            title: t.title,
            status: t.status,
            priority: t.priority,
            due_date: t.due_date.map(|s| s.chars().take(10).collect()),
            project_name: t.project_name,
            project_color: t.project_color,
            assignee_name: t.assignee_name,
            assignee_initials: t.assignee_initials,
        })
        .collect();
    Ok(json_response(
        StatusCode::OK,
        &GetFlowDashboardResponse {
            open_tasks: stats.open_tasks,
            in_progress_tasks: stats.in_progress_tasks,
            completed_this_week: stats.completed_this_week,
            overdue_tasks: stats.overdue_tasks,
            my_tasks,
        },
    ))
}
