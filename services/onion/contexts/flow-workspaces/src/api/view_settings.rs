use super::*;
use crate::domain::view_settings::{check, known};
use voxie_contracts::contracts::flow::project::v2::types::{
    GetProjectViewSettingsResponse, SaveProjectViewSettingsRequest, SaveProjectViewSettingsResponse,
};

/// The caller and the project, once the view exists and the caller may open the project. A project
/// that is missing, in another business or closed to the caller gives the same answer.
async fn open(
    s: &Workspaces,
    u: &AuthUser,
    raw: &str,
    view: &str,
) -> Result<(crate::domain::Caller, i64), Response> {
    let mut checks = ContractChecks::default();
    let id = checks.positive_path_id("id", raw)?;
    checks.finish()?;
    if !known(view) {
        return Err(onekit_error_response(
            StatusCode::BAD_REQUEST,
            "view must be board, list-columns or list-groups",
        ));
    }
    let c = projects::caller(s, u, "flow:projects:view").await?;
    let visible = match s.store.project(c.business, id).await {
        Ok(p) => s.store.project_visible(c, &p).await,
        Err(sqlx::Error::RowNotFound) => Ok(false),
        Err(e) => Err(e),
    };
    match visible {
        Ok(true) => Ok((c, id)),
        Ok(false) => Err(onekit_error_response(
            StatusCode::NOT_FOUND,
            "Project not found",
        )),
        Err(_) => Err(failure("Failed to get project")),
    }
}

pub async fn get(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    Path((raw, view)): Path<(String, String)>,
) -> Result<Response, Response> {
    let (c, id) = open(&s, &u, &raw, &view).await?;
    let settings = s
        .store
        .view_settings(c, id, &view)
        .await
        .map_err(|_| failure("Failed to load view settings"))?;
    Ok(json_response(
        StatusCode::OK,
        &GetProjectViewSettingsResponse { settings },
    ))
}

pub async fn save(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    Path((raw, view)): Path<(String, String)>,
    req: Request,
) -> Result<Response, Response> {
    let f: SaveProjectViewSettingsRequest = contract_body(req).await?;
    check(&f.settings).map_err(|m| onekit_error_response(StatusCode::BAD_REQUEST, m))?;
    let (c, id) = open(&s, &u, &raw, &view).await?;
    s.store
        .save_view_settings(c, id, &view, &f.settings)
        .await
        .map_err(|_| failure("Failed to save view settings"))?;
    Ok(json_response(
        StatusCode::OK,
        &SaveProjectViewSettingsResponse {},
    ))
}
