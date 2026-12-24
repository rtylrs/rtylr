use super::*;
use crate::domain::filters;
use voxie_contracts::contracts::flow::view::{v1::types as v1, v2::types as v2};
fn legacy(v: v2::View) -> v1::View {
    v1::View {
        id: v.id,
        name: v.name,
        icon: v.icon,
        filters: v.filters,
        visibility: v.visibility,
        sort_dir: v.sort_dir,
        sort_by: v.sort_by,
        group_by: v.group_by,
    }
}
pub(super) async fn workspace(s: &Workspaces, b: i64, u: i64, raw: &str) -> Result<i64, Response> {
    if raw == "personal" {
        return s.store.personal(b, u).await.map_err(|_| denied());
    }
    let w = if raw.is_empty() {
        b
    } else {
        raw.parse::<i64>().map_err(|_| denied())?
    };
    if w <= 0
        || s.store
            .workspace_role(b, u, w)
            .await
            .ok()
            .flatten()
            .is_none()
    {
        return Err(denied());
    }
    Ok(w)
}
fn error(modern: bool, message: &str) -> Response {
    failure(if modern {
        message
    } else {
        "Internal server error"
    })
}
pub async fn list<const V2: bool>(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    let p = page(q.as_deref())?;
    let b = business(&s, &u).await?;
    let w = if V2 {
        None
    } else {
        Some(
            workspace(
                &s,
                b,
                u.user_id,
                &first_query_value(q.as_deref(), "workspace_id").unwrap_or_default(),
            )
            .await?,
        )
    };
    let (views, total) = s
        .store
        .views(b, u.user_id, w, &p)
        .await
        .map_err(|_| error(V2, "Failed to list views"))?;
    let pagination = Some(Box::new(p.response(total, views.len())));
    Ok(if V2 {
        json_response(StatusCode::OK, &v2::ListViewsResponse { views, pagination })
    } else {
        json_response(
            StatusCode::OK,
            &v1::ListViewsResponse {
                views: views.into_iter().map(legacy).collect(),
                pagination,
            },
        )
    })
}
pub async fn create<const V2: bool>(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    let (raw, v) = if V2 {
        let f: v2::CreateViewRequest = contract_body(req).await?;
        (
            String::new(),
            v2::View {
                id: 0,
                name: f.name,
                icon: f.icon,
                visibility: f.visibility,
                filters: filters(&f.filters, true),
                sort_by: f.sort_by,
                sort_dir: f.sort_dir,
                group_by: f.group_by,
            },
        )
    } else {
        let f: v1::CreateViewRequest = contract_body(req).await?;
        (
            f.workspace_id,
            v2::View {
                id: 0,
                name: f.name,
                icon: f.icon,
                visibility: f.visibility,
                filters: filters(&f.filters, false),
                sort_by: f.sort_by,
                sort_dir: f.sort_dir,
                group_by: f.group_by,
            },
        )
    };
    let mut c = ContractChecks::default();
    c.required("name", &v.name);
    c.finish()?;
    let b = business(&s, &u).await?;
    let w = if V2 {
        None
    } else {
        Some(workspace(&s, b, u.user_id, &raw).await?)
    };
    let v = s
        .store
        .create_view(b, u.user_id, w, v)
        .await
        .map_err(|_| error(V2, "Failed to create view"))?;
    Ok(if V2 {
        json_response(
            StatusCode::OK,
            &v2::CreateViewResponse {
                view: Some(Box::new(v)),
            },
        )
    } else {
        json_response(
            StatusCode::OK,
            &v1::CreateViewResponse {
                view: Some(Box::new(legacy(v))),
            },
        )
    })
}
pub async fn update<const V2: bool>(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
    req: Request,
) -> Result<Response, Response> {
    let f: v2::UpdateViewRequest = contract_body(req).await?;
    mutate::<V2>(&s, &u, &raw, Some(f)).await
}
pub async fn delete<const V2: bool>(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
) -> Result<Response, Response> {
    mutate::<V2>(&s, &u, &raw, None).await
}
async fn mutate<const V2: bool>(
    s: &Workspaces,
    u: &AuthUser,
    raw: &str,
    f: Option<v2::UpdateViewRequest>,
) -> Result<Response, Response> {
    let mut c = ContractChecks::default();
    let id = c.positive_path_id("id", raw)?;
    if V2 {
        c.finish()?
    }
    let b = business(s, u).await?;
    let (result, message) = if let Some(f) = f {
        let v = v2::View {
            id,
            name: f.name,
            icon: f.icon,
            filters: filters(&f.filters, V2),
            group_by: f.group_by,
            sort_by: f.sort_by,
            sort_dir: f.sort_dir,
            visibility: f.visibility,
        };
        (
            s.store.update_view(b, u.user_id, v).await,
            "Failed to update view",
        )
    } else {
        (
            s.store.delete_view(b, u.user_id, id).await,
            "Failed to delete view",
        )
    };
    if !result.map_err(|_| error(V2, message))? {
        return Err(if V2 { failure(message) } else { denied() });
    }
    Ok(json_response(StatusCode::OK, &v2::UpdateViewResponse {}))
}
