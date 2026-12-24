use super::*;
use crate::domain::github::{Connection, Error as GitHubError, TaskPullRequest, UserLink};
use voxie_contracts::contracts::flow::github::v2::types as v2;

fn github_error(error: GitHubError) -> Response {
    match error {
        GitHubError::Denied => denied(),
        GitHubError::NotConfigured => {
            onekit_error_response(StatusCode::SERVICE_UNAVAILABLE, "GitHub is not configured on this server")
        }
        GitHubError::NotConnected => {
            onekit_error_response(StatusCode::CONFLICT, "GitHub is not connected")
        }
        GitHubError::InvalidState => onekit_error_response(
            StatusCode::BAD_REQUEST,
            "This GitHub link has expired or is not yours. Start connecting again.",
        ),
        GitHubError::InstallationNotFound => onekit_error_response(
            StatusCode::BAD_REQUEST,
            "GitHub does not know this installation",
        ),
        GitHubError::InstallationStale => onekit_error_response(
            StatusCode::CONFLICT,
            "The app was already installed on that GitHub account. Uninstall it on GitHub, then connect again.",
        ),
        GitHubError::InstallationClaimed => onekit_error_response(
            StatusCode::CONFLICT,
            "That GitHub installation is connected to another business",
        ),
        GitHubError::AlreadyConnected => onekit_error_response(
            StatusCode::CONFLICT,
            "Disconnect the current GitHub account before connecting another",
        ),
        GitHubError::RepositoryNotAllowed => onekit_error_response(
            StatusCode::BAD_REQUEST,
            "A repository is not available to the GitHub installation",
        ),
        GitHubError::TooManyRepositories => onekit_error_response(
            StatusCode::BAD_REQUEST,
            "A project can use at most 100 repositories",
        ),
        GitHubError::LinkNotConfigured => onekit_error_response(
            StatusCode::SERVICE_UNAVAILABLE,
            "Linking GitHub accounts is not configured on this server",
        ),
        GitHubError::AuthorizationFailed => onekit_error_response(
            StatusCode::BAD_REQUEST,
            "GitHub did not accept the authorization. Link your account again.",
        ),
        GitHubError::AccountLinkedElsewhere => onekit_error_response(
            StatusCode::CONFLICT,
            "That GitHub account is linked to another member of this business",
        ),
        GitHubError::Unavailable => onekit_error_response(
            StatusCode::BAD_GATEWAY,
            "GitHub did not respond. Try again.",
        ),
        GitHubError::NotLinked | GitHubError::Storage => failure("Internal server error"),
    }
}

fn connection_payload(value: Connection, can_manage: bool) -> v2::GitHubConnection {
    v2::GitHubConnection {
        configured: value.configured,
        connected: value.connected,
        account_login: value.account_login,
        account_type: value.account_type,
        status: value.status,
        connected_at: value.connected_at,
        can_manage,
        last_webhook_at: value.last_webhook_at,
        last_webhook_event: value.last_webhook_event,
        linking_enabled: value.linking_enabled,
    }
}

fn account_link(link: UserLink) -> v2::GitHubAccountLink {
    v2::GitHubAccountLink {
        linked: true,
        github_user_id: link.github_user_id,
        login: link.login,
        avatar_url: link.avatar_url,
        linked_at: link.created_at,
    }
}

fn project_repository_payload(
    rows: Vec<crate::domain::github::ProjectRepository>,
) -> Vec<v2::ProjectRepository> {
    rows.into_iter()
        .map(|repo| v2::ProjectRepository {
            repository_id: repo.repository_id,
            full_name: repo.full_name,
            private: repo.private,
            created_at: repo.created_at,
        })
        .collect()
}

async fn require_flow_member(s: &Workspaces, u: &AuthUser) -> Result<i64, Response> {
    if !u.has_any_app_scope(APP_FLOW) {
        return Err(denied());
    }
    business(s, u).await
}

async fn require_business_admin(s: &Workspaces, u: &AuthUser) -> Result<i64, Response> {
    if !u.is_business_admin() {
        return Err(denied());
    }
    business(s, u).await
}

pub async fn connection(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
) -> Result<Response, Response> {
    let business = business(&s, &u).await?;
    let value = s.github_connection(business).await.map_err(github_error)?;
    Ok(json_response(
        StatusCode::OK,
        &v2::GetGitHubConnectionResponse {
            connection: Some(Box::new(connection_payload(value, u.is_business_admin()))),
        },
    ))
}

pub async fn start_install(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    let _: v2::StartGitHubInstallRequest = contract_body(req).await?;
    let business = require_business_admin(&s, &u).await?;
    let url = s
        .start_github_install(business, u.user_id)
        .map_err(github_error)?;
    Ok(json_response(
        StatusCode::OK,
        &v2::StartGitHubInstallResponse { install_url: url },
    ))
}

pub async fn complete_install(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    let f: v2::CompleteGitHubInstallRequest = contract_body(req).await?;
    let mut checks = ContractChecks::default();
    checks.required_positive("installation_id", f.installation_id);
    checks.required("state", &f.state);
    checks.finish()?;
    let business = require_business_admin(&s, &u).await?;
    let value = s
        .complete_github_install(
            business,
            u.user_id,
            f.installation_id.unwrap_or_default(),
            &f.state,
        )
        .await
        .map_err(github_error)?;
    Ok(json_response(
        StatusCode::OK,
        &v2::CompleteGitHubInstallResponse {
            connection: Some(Box::new(connection_payload(value, true))),
        },
    ))
}

pub async fn disconnect(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
) -> Result<Response, Response> {
    let business = require_business_admin(&s, &u).await?;
    let uninstalled = s.disconnect_github(business).await.map_err(github_error)?;
    Ok(json_response(
        StatusCode::OK,
        &v2::DisconnectGitHubResponse { uninstalled },
    ))
}

pub async fn repositories(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    let project = optional(q.as_deref(), "project_id")?;
    let mut checks = ContractChecks::default();
    checks.required_positive("project_id", project);
    checks.finish()?;
    let c = projects::caller(&s, &u, "flow:projects:edit").await?;
    let rows = s
        .list_github_repositories(c, project.unwrap_or_default())
        .await
        .map_err(github_error)?;
    Ok(json_response(
        StatusCode::OK,
        &v2::ListGitHubRepositoriesResponse {
            repositories: rows
                .into_iter()
                .map(|repo| v2::GitHubRepository {
                    id: repo.id,
                    full_name: repo.full_name,
                    private: repo.private,
                })
                .collect(),
        },
    ))
}

pub async fn project_repositories(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    let project = optional(q.as_deref(), "project_id")?;
    let mut checks = ContractChecks::default();
    checks.required_positive("project_id", project);
    checks.finish()?;
    let c = projects::caller(&s, &u, "flow:projects:view").await?;
    let rows = s
        .list_project_repositories(c, project.unwrap_or_default())
        .await
        .map_err(github_error)?;
    Ok(json_response(
        StatusCode::OK,
        &v2::ListProjectRepositoriesResponse {
            repositories: project_repository_payload(rows),
        },
    ))
}

pub async fn set_project_repositories(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    let f: v2::SetProjectRepositoriesRequest = contract_body(req).await?;
    let mut checks = ContractChecks::default();
    checks.required_positive("project_id", f.project_id);
    checks.finish()?;
    let c = projects::caller(&s, &u, "flow:projects:edit").await?;
    let rows = s
        .set_project_repositories(c, f.project_id.unwrap_or_default(), f.repository_ids)
        .await
        .map_err(github_error)?;
    Ok(json_response(
        StatusCode::OK,
        &v2::SetProjectRepositoriesResponse {
            repositories: project_repository_payload(rows),
        },
    ))
}

pub async fn my_link(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
) -> Result<Response, Response> {
    let business = require_flow_member(&s, &u).await?;
    let link = match s.github_user_link(business, u.user_id).await {
        Ok(link) => account_link(link),
        Err(GitHubError::NotLinked) => v2::GitHubAccountLink::default(),
        Err(error) => return Err(github_error(error)),
    };
    Ok(json_response(
        StatusCode::OK,
        &v2::GetMyGitHubLinkResponse {
            link: Some(Box::new(link)),
        },
    ))
}

pub async fn start_link(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    let _: v2::StartGitHubLinkRequest = contract_body(req).await?;
    let business = require_flow_member(&s, &u).await?;
    let url = s
        .start_github_link(business, u.user_id)
        .await
        .map_err(github_error)?;
    Ok(json_response(
        StatusCode::OK,
        &v2::StartGitHubLinkResponse { authorize_url: url },
    ))
}

pub async fn complete_link(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    let f: v2::CompleteGitHubLinkRequest = contract_body(req).await?;
    let mut checks = ContractChecks::default();
    checks.required("code", &f.code);
    checks.length("code", Some(&f.code), 1, 256);
    checks.required("state", &f.state);
    checks.length("state", Some(&f.state), 1, 512);
    checks.finish()?;
    let business = require_flow_member(&s, &u).await?;
    let link = s
        .complete_github_link(business, u.user_id, &f.code, &f.state)
        .await
        .map_err(github_error)?;
    Ok(json_response(
        StatusCode::OK,
        &v2::CompleteGitHubLinkResponse {
            link: Some(Box::new(account_link(link))),
        },
    ))
}

pub async fn unlink(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
) -> Result<Response, Response> {
    let business = require_flow_member(&s, &u).await?;
    s.unlink_github(business, u.user_id)
        .await
        .map_err(github_error)?;
    Ok(json_response(StatusCode::OK, &v2::UnlinkGitHubResponse {}))
}

pub async fn task_pull_requests(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
) -> Result<Response, Response> {
    let mut checks = ContractChecks::default();
    let task = checks.positive_path_id("task_id", &raw)?;
    checks.finish()?;
    let c = projects::caller(&s, &u, "flow:tasks:view").await?;
    let rows = s
        .list_task_pull_requests(c, task)
        .await
        .map_err(github_error)?;
    let pull_requests = rows
        .into_iter()
        .map(|pr: TaskPullRequest| v2::TaskPullRequest {
            url: pr.url,
            r#ref: pr.reference,
            title: pr.title,
            state: pr.state,
            known: pr.known,
            checks_state: pr.checks_state,
            checks: pr
                .checks
                .into_iter()
                .map(|check| v2::GitHubCheck {
                    name: check.name,
                    status: check.status,
                    conclusion: check.conclusion,
                    details_url: check.details_url,
                    updated_at: check.updated_at,
                })
                .collect(),
            previews: pr
                .previews
                .into_iter()
                .map(|preview| v2::GitHubPreview {
                    environment: preview.environment,
                    url: preview.url,
                    log_url: preview.log_url,
                    state: preview.state,
                    source: preview.source,
                    updated_at: preview.updated_at,
                })
                .collect(),
        })
        .collect();
    Ok(json_response(
        StatusCode::OK,
        &v2::ListTaskPullRequestsResponse { pull_requests },
    ))
}
