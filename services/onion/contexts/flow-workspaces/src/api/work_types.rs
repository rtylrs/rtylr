use super::*;
use crate::domain::TypeError;
use voxie_contracts::contracts::flow::time::{v1::types as v1, v2::types as v2};
fn legacy(t: v2::WorkType) -> v1::WorkType {
    v1::WorkType {
        id: t.id,
        name: t.name,
        parent_id: t.parent_id,
        description: t.description,
        hr_category_id: t.hr_category_id,
        sort_order: t.sort_order,
        archived: t.archived,
        ..Default::default()
    }
}
fn internal() -> Response {
    failure("Internal server error")
}
pub async fn list<const V2: bool>(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    let all = match first_query_value(q.as_deref(), "include_archived").as_deref() {
        Some("true") => true,
        None | Some("false") => false,
        _ => {
            return Err(onekit_error_response(
                StatusCode::BAD_REQUEST,
                "invalid query parameter include_archived: must be true or false",
            ))
        }
    };
    let b = business(&s, &u).await?;
    let work_types = s.store.work_types(b, all).await.map_err(|_| internal())?;
    Ok(if V2 {
        json_response(StatusCode::OK, &v2::ListWorkTypesResponse { work_types })
    } else {
        json_response(
            StatusCode::OK,
            &v1::ListWorkTypesResponse {
                work_types: work_types.into_iter().map(legacy).collect(),
            },
        )
    })
}
pub async fn create<const V2: bool>(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    let f: v2::CreateWorkTypeRequest = contract_body(req).await?;
    let mut c = ContractChecks::default();
    c.required("name", &f.name);
    c.finish()?;
    save::<V2>(
        &s,
        &u,
        v2::WorkType {
            id: 0,
            name: f.name,
            parent_id: f.parent_id,
            description: f.description,
            hr_category_id: f.hr_category_id,
            sort_order: f.sort_order,
            archived: false,
        },
    )
    .await
}
pub async fn update<const V2: bool>(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
    req: Request,
) -> Result<Response, Response> {
    let f: v2::UpdateWorkTypeRequest = contract_body(req).await?;
    let mut c = ContractChecks::default();
    let id = c.positive_path_id("id", &raw)?;
    c.required("name", &f.name);
    c.finish()?;
    save::<V2>(
        &s,
        &u,
        v2::WorkType {
            id,
            name: f.name,
            parent_id: f.parent_id,
            description: f.description,
            hr_category_id: f.hr_category_id,
            sort_order: f.sort_order,
            archived: f.archived,
        },
    )
    .await
}
async fn save<const V2: bool>(
    s: &Workspaces,
    u: &AuthUser,
    f: v2::WorkType,
) -> Result<Response, Response> {
    let b = business(s, u).await?;
    let t = s.store.save_type(b, f).await.map_err(|e| match e {
        TypeError::MissingParent => {
            onekit_error_response(StatusCode::NOT_FOUND, "Work type not found")
        }
        TypeError::TooDeep => onekit_error_response(StatusCode::BAD_REQUEST, "Invalid work type"),
        TypeError::Database => internal(),
    })?;
    Ok(if V2 {
        json_response(
            StatusCode::OK,
            &v2::UpdateWorkTypeResponse {
                work_type: Some(Box::new(t)),
            },
        )
    } else {
        json_response(
            StatusCode::OK,
            &v1::UpdateWorkTypeResponse {
                work_type: Some(Box::new(legacy(t))),
            },
        )
    })
}
pub async fn archive(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
) -> Result<Response, Response> {
    let mut c = ContractChecks::default();
    let id = c.positive_path_id("id", &raw)?;
    c.finish()?;
    let b = business(&s, &u).await?;
    if !s.store.archive_type(b, id).await.map_err(|_| internal())? {
        return Err(onekit_error_response(
            StatusCode::NOT_FOUND,
            "work type not found",
        ));
    }
    Ok(json_response(
        StatusCode::OK,
        &v2::DeleteWorkTypeResponse {
            message: "deleted".into(),
        },
    ))
}
