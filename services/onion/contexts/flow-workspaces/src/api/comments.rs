use super::*;
use crate::domain::{task_initials, Caller};
use voxie_contracts::contracts::flow::task::v2::types::{
    AddCommentRequest, AddCommentResponse, DeleteCommentResponse, TaskComment,
    UpdateCommentRequest, UpdateCommentResponse,
};
async fn actor(s: &Workspaces, c: Caller, comment: &mut TaskComment) -> Result<(), String> {
    let (name, email) = s
        .identity
        .member_contact(c.business, c.user)
        .await?
        .unwrap_or_default();
    comment.actor_name = if name.is_empty() { email } else { name };
    comment.actor_initials = task_initials(&comment.actor_name);
    Ok(())
}
pub async fn add(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
    req: Request,
) -> Result<Response, Response> {
    let f: AddCommentRequest = contract_body(req).await?;
    let mut checks = ContractChecks::default();
    let task = checks.positive_path_id("task_id", &raw)?;
    checks.required("content", &f.content);
    checks.finish()?;
    let c = Caller::for_user(business(&s, &u).await?, &u);
    if !s.store.task_member(c, task).await.unwrap_or(false)
        || !s.store.task_writer(c, task, false).await.unwrap_or(false)
    {
        return Err(denied());
    }
    let fail = |_| failure("Failed to add comment");
    let notice = s.store.task_notice(c.business, task).await.map_err(fail)?;
    let id = s
        .store
        .add_comment(c, task, &f.content)
        .await
        .map_err(fail)?;
    let mut comment = s
        .store
        .comment(c, id)
        .await
        .unwrap_or_else(|_| TaskComment {
            id,
            task_id: task,
            user_id: c.user,
            content: f.content.clone(),
            created_at: "0001-01-01T00:00:00Z".into(),
            updated_at: "0001-01-01T00:00:00Z".into(),
            ..Default::default()
        });
    if let Err(e) = actor(&s, c, &mut comment).await {
        eprintln!("Flow comment identity failed: {e}")
    }
    s.announce_comment(c, &notice, &f.content).await;
    s.backplane
        .publish_as(&format!("task:{task}"), "comment.added", task, c.user)
        .await;
    Ok(json_response(
        StatusCode::OK,
        &AddCommentResponse {
            comment: Some(Box::new(comment)),
        },
    ))
}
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
    actor(&s, c, &mut comment)
        .await
        .map_err(|_| failure("Failed to update comment"))?;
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
