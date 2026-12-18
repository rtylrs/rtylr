use super::*;
pub async fn parent(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
    req: Request,
) -> Result<Response, Response> {
    use crate::domain::statuses::Error;
    use voxie_contracts::contracts::flow::task::v2::types::{
        SetTaskParentBody, SetTaskParentResponse,
    };
    let mut checks = ContractChecks::default();
    let id = checks.positive_path_id("id", &raw)?;
    let body: SetTaskParentBody = contract_body(req).await?;
    checks.finish()?;
    let c = projects::caller(&s, &u, "flow:tasks:edit").await?;
    if !s.store.task_writer(c, id, false).await.unwrap_or(false) {
        return Err(denied());
    }
    let result = s.store.move_under(c.business, id, body.parent_id).await;
    s.invalidate(c.business).await;
    result.map_err(|e| match e {
        Error::Missing => onekit_error_response(StatusCode::NOT_FOUND, "parent task not found"),
        _ => statuses::error(e, "Failed to move task"),
    })?;
    let fail = || failure("Failed to move task");
    let mut task = s
        .store
        .task_page(c.business, c.user, &[id])
        .await
        .map_err(|_| fail())?
        .pop()
        .ok_or_else(fail)?;
    if let Some(user) = task.assignee_id {
        s.backplane
            .invalidate(&[format!("cache:user:{user}:*")])
            .await;
        let (name, _) = s
            .identity
            .member_contact(c.business, user)
            .await
            .map_err(|_| fail())?
            .unwrap_or_default();
        task.assignee_initials = crate::domain::task_initials(&name);
        task.assignee_name = name;
    }
    // The move returns the base task with the caller's pin, without page memberships.
    task.blocked = false;
    task.blocker_count = 0;
    task.cycle_id = None;
    task.cycle_name.clear();
    task.plan_rank = None;
    task.story_points = None;
    task.milestone_id = None;
    task.pr_checks_state = None;
    task.released_version = None;
    task.released_as_version = None;
    task.released_at = None;
    s.task_event(c, task.project_id, id, "task.updated").await;
    Ok(json_response(
        StatusCode::OK,
        &SetTaskParentResponse {
            task: Some(Box::new(task)),
        },
    ))
}
pub async fn delete<const V2: bool>(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
) -> Result<Response, Response> {
    use voxie_contracts::contracts::flow::task::{v1, v2};
    let mut checks = ContractChecks::default();
    let id = checks.positive_path_id("id", &raw)?;
    checks.finish()?;
    let c = projects::caller(&s, &u, "flow:tasks:edit").await?;
    if !s.store.task_writer(c, id, true).await.unwrap_or(false) {
        return Err(denied());
    }
    let notice = s.store.task_notice(c.business, id).await.ok();
    let result = s.store.delete_task(c.business, id).await;
    s.invalidate(c.business).await;
    if let Some(t) = &notice {
        if t.assignee > 0 {
            s.backplane
                .invalidate(&[format!("cache:user:{}:*", t.assignee)])
                .await
        }
    }
    let detached_children = result.map_err(|_| failure("Failed to delete task"))?;
    s.task_event(c, notice.map_or(0, |t| t.project), id, "task.deleted")
        .await;
    let message = "Task deleted successfully".into();
    Ok(if V2 {
        json_response(
            StatusCode::OK,
            &v2::types::DeleteTaskResponse {
                message,
                detached_children,
            },
        )
    } else {
        json_response(StatusCode::OK, &v1::types::DeleteTaskResponse { message })
    })
}
pub async fn subtasks<const V2: bool>(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    let page = page(q.as_deref())?;
    let (c, id) = activity::readable::<V2>(&s, &u, &raw).await?;
    let (subtasks, total) = s
        .store
        .subtasks(c.business, id, &page)
        .await
        .map_err(|_| failure("Failed to get subtasks"))?;
    let pagination = Some(Box::new(page.response(total, subtasks.len())));
    Ok(json_response(
        StatusCode::OK,
        &voxie_contracts::contracts::flow::task::v2::types::GetSubtasksResponse {
            subtasks,
            pagination,
        },
    ))
}
use voxie_contracts::contracts::flow::task::v2::types::ListEpicRollupsResponse;
pub async fn rollups(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    let (b, p) = task_templates::viewer(&s, &u, q.as_deref()).await?;
    let epics = s
        .store
        .epic_rollups(b, p)
        .await
        .map_err(|_| failure("Failed to list epics"))?;
    Ok(json_response(
        StatusCode::OK,
        &ListEpicRollupsResponse { epics },
    ))
}
