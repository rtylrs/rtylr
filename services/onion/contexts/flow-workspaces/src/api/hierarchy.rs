use super::*;
pub async fn detail<const V2: bool>(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
) -> Result<Response, Response> {
    use crate::domain::task_initials;
    use voxie_contracts::contracts::flow::task::v2::types::GetTaskDetailResponse;
    let mut checks = ContractChecks::default();
    let id = checks.positive_path_id("id", &raw)?;
    checks.finish()?;
    let c = projects::caller(&s, &u, "flow:tasks:view").await?;
    let visible = if V2 {
        s.store.task_visible(c, id).await
    } else {
        s.store.task_member(c, id).await.unwrap_or(false)
    };
    if !visible {
        return Err(denied());
    }
    let fail = || failure("Failed to get task detail");
    let (mut tasks, mut comments, mut activity) = tokio::try_join!(
        s.store.detail_tasks(c.business, c.user, id),
        s.store.task_comments(c.business, id),
        s.store.task_history(c.business, id),
    )
    .map_err(|_| fail())?;
    activity.truncate(50);
    let mut users = Vec::with_capacity(comments.len() + activity.len());
    users.extend(comments.iter().map(|v| v.user_id));
    users.extend(activity.iter().map(|v| v.user_id));
    let names = task_search::identify(&s, c.business, &mut tasks, users)
        .await
        .map_err(|_| fail())?;
    let display = |id: &i64| {
        names
            .get(id)
            .map(|(name, email)| if name.is_empty() { email } else { name })
            .cloned()
            .unwrap_or_default()
    };
    for comment in &mut comments {
        comment.actor_name = display(&comment.user_id);
        comment.actor_initials = task_initials(&comment.actor_name);
    }
    for event in &mut activity {
        event.actor_name = display(&event.user_id);
        event.actor_initials = task_initials(&event.actor_name);
    }
    if !V2 {
        use voxie_contracts::contracts::flow::task::v1::types as v1;
        let mut tasks = task_search::legacy_tasks(&s, c.business, tasks)
            .await
            .map_err(|_| fail())?
            .into_iter();
        let task = tasks.next().map(Box::new);
        let comments = comments
            .into_iter()
            .map(|a| v1::TaskComment {
                id: a.id,
                task_id: a.task_id,
                user_id: a.user_id,
                actor_name: a.actor_name,
                actor_initials: a.actor_initials,
                content: a.content,
                is_edited: a.is_edited,
                created_at: a.created_at,
                updated_at: a.updated_at,
            })
            .collect();
        let activity = activity
            .into_iter()
            .map(|a| v1::TaskActivity {
                id: a.id,
                task_id: a.task_id,
                user_id: a.user_id,
                actor_name: a.actor_name,
                actor_initials: a.actor_initials,
                action: a.action,
                old_value: a.old_value,
                new_value: a.new_value,
                created_at: a.created_at,
            })
            .collect();
        return Ok(json_response(
            StatusCode::OK,
            &v1::GetTaskDetailResponse {
                task,
                subtasks: tasks.collect(),
                comments,
                activity,
            },
        ));
    }
    crm_tasks(&s, &u, c.business, &mut tasks)
        .await
        .map_err(|_| fail())?;
    // The same rule as saving the task.
    let can_edit = u.has_app_permission(APP_FLOW, "flow:tasks:edit")
        && s.store
            .task_writer(c, id, false)
            .await
            .map_err(|_| fail())?;
    let mut tasks = tasks.into_iter();
    let task = tasks.next().map(Box::new);
    Ok(json_response(
        StatusCode::OK,
        &GetTaskDetailResponse {
            task,
            subtasks: tasks.collect(),
            comments,
            activity,
            can_edit: Some(can_edit),
        },
    ))
}
/// Adds each task's CRM task, for people who may see the lead or deal it names.
pub(super) async fn crm_tasks(
    s: &Workspaces,
    u: &AuthUser,
    b: i64,
    tasks: &mut [voxie_contracts::contracts::flow::task::v2::types::FlowTask],
) -> sqlx::Result<()> {
    if !u.has_app_permission(APP_CRM, "crm:customers:view") {
        return Ok(());
    }
    let ids: Vec<_> = tasks.iter().map(|t| t.id).collect();
    let mut linked = s.store.crm_tasks(b, &ids).await?;
    for task in tasks {
        task.crm_task = linked.remove(&task.id).map(Box::new);
    }
    Ok(())
}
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
            .store
            .contact(c.business, user)
            .await
            .map_err(|_| fail())?
            .unwrap_or_default();
        task.assignee_initials = crate::domain::task_initials(&name);
        task.assignee_name = name;
    }
    // The move returns the base task with the caller's pin, without page memberships.
    task.blocked = false;
    task.blocker_count = 0;
    crate::infrastructure::Store::without_memberships(&mut task);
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
