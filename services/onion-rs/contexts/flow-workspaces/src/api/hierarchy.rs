use super::*;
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
