use super::*;
use crate::domain::Caller;
use voxie_contracts::contracts::flow::task::v2::types::{
    CreateAttachmentRequest, CreateAttachmentResponse, DeleteAttachmentResponse,
    GetAttachmentsResponse,
};
pub async fn create(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    let mut f: CreateAttachmentRequest = contract_body(req).await?;
    let mut checks = ContractChecks::default();
    checks.required_positive("task_id", Some(f.task_id));
    checks.required("name", &f.name);
    checks.required("url", &f.url);
    checks.required_positive("size", f.size);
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
    f.url = f.url.trim().into();
    if s.files.is_file(&f.url) {
        f.url = s
            .files
            .owned(&s.store.0, c.business, &f.url)
            .await
            .map_err(|_| failure("Failed to verify attachment file"))?
            .ok_or_else(|| {
                onekit_error_response(
                    StatusCode::BAD_REQUEST,
                    "The attached file must belong to this business",
                )
            })?;
    }
    let attachment_id = s
        .store
        .add_attachment(c, f)
        .await
        .map_err(|_| failure("Failed to create attachment"))?;
    Ok(json_response(
        StatusCode::OK,
        &CreateAttachmentResponse {
            attachment_id,
            message: "Attachment created successfully".into(),
        },
    ))
}
pub async fn list<const V2: bool>(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
) -> Result<Response, Response> {
    let mut checks = ContractChecks::default();
    let id = checks.positive_path_id("task_id", &raw)?;
    checks.finish()?;
    let c = Caller::for_user(business(&s, &u).await?, &u);
    let allowed = if V2 {
        s.store.task_visible(c, id).await
    } else {
        s.store.task_member(c, id).await.unwrap_or(false)
    };
    if !allowed {
        return Err(denied());
    }
    let mut attachments = s
        .store
        .attachments(id)
        .await
        .map_err(|_| failure("Failed to get attachments"))?;
    for file in &mut attachments {
        if let Ok(url) = s
            .files
            .sign_for_business(&s.store.0, c.business, &file.url)
            .await
        {
            file.url = url
        }
    }
    Ok(json_response(
        StatusCode::OK,
        &GetAttachmentsResponse { attachments },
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
    if !s
        .store
        .remove_attachment(c, id)
        .await
        .map_err(|_| failure("Failed to delete attachment"))?
    {
        return Err(denied());
    }
    Ok(json_response(
        StatusCode::OK,
        &DeleteAttachmentResponse {
            message: "Attachment deleted successfully".into(),
        },
    ))
}
