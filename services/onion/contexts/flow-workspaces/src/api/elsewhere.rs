use super::*;
use crate::{domain::Caller, infrastructure::Item};
use voxie_contracts::contracts::flow::{
    project::v2::types::GetProjectBusinessResponse, task::v2::types::GetTaskBusinessResponse,
};

/// The other business of the caller that holds an item they may open there, by id and name.
///
/// The item's own rule decides, with the access the caller has in that business. Every reason to
/// say no gives the same answer: no such item, already in the active business, not a member, no
/// access. Only a failed read is an error, so nobody learns that an item they cannot open exists.
async fn elsewhere(
    s: &Workspaces,
    u: &AuthUser,
    item: Item,
    raw: &str,
) -> Result<(i64, String), Response> {
    let mut checks = ContractChecks::default();
    let id = checks.positive_path_id("id", raw)?;
    checks.finish()?;
    let (what, permission) = match item {
        Item::Project => ("Project not found", "flow:projects:view"),
        Item::Task => ("Task not found", "flow:tasks:view"),
    };
    let none = || onekit_error_response(StatusCode::NOT_FOUND, what);
    let failed = || failure("Failed to look in your other businesses");
    let active = business(s, u).await?;
    // An app was let into one business. It learns nothing about the person's others.
    if u.is_oauth_token() {
        return Err(none());
    }
    let (home, name) = s
        .store
        .item_business(item, id)
        .await
        .map_err(|_| failed())?
        .filter(|(home, _)| *home != active)
        .ok_or_else(none)?;
    let there = match s.identity.request_access(home, u.user_id).await {
        Ok(access) if access.membership_verified() => access,
        Ok(_) => return Err(none()),
        Err(e) if e == "forbidden" => return Err(none()),
        Err(_) => return Err(failed()),
    };
    // Two-step sign-in is asked for by the business itself, once the person switches to it.
    let person = AuthUser {
        user_id: u.user_id,
        business_id: home,
        effective_access: Some(there.access),
        provisioning_status: Some(there.provisioning),
        ..Default::default()
    };
    if !person.has_app_permission(APP_FLOW, permission) || !person.has_any_app_scope(APP_FLOW) {
        return Err(none());
    }
    let caller = Caller::for_user(home, &person);
    let visible = match item {
        Item::Project => match s.store.project(home, id).await {
            Ok(p) => s.store.project_visible(caller, &p).await,
            Err(sqlx::Error::RowNotFound) => Ok(false),
            Err(e) => Err(e),
        },
        Item::Task => s
            .store
            .visible_tasks(caller, &[id])
            .await
            .map(|tasks| tasks.contains(&id)),
    };
    match visible {
        Ok(true) => Ok((home, name)),
        Ok(false) => Err(none()),
        Err(_) => Err(failed()),
    }
}

pub async fn project(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
) -> Result<Response, Response> {
    let (business_id, business_name) = elsewhere(&s, &u, Item::Project, &raw).await?;
    Ok(json_response(
        StatusCode::OK,
        &GetProjectBusinessResponse {
            business_id,
            business_name,
        },
    ))
}

pub async fn task(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
) -> Result<Response, Response> {
    let (business_id, business_name) = elsewhere(&s, &u, Item::Task, &raw).await?;
    Ok(json_response(
        StatusCode::OK,
        &GetTaskBusinessResponse {
            business_id,
            business_name,
        },
    ))
}
