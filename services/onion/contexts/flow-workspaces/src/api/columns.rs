use super::*;
pub async fn move_task<const V2: bool>(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    let (task, target, order) = if V2 {
        let f: v2::MoveTaskToColumnRequest = contract_body(req).await?;
        (f.task_id, f.column_id, f.ordered_task_ids)
    } else {
        let f: v1::MoveTaskToColumnRequest = contract_body(req).await?;
        (f.task_id, f.column_id, vec![])
    };
    let mut checks = ContractChecks::default();
    checks.required_positive("task_id", task);
    checks.finish()?;
    let id = task.unwrap_or_default();
    let c = Caller::for_user(business(&s, &u).await?, &u);
    let (status, changed, closed) = s
        .store
        .move_card(c, id, target, &order)
        .await
        .map_err(|e| error(false, e, "Failed to move task"))?;
    if closed {
        s.unblocked(c, vec![id]).await
    }
    if changed {
        s.status_changed(c, id, &status).await
    }
    s.backplane
        .publish_as(&format!("task:{id}"), "task.updated", id, c.user)
        .await;
    if let Ok(t) = s.store.task_notice(c.business, id).await {
        if t.assignee > 0 {
            s.backplane
                .invalidate(&[format!("cache:user:{}:*", t.assignee)])
                .await
        }
        if target != 0 {
            s.backplane
                .publish_as(
                    &format!("project:{}", t.project),
                    "task.updated",
                    id,
                    c.user,
                )
                .await;
        }
    }
    Ok(json_response(
        StatusCode::OK,
        &v2::MoveTaskToColumnResponse {
            message: "Task moved".into(),
        },
    ))
}
use crate::domain::{statuses::Error, Caller};
use voxie_contracts::contracts::flow::project::{v1::types as v1, v2::types as v2};
fn modern(v: v1::ProjectColumn) -> v2::ProjectColumn {
    v2::ProjectColumn {
        id: v.id,
        project_id: v.project_id,
        name: v.name,
        color: v.color,
        sort_order: v.sort_order,
        created_at: v.created_at,
        updated_at: v.updated_at,
    }
}
fn error(v2: bool, e: Error, msg: &str) -> Response {
    if v2 || matches!(e, Error::Denied | Error::Invalid(_)) {
        statuses::error(e, msg)
    } else {
        failure(msg)
    }
}
async fn publish(s: &Workspaces, c: Caller, v2: bool, p: i64, id: i64, event: &str) {
    s.backplane
        .publish_as(&format!("project:{p}"), event, id, c.user)
        .await;
    if v2 {
        s.backplane
            .publish_as(&format!("business:{}", c.business), event, p, c.user)
            .await;
    }
}
pub async fn list<const V2: bool>(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    let q = q.as_deref();
    let p = optional(q, "project_id")?;
    let page = page(q)?;
    let mut checks = ContractChecks::default();
    checks.required_positive("project_id", p);
    checks.finish()?;
    let c = projects::caller(&s, &u, "flow:projects:view").await?;
    let (columns, total) = s
        .store
        .columns(c, p.unwrap_or_default(), page.limit, page.offset())
        .await
        .map_err(|e| error(false, e, "Failed to list columns"))?;
    let pagination = Some(Box::new(page.response(total, columns.len())));
    Ok(if V2 {
        json_response(
            StatusCode::OK,
            &v2::ListProjectColumnsResponse {
                columns: columns.into_iter().map(modern).collect(),
                pagination,
            },
        )
    } else {
        json_response(
            StatusCode::OK,
            &v1::ListProjectColumnsResponse {
                columns,
                pagination,
            },
        )
    })
}
pub async fn create<const V2: bool>(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    let (p, workspace_id, name, color, sort_order) = if V2 {
        let f: v2::CreateProjectColumnRequest = contract_body(req).await?;
        (f.project_id, 0, f.name, f.color, f.sort_order)
    } else {
        let f: v1::CreateProjectColumnRequest = contract_body(req).await?;
        (f.project_id, f.workspace_id, f.name, f.color, f.sort_order)
    };
    let mut checks = ContractChecks::default();
    checks.required_positive("project_id", p);
    checks.required("name", &name);
    color_fits(&mut checks, &color);
    checks.finish()?;
    let c = projects::caller(&s, &u, "flow:projects:edit").await?;
    let col = s
        .store
        .create_column(
            c,
            v1::ProjectColumn {
                project_id: p.unwrap_or_default(),
                workspace_id,
                name,
                color,
                sort_order,
                ..Default::default()
            },
            !V2,
        )
        .await
        .map_err(|e| error(V2, e, "Failed to create column"))?;
    publish(&s, c, V2, col.project_id, col.id, "column.created").await;
    Ok(if V2 {
        json_response(
            StatusCode::OK,
            &v2::CreateProjectColumnResponse {
                column: Some(Box::new(modern(col))),
            },
        )
    } else {
        json_response(
            StatusCode::OK,
            &v1::CreateProjectColumnResponse {
                column: Some(Box::new(col)),
            },
        )
    })
}
pub async fn update<const V2: bool>(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
    req: Request,
) -> Result<Response, Response> {
    let f: v2::UpdateProjectColumnRequest = contract_body(req).await?;
    let mut checks = ContractChecks::default();
    let id = checks.positive_path_id("id", &raw)?;
    checks.required("name", &f.name);
    color_fits(&mut checks, &f.color);
    checks.finish()?;
    let c = projects::caller(&s, &u, "flow:projects:edit").await?;
    let p = s
        .store
        .update_column(c, id, &f.name, &f.color, f.sort_order)
        .await
        .map_err(|e| error(V2, e, "Failed to update column"))?;
    publish(&s, c, V2, p, id, "column.updated").await;
    Ok(json_response(
        StatusCode::OK,
        &v2::UpdateProjectColumnResponse {
            message: "Column updated".into(),
        },
    ))
}
pub async fn delete<const V2: bool>(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
) -> Result<Response, Response> {
    let mut checks = ContractChecks::default();
    let id = checks.positive_path_id("id", &raw)?;
    checks.finish()?;
    let c = projects::caller(&s, &u, "flow:projects:edit").await?;
    let p = s
        .store
        .delete_column(c, id)
        .await
        .map_err(|e| error(V2, e, "Failed to delete column"))?;
    publish(&s, c, V2, p, id, "column.deleted").await;
    Ok(json_response(
        StatusCode::OK,
        &v2::DeleteProjectColumnResponse {
            message: "Column deleted".into(),
        },
    ))
}
