use super::*;
use voxie_contracts::contracts::flow::task::v2::types::{
    ListTaskTemplatesResponse, SetTaskTemplateRequest, SetTaskTemplateResponse,
};
pub(super) async fn viewer(
    s: &Workspaces,
    u: &AuthUser,
    q: Option<&str>,
) -> Result<(i64, i64), Response> {
    let p = optional(q, "project_id")?;
    let mut checks = ContractChecks::default();
    checks.required_positive("project_id", p);
    checks.finish()?;
    let p = p.unwrap_or_default();
    let c = projects::caller(s, u, "flow:tasks:view").await?;
    let board = s.store.project(c.business, p).await.map_err(|_| denied())?;
    if !c.admin && !s.store.project_visible(c, &board).await.unwrap_or(false) {
        return Err(denied());
    }
    Ok((c.business, p))
}
pub async fn list(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    let (b, p) = viewer(&s, &u, q.as_deref()).await?;
    let templates = s
        .store
        .task_templates(b, p)
        .await
        .map_err(|_| failure("Internal server error"))?;
    Ok(json_response(
        StatusCode::OK,
        &ListTaskTemplatesResponse { templates },
    ))
}
pub async fn set(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    let f: SetTaskTemplateRequest = contract_body(req).await?;
    let mut checks = ContractChecks::default();
    checks.required_positive("project_id", Some(f.project_id));
    checks.required("task_type", &f.task_type);
    checks.length("body", Some(&f.body), 0, 20000);
    checks.finish()?;
    let c = projects::caller(&s, &u, "flow:projects:edit").await?;
    crate::domain::task_type(&f.task_type)
        .map_err(|msg| onekit_error_response(StatusCode::BAD_REQUEST, msg))?;
    if f.body.len() > 20000 {
        return Err(onekit_error_response(
            StatusCode::BAD_REQUEST,
            "template is too long",
        ));
    }
    if !s
        .store
        .project_writer(c, f.project_id, true)
        .await
        .unwrap_or(false)
    {
        return Err(denied());
    }
    let template = s
        .store
        .save_task_template(c, f.project_id, &f.task_type, &f.body)
        .await
        .map_err(|_| failure("Internal server error"))?
        .map(Box::new);
    Ok(json_response(
        StatusCode::OK,
        &SetTaskTemplateResponse { template },
    ))
}
