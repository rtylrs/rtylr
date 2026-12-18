use super::*;
use crate::domain::{task_initials, Caller};
use voxie_contracts::contracts::flow::task::v2::types::{
    DeleteCommentResponse, UpdateCommentRequest, UpdateCommentResponse,
};
pub async fn update(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
    req: Request,
) -> Result<Response, Response> {
    let mut checks = ContractChecks::default();
    let id = checks.positive_path_id("id", &raw)?;
    let f: UpdateCommentRequest = contract_body(req).await?;
    checks.required("content", &f.content);
    checks.finish()?;
    let c = Caller::for_user(business(&s, &u).await?, &u);
    let content = f.content.trim();
    if content.is_empty() {
        return Err(onekit_error_response(
            StatusCode::BAD_REQUEST,
            "Comment cannot be empty",
        ));
    }
    let fail = |_| failure("Failed to update comment");
    if !s
        .store
        .change_comment(c, id, Some(content))
        .await
        .map_err(fail)?
    {
        return Err(denied());
    }
    let mut comment = s.store.comment(c, id).await.map_err(fail)?;
    let (name, email) = s
        .identity
        .member_contact(c.business, c.user)
        .await
        .map_err(|_| failure("Failed to update comment"))?
        .unwrap_or_default();
    comment.actor_name = if name.is_empty() { email } else { name };
    comment.actor_initials = task_initials(&comment.actor_name);
    s.backplane
        .publish_as(
            &format!("task:{}", comment.task_id),
            "comment.updated",
            comment.task_id,
            c.user,
        )
        .await;
    Ok(json_response(
        StatusCode::OK,
        &UpdateCommentResponse {
            comment: Some(Box::new(comment)),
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
    if !s
        .store
        .change_comment(c, id, None)
        .await
        .map_err(|_| failure("Failed to delete comment"))?
    {
        return Err(denied());
    }
    Ok(json_response(
        StatusCode::OK,
        &DeleteCommentResponse {
            message: "Comment deleted successfully".into(),
        },
    ))
}
