use super::*;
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
