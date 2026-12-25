use super::*;
pub async fn move_project(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    use voxie_contracts::contracts::flow::project::v1::types::{
        MoveProjectRequest, MoveProjectResponse,
    };
    let f: MoveProjectRequest = contract_body(req).await?;
    let (p, workspace) = ids(f.project_id, f.workspace_id, "workspace_id", None)?;
    let c = Caller::for_user(business(&s, &u).await?, &u);
    if s.store
        .workspace_role(c.business, c.user, workspace)
        .await
        .unwrap_or_default()
        .is_none()
    {
        return Err(denied());
    }
    s.store
        .move_project(c, p, workspace)
        .await
        .map_err(|e| statuses::error(e, "Failed to move project"))?;
    Ok(json_response(
        StatusCode::OK,
        &MoveProjectResponse {
            message: "Project moved".into(),
        },
    ))
}
pub async fn invite(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    let f: v::InviteProjectMemberRequest = contract_body(req).await?;
    let mut checks = ContractChecks::default();
    checks.required_positive("project_id", f.project_id);
    checks.required("email", &f.email);
    checks.finish()?;
    let p = f.project_id.unwrap_or_default();
    let c = projects::caller(&s, &u, "flow:projects:assign").await?;
    if !s.store.project_writer(c, p, true).await.unwrap_or(false) {
        return Err(denied());
    }
    let role = role(if f.role.is_empty() { "member" } else { &f.role }).ok_or_else(|| {
        onekit_error_response(
            StatusCode::BAD_REQUEST,
            "role must be admin, member, or viewer",
        )
    })?;
    let msg = "Failed to invite member";
    let user = s
        .identity
        .account_by_email(&f.email)
        .await
        .map_err(|_| failure(msg))?
        .ok_or_else(|| {
            onekit_error_response(StatusCode::NOT_FOUND, "No user found with that email")
        })?;
    colleague(&s, c, user, msg).await?;
    if !s
        .store
        .change_project_member(c, p, user, Some(role), true)
        .await
        .map_err(|e| statuses::error(e, msg))?
    {
        return Err(denied());
    }
    Ok(json_response(
        StatusCode::OK,
        &v::InviteProjectMemberResponse {
            message: "Member invited".into(),
        },
    ))
}
use crate::domain::Caller;
use voxie_contracts::contracts::flow::project::v2::types as v;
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
    let fail = || failure("Failed to list project members");
    let (mut members, total) = s
        .store
        .project_roster(c, p.unwrap_or_default(), &page, V2)
        .await
        .map_err(|_| fail())?
        .ok_or_else(denied)?;
    let people = s
        .store
        .contacts(c.business, members.iter().map(|m| m.user_id))
        .await
        .map_err(|_| fail())?;
    for m in &mut members {
        (m.name, m.email) = people.get(&m.user_id).cloned().unwrap_or_default();
    }
    let pagination = Some(Box::new(page.response(total, members.len())));
    Ok(json_response(
        StatusCode::OK,
        &v::ListProjectMembersResponse {
            members,
            pagination,
        },
    ))
}
async fn colleague(s: &Workspaces, c: Caller, user: i64, msg: &str) -> Result<(), Response> {
    if s.identity
        .member_contact(c.business, user)
        .await
        .map_err(|_| failure(msg))?
        .is_none()
    {
        return Err(onekit_error_response(
            StatusCode::NOT_FOUND,
            "No such person in this business",
        ));
    }
    Ok(())
}
fn ids(
    project: Option<i64>,
    user: Option<i64>,
    key: &str,
    required_role: Option<&str>,
) -> Result<(i64, i64), Response> {
    let mut checks = ContractChecks::default();
    checks.required_positive("project_id", project);
    checks.required_positive(key, user);
    if let Some(value) = required_role {
        checks.required("role", value)
    }
    checks.finish()?;
    Ok((project.unwrap_or_default(), user.unwrap_or_default()))
}
async fn change(
    s: &Workspaces,
    u: &AuthUser,
    p: i64,
    user: i64,
    value: Option<&str>,
    add: bool,
) -> Result<Response, Response> {
    let c = projects::caller(s, u, "flow:projects:assign").await?;
    let invalid = || {
        onekit_error_response(
            StatusCode::BAD_REQUEST,
            "role must be admin, member, or viewer",
        )
    };
    let canonical = value
        .map(|v| role(if add && v.is_empty() { "member" } else { v }).ok_or_else(invalid))
        .transpose();
    if !add && canonical.is_err() {
        return Err(invalid());
    }
    if !s.store.project_writer(c, p, true).await.unwrap_or(false) {
        return Err(denied());
    }
    let canonical = canonical?;
    let (msg, ok) = if add {
        ("Failed to add project member", "Member added")
    } else if canonical.is_some() {
        ("Failed to update role", "Role updated")
    } else {
        ("Failed to remove project member", "Member removed")
    };
    if add {
        colleague(s, c, user, msg).await?
    }
    if !s
        .store
        .change_project_member(c, p, user, canonical, add)
        .await
        .map_err(|e| statuses::error(e, msg))?
    {
        return Err(if add {
            denied()
        } else {
            onekit_error_response(StatusCode::NOT_FOUND, "That person is not a member")
        });
    }
    Ok(json_response(
        StatusCode::OK,
        &v::AddProjectMemberResponse { message: ok.into() },
    ))
}
pub async fn add(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    let f: v::AddProjectMemberRequest = contract_body(req).await?;
    let (p, user) = ids(f.project_id, f.user_id, "user_id", None)?;
    change(&s, &u, p, user, Some(&f.role), true).await
}
pub async fn update(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    let f: v::UpdateProjectMemberRoleRequest = contract_body(req).await?;
    let (p, user) = ids(f.project_id, f.user_id, "user_id", Some(&f.role))?;
    change(&s, &u, p, user, Some(&f.role), false).await
}
pub async fn remove(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    let q = q.as_deref();
    let (p, user) = ids(
        optional(q, "project_id")?,
        optional(q, "user_id")?,
        "user_id",
        None,
    )?;
    change(&s, &u, p, user, None, false).await
}
pub async fn transfer(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    let f: v::TransferProjectOwnershipRequest = contract_body(req).await?;
    let (p, user) = ids(f.project_id, f.new_owner_id, "new_owner_id", None)?;
    let c = Caller::for_user(business(&s, &u).await?, &u);
    if s.store.scoped_owner(c, p).await.unwrap_or_default() != Some(c.user) {
        return Err(denied());
    }
    if user != c.user {
        let msg = "Failed to transfer ownership";
        colleague(&s, c, user, msg).await?;
        if !s
            .store
            .transfer_project(c, p, user)
            .await
            .map_err(|e| statuses::error(e, msg))?
        {
            return Err(denied());
        }
    }
    Ok(json_response(
        StatusCode::OK,
        &v::TransferProjectOwnershipResponse {
            message: "Ownership transferred".into(),
        },
    ))
}
