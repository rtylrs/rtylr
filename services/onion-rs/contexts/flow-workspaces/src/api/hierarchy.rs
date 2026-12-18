use super::*;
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
