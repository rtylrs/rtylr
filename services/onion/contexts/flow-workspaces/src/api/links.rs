use super::*;
use crate::domain::{
    links::{classify, preview},
    Caller,
};
use voxie_contracts::contracts::flow::task::v2::types::{
    CreateTaskLinkRequest, CreateTaskLinkResponse, DeleteTaskLinkResponse, ListTaskLinksResponse,
};
pub async fn list(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
) -> Result<Response, Response> {
    let (c, id) = activity::readable::<true>(&s, &u, &raw).await?;
    let links = s
        .store
        .links(c.business, Some(id), None, None)
        .await
        .map_err(|_| failure("Failed to get links"))?;
    Ok(json_response(
        StatusCode::OK,
        &ListTaskLinksResponse { links },
    ))
}
pub async fn create(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    let f: CreateTaskLinkRequest = contract_body(req).await?;
    let mut checks = ContractChecks::default();
    checks.required_positive("task_id", Some(f.task_id));
    checks.required("url", &f.url);
    checks.finish()?;
    let c = Caller::for_user(business(&s, &u).await?, &u);
    if !s
        .store
        .task_writer(c, f.task_id, false)
        .await
        .unwrap_or(false)
    {
        return Err(denied());
    }
    let (mut link, api) = classify(&f.url).ok_or_else(|| {
        onekit_error_response(
            StatusCode::BAD_REQUEST,
            "link must be a full http or https URL",
        )
    })?;
    let fail = |_| failure("Failed to add link");
    let existing = s
        .store
        .links(c.business, Some(f.task_id), None, Some(&link.url))
        .await
        .map_err(fail)?;
    let link = if let Some(old) = existing.into_iter().next() {
        old
    } else {
        link.task_id = f.task_id;
        link.added_by = c.user;
        if let Some(data) =
            onion_cdn::preview(api.as_deref().unwrap_or(&link.url), api.is_some()).await
        {
            preview(&mut link, api.is_some(), &data)
        }
        s.store
            .add_link(c, link)
            .await
            .map_err(fail)?
            .ok_or_else(denied)?
    };
    Ok(json_response(
        StatusCode::OK,
        &CreateTaskLinkResponse {
            link: Some(Box::new(link)),
        },
    ))
}
pub async fn delete(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
) -> Result<Response, Response> {
    let mut checks = ContractChecks::default();
    let id = checks.positive_path_id("id", &raw)?;
    checks.finish()?;
    let c = Caller::for_user(business(&s, &u).await?, &u);
    let link = s
        .store
        .links(c.business, None, Some(id), None)
        .await
        .map_err(|_| denied())?
        .pop()
        .ok_or_else(denied)?;
    if !s
        .store
        .task_writer(c, link.task_id, false)
        .await
        .unwrap_or(false)
    {
        return Err(denied());
    }
    s.store
        .delete_link(c, &link)
        .await
        .map_err(|_| failure("Failed to remove link"))?;
    Ok(json_response(
        StatusCode::OK,
        &DeleteTaskLinkResponse {
            message: "Link removed".into(),
        },
    ))
}
