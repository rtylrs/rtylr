use super::*;
use crate::domain::{statuses::TaskNotice, Caller};
use voxie_contracts::contracts::flow::task::v2::types::{
    ListMentionGroupsResponse, MentionGroup, SetTaskFollowRequest, TaskFollowResponse,
};
fn error(e: sqlx::Error) -> Response {
    if matches!(e, sqlx::Error::RowNotFound) {
        denied()
    } else {
        failure("Failed to update following")
    }
}
async fn task(s: &Workspaces, u: &AuthUser, raw: &str) -> Result<(Caller, TaskNotice), Response> {
    let (c, id) = activity::readable::<true>(s, u, raw).await?;
    if !u.has_app_permission(APP_FLOW, "flow:tasks:view") || !u.has_any_app_scope(APP_FLOW) {
        return Err(denied());
    }
    Ok((c, s.store.task_notice(c.business, id).await.map_err(error)?))
}
async fn state(s: &Workspaces, c: Caller, t: TaskNotice) -> Result<Response, Response> {
    let mut result = TaskFollowResponse::default();
    for user in s
        .store
        .task_followers(c.business, &t, false)
        .await
        .map_err(error)?
    {
        if user == t.assignee || s.reader(c, user, t.id).await {
            result.followers += 1;
            result.following |= user == c.user;
        }
    }
    Ok(json_response(StatusCode::OK, &result))
}
pub async fn read(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
) -> Result<Response, Response> {
    let (c, t) = task(&s, &u, &raw).await?;
    state(&s, c, t).await
}
pub async fn write(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
    req: Request,
) -> Result<Response, Response> {
    let f: SetTaskFollowRequest = contract_body(req).await?;
    let (c, t) = task(&s, &u, &raw).await?;
    s.store
        .follow_task(c, t.id, f.following)
        .await
        .map_err(error)?;
    state(&s, c, t).await
}
pub async fn groups(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
) -> Result<Response, Response> {
    let (c, t) = task(&s, &u, &raw).await?;
    let mut groups = vec![];
    let mut access = std::collections::HashMap::new();
    for (name, users) in s.store.group_members(c.business).await.map_err(error)? {
        let mut people = 0;
        for user in users {
            let allowed = match access.get(&user) {
                Some(v) => *v,
                None => {
                    let v = s.reader(c, user, t.id).await;
                    access.insert(user, v);
                    v
                }
            };
            if allowed {
                people += 1
            }
        }
        if people > 0 {
            groups.push(MentionGroup { name, people })
        }
        if groups.len() == 50 {
            break;
        }
    }
    Ok(json_response(
        StatusCode::OK,
        &ListMentionGroupsResponse { groups },
    ))
}
