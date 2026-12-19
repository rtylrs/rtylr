use super::*;
pub async fn business_list(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    use crate::domain::task_query::{Query, INVALID};
    let q = raw.as_deref();
    let page = page(q)?;
    let text = |key| first_query_value(q, key).unwrap_or_default();
    let bad = |message: &str| onekit_error_response(StatusCode::BAD_REQUEST, message);
    let flag = |key| match first_query_value(q, key).as_deref() {
        None => Ok(None),
        Some("true") => Ok(Some(true)),
        Some("false") => Ok(Some(false)),
        _ => Err(bad(&format!(
            "invalid query parameter {key}: must be true or false"
        ))),
    };
    let filter = v2::ListTasksRequest {
        project_id: optional(q, "project_id")?,
        assignee_id: optional(q, "assignee_id")?.filter(|v| *v != 0),
        status: text("status"),
        priority: text("priority"),
        blocked: flag("blocked")?,
        epic_id: optional(q, "epic_id")?.filter(|v| *v != 0),
        no_epic: flag("no_epic")?.unwrap_or(false),
        sort_dir: text("sort_dir"),
        ..Default::default()
    };
    let c = projects::caller(&s, &u, "flow:tasks:view").await?;
    let mut query =
        Query::parse(&text("task_type"), &text("field_filter"), &text("sort_by")).map_err(bad)?;
    let project = filter.project_id.unwrap_or_default();
    let all = if project == 0 {
        false
    } else if let Ok(board) = s.store.project(c.business, project).await {
        s.store.project_visible(c, &board).await.unwrap_or(false)
    } else {
        false
    };
    let fail = || failure("Failed to list tasks");
    if query.sort.is_some() || !query.clauses.is_empty() {
        if project == 0 {
            return Err(bad(INVALID));
        }
        if !all && !c.admin {
            return Err(denied());
        }
        let fields = s.store.fields(c, project).await.map_err(|_| fail())?;
        query.resolve(&fields).map_err(bad)?;
    }
    let (mut tasks, total) = s
        .store
        .business_tasks(c, all, &filter, &query, &page)
        .await
        .map_err(|_| fail())?;
    identify(&s, c.business, &mut tasks, [])
        .await
        .map_err(|_| fail())?;
    let pagination = Some(Box::new(page.response(total, tasks.len())));
    Ok(json_response(
        StatusCode::OK,
        &v2::ListTasksResponse { tasks, pagination },
    ))
}
pub async fn list(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    let q = raw.as_deref();
    let page = page(q)?;
    let text = |key| first_query_value(q, key).unwrap_or_default();
    let filter = v1::ListTasksRequest {
        project_id: optional(q, "project_id")?,
        assignee_id: optional(q, "assignee_id")?,
        status: text("status"),
        priority: text("priority"),
        ..Default::default()
    };
    let c = projects::caller(&s, &u, "flow:tasks:view").await?;
    let raw = text("workspace_id");
    let workspace = if raw.is_empty() {
        0
    } else {
        views::workspace(&s, c.business, c.user, &raw)
            .await
            .map_err(|_| onekit_error_response(StatusCode::BAD_REQUEST, "Invalid workspace_id"))?
    };
    let project = filter.project_id.unwrap_or_default();
    if project != 0
        && !s
            .store
            .legacy_project_member(c, project)
            .await
            .unwrap_or(false)
    {
        return Err(denied());
    }
    let fail = || failure("Failed to list tasks");
    let (ids, total) = s
        .store
        .legacy_task_ids(c.business, workspace, &filter, &page)
        .await
        .map_err(|_| fail())?;
    let mut tasks = s
        .store
        .task_page(c.business, c.user, &ids)
        .await
        .map_err(|_| fail())?;
    identify(&s, c.business, &mut tasks, [])
        .await
        .map_err(|_| fail())?;
    let tasks = legacy_tasks(&s, c.business, tasks)
        .await
        .map_err(|_| fail())?;
    let pagination = Some(Box::new(page.response(total, tasks.len())));
    Ok(json_response(
        StatusCode::OK,
        &v1::ListTasksResponse { tasks, pagination },
    ))
}
pub(super) async fn identify(
    s: &Workspaces,
    b: i64,
    tasks: &mut [v2::FlowTask],
    extra: impl IntoIterator<Item = i64>,
) -> Result<std::collections::HashMap<i64, (String, String)>, String> {
    let users = tasks
        .iter()
        .filter_map(|t| t.assignee_id)
        .chain(extra)
        .filter(|u| *u > 0)
        .collect::<std::collections::BTreeSet<_>>();
    let mut names = std::collections::HashMap::new();
    for user in users {
        names.insert(
            user,
            s.identity
                .member_contact(b, user)
                .await?
                .unwrap_or_default(),
        );
    }
    for task in tasks {
        if let Some((name, _)) = task.assignee_id.and_then(|id| names.get(&id)) {
            task.assignee_name.clone_from(name);
            task.assignee_initials = crate::domain::task_initials(name);
        }
    }
    Ok(names)
}
pub(super) async fn legacy_tasks(
    s: &Workspaces,
    b: i64,
    tasks: Vec<v2::FlowTask>,
) -> sqlx::Result<Vec<v1::Task>> {
    let ids = tasks.iter().map(|t| t.id).collect::<Vec<_>>();
    let workspaces = s.store.task_workspaces(b, &ids).await?;
    Ok(tasks
        .into_iter()
        .map(|t| {
            let workspace = workspaces.get(&t.id).copied().unwrap_or_default();
            legacy(t, workspace)
        })
        .collect())
}
use crate::domain::Caller;
use voxie_contracts::contracts::flow::task::{v1::types as v1, v2::types as v2};
pub async fn search<const V2: bool>(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    let q = raw.as_deref();
    let page = page(q)?;
    let workspace = first_query_value(q, "workspace_id").unwrap_or_default();
    if !V2 {
        let mut checks = ContractChecks::default();
        checks.required("workspace_id", &workspace);
        checks.finish()?;
    }
    let c = Caller::for_user(business(&s, &u).await?, &u);
    let workspace = if V2 {
        None
    } else {
        if workspace.trim().is_empty() {
            return Err(onekit_error_response(
                StatusCode::BAD_REQUEST,
                "Invalid workspace_id",
            ));
        }
        Some(
            views::workspace(&s, c.business, c.user, &workspace)
                .await
                .map_err(|_| {
                    onekit_error_response(StatusCode::BAD_REQUEST, "Invalid workspace_id")
                })?,
        )
    };
    let term = first_query_value(q, "q").unwrap_or_default();
    let (tasks, total) = s
        .store
        .search_tasks(c, workspace, &term, &page)
        .await
        .map_err(|_| failure("Failed to search tasks"))?;
    let pagination = Some(Box::new(page.response(total, tasks.len())));
    Ok(if let Some(workspace_id) = workspace {
        let tasks = tasks.into_iter().map(|t| legacy(t, workspace_id)).collect();
        json_response(
            StatusCode::OK,
            &v1::SearchTasksResponse { tasks, pagination },
        )
    } else {
        json_response(
            StatusCode::OK,
            &v2::SearchTasksResponse { tasks, pagination },
        )
    })
}
pub(super) fn legacy(t: v2::FlowTask, workspace_id: i64) -> v1::Task {
    v1::Task {
        id: t.id,
        project_id: t.project_id,
        workspace_id,
        owner_id: t.owner_id,
        parent_task_id: t.parent_task_id,
        title: t.title,
        description: t.description,
        status: t.status,
        priority: t.priority,
        assignee_id: t.assignee_id,
        reporter_id: t.reporter_id,
        due_date: t.due_date.map(|date| format!("{date}T00:00:00Z")),
        start_date: t.start_date.map(|date| format!("{date}T00:00:00Z")),
        completed_at: t.completed_at,
        estimated_hours: t.estimated_hours,
        actual_hours: t.actual_hours,
        sort_order: t.sort_order,
        labels: t.labels,
        created_at: t.created_at,
        updated_at: t.updated_at,
        identifier: t.identifier,
        section_id: t.section_id,
        archived: t.archived,
        project_name: t.project_name,
        project_color: t.project_color,
        assignee_name: t.assignee_name,
        assignee_initials: t.assignee_initials,
        subtask_count: t.subtask_count,
        dependencies: t.dependencies,
        ..Default::default()
    }
}
