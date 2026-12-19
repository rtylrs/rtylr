use super::*;
use crate::domain::{
    releases::{valid_changelog, version},
    Caller,
};
use voxie_contracts::contracts::flow::project::v2::types as v;
fn missing() -> Response {
    onekit_error_response(StatusCode::NOT_FOUND, "release not found")
}
fn error(e: sqlx::Error) -> Response {
    if matches!(e, sqlx::Error::RowNotFound) {
        missing()
    } else {
        eprintln!("Flow release failed: {e}");
        failure("Internal server error")
    }
}
fn path(raw: &str) -> Result<i64, Response> {
    let mut checks = ContractChecks::default();
    let id = checks.positive_path_id("id", raw)?;
    checks.finish()?;
    Ok(id)
}
async fn caller(
    s: &Workspaces,
    u: &AuthUser,
    write: bool,
    changelog: bool,
) -> Result<Caller, Response> {
    let c = projects::caller(
        s,
        u,
        if write {
            "flow:tasks:edit"
        } else {
            "flow:projects:view"
        },
    )
    .await?;
    if !s
        .store
        .releases_enabled(c, changelog)
        .await
        .unwrap_or(false)
    {
        return Err(missing());
    }
    Ok(c)
}
async fn access(s: &Workspaces, c: Caller, p: i64, write: bool) -> Result<(), Response> {
    let allowed = if write {
        s.store.project_writer(c, p, false).await.unwrap_or(false)
    } else {
        let board = s.store.project(c.business, p).await.map_err(|_| denied())?;
        s.store.project_visible(c, &board).await.unwrap_or(false)
    };
    if !allowed {
        return Err(denied());
    }
    Ok(())
}
async fn release_project(s: &Workspaces, c: Caller, id: i64, write: bool) -> Result<i64, Response> {
    let p = s
        .store
        .release_project(c.business, id)
        .await
        .map_err(error)?;
    access(s, c, p, write).await?;
    Ok(p)
}
async fn tasks_updated(s: &Workspaces, c: Caller, p: i64, ids: Vec<i64>) {
    s.invalidate(c.business).await;
    for id in ids {
        for topic in [format!("task:{id}"), format!("project:{p}")] {
            s.backplane
                .publish_as(&topic, "task.updated", id, c.user)
                .await;
        }
    }
}
pub async fn list(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    let p = path(&raw)?;
    let page = page(q.as_deref())?;
    let c = caller(&s, &u, false, false).await?;
    access(&s, c, p, false).await?;
    let (releases, total) = s
        .store
        .releases(c.business, p, &page)
        .await
        .map_err(error)?;
    let pagination = Some(Box::new(page.response(total, releases.len())));
    Ok(json_response(
        StatusCode::OK,
        &v::ListProjectReleasesResponse {
            releases,
            pagination,
        },
    ))
}
pub async fn create(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    let f: v::CreateProjectReleaseRequest = contract_body(req).await?;
    let mut checks = ContractChecks::default();
    checks.required_positive("project_id", Some(f.project_id));
    checks.required("version", &f.version);
    checks.max_items("task_ids", f.task_ids.len(), 500);
    checks.finish()?;
    let c = caller(&s, &u, true, false).await?;
    let name = version(&f.version).ok_or_else(|| {
        onekit_error_response(
            StatusCode::BAD_REQUEST,
            "release version must be 1 to 100 characters",
        )
    })?;
    access(&s, c, f.project_id, true).await?;
    let release = s
        .store
        .manual_release(c, f.project_id, name, &f.task_ids)
        .await
        .map_err(error)?
        .ok_or_else(|| {
            onekit_error_response(
                StatusCode::BAD_REQUEST,
                "a release needs at least one task that is not released yet",
            )
        })?;
    tasks_updated(
        &s,
        c,
        f.project_id,
        release.tasks.iter().map(|t| t.id).collect(),
    )
    .await;
    Ok(json_response(
        StatusCode::OK,
        &v::CreateProjectReleaseResponse {
            release: Some(Box::new(release)),
        },
    ))
}
pub async fn undo(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
) -> Result<Response, Response> {
    let id = path(&raw)?;
    let c = caller(&s, &u, true, false).await?;
    let p = release_project(&s, c, id, true).await?;
    let tasks = s.store.undo_release(c.business, id).await.map_err(error)?;
    tasks_updated(&s, c, p, tasks).await;
    Ok(json_response(
        StatusCode::OK,
        &v::DeleteProjectReleaseResponse {
            message: "Release undone".into(),
        },
    ))
}
pub async fn read(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
) -> Result<Response, Response> {
    let id = path(&raw)?;
    let c = caller(&s, &u, false, true).await?;
    let p = release_project(&s, c, id, false).await?;
    let internal = s.store.project_writer(c, p, false).await.unwrap_or(false);
    let data = s
        .store
        .changelog(c.business, id, internal)
        .await
        .map_err(error)?;
    Ok(json_response(StatusCode::OK, &data))
}
pub async fn save(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
    req: Request,
) -> Result<Response, Response> {
    let f: v::SaveReleaseChangelogRequest = contract_body(req).await?;
    let mut checks = ContractChecks::default();
    let id = checks.positive_path_id("id", &raw)?;
    checks.required("language", &f.language);
    checks.finish()?;
    let c = caller(&s, &u, true, true).await?;
    if !valid_changelog(&f.changelog_internal, &f.changelog_client, &f.language) {
        return Err(onekit_error_response(
            StatusCode::BAD_REQUEST,
            "a changelog is at most 20000 characters, in English or Arabic",
        ));
    }
    let p = release_project(&s, c, id, true).await?;
    s.store
        .save_changelog(
            c.business,
            id,
            &f.changelog_internal,
            &f.changelog_client,
            &f.language,
        )
        .await
        .map_err(error)?;
    s.backplane
        .publish_as(&format!("project:{p}"), "release.updated", id, c.user)
        .await;
    Ok(json_response(
        StatusCode::OK,
        &v::SaveReleaseChangelogResponse {
            message: "Changelog saved".into(),
        },
    ))
}
pub async fn internal(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
    req: Request,
) -> Result<Response, Response> {
    let f: v::SetReleaseTaskInternalRequest = contract_body(req).await?;
    let mut checks = ContractChecks::default();
    let id = checks.positive_path_id("id", &raw)?;
    checks.required_positive("task_id", Some(f.task_id));
    checks.finish()?;
    let c = caller(&s, &u, true, true).await?;
    let p = release_project(&s, c, id, true).await?;
    s.store
        .release_internal(c.business, id, f.task_id, f.internal_only)
        .await
        .map_err(error)?;
    s.backplane
        .publish_as(&format!("project:{p}"), "release.updated", id, c.user)
        .await;
    Ok(json_response(
        StatusCode::OK,
        &v::SetReleaseTaskInternalResponse {
            message: "Task updated".into(),
        },
    ))
}
