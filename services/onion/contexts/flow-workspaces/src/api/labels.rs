use super::*;
use voxie_contracts::contracts::flow::label::{v1::types as v1, v2::types as v2};
fn label_fields(c: &mut ContractChecks, name: &str, color: &str) {
    c.required("name", name.trim());
    c.max_chars("name", name, 100);
    c.required("color", color.trim());
    color_fits(c, color);
}

#[test]
fn label_fields_reject_blank_values_and_limit_names_by_character() {
    let valid = |name: &str, color: &str| {
        let mut checks = ContractChecks::default();
        label_fields(&mut checks, name, color);
        checks.finish().is_ok()
    };
    assert!(valid(&"é".repeat(100), "#123456"));
    assert!(!valid(&"é".repeat(101), "#123456"));
    assert!(!valid("  ", "#123456"));
    assert!(!valid("Print", "  "));
}

fn modern(l: v1::Label) -> v2::Label {
    v2::Label {
        id: l.id,
        name: l.name,
        color: l.color,
        created_at: l.created_at,
    }
}
async fn workspace(
    s: &Workspaces,
    u: &AuthUser,
    b: i64,
    id: i64,
    write: bool,
) -> Result<i64, Response> {
    let invalid = || onekit_error_response(StatusCode::BAD_REQUEST, "Invalid workspace_id");
    if id == 0 {
        return s.store.personal(b, u.user_id).await.map_err(|_| invalid());
    }
    let r = s
        .store
        .workspace_role(b, u.user_id, id)
        .await
        .ok()
        .flatten()
        .ok_or_else(invalid)?;
    if write && !can_write(u, Some(&r)) {
        return Err(denied());
    }
    Ok(id)
}
fn can_write(u: &AuthUser, r: Option<&str>) -> bool {
    u.effective_access
        .as_ref()
        .is_some_and(|a| a.is_owner || a.is_admin)
        || matches!(r, Some("admin" | "manager" | "member"))
}
pub async fn list<const V2: bool>(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    let raw = if V2 {
        0
    } else {
        parse_query_i64(q.as_deref(), "workspace_id")?
    };
    let p = page(q.as_deref())?;
    let b = business(&s, &u).await?;
    let w = if V2 {
        None
    } else {
        Some(workspace(&s, &u, b, raw, false).await?)
    };
    let (labels, total) = s
        .store
        .labels(b, w, &p)
        .await
        .map_err(|_| failure("Failed to list labels"))?;
    let pagination = Some(Box::new(p.response(total, labels.len())));
    Ok(if V2 {
        json_response(
            StatusCode::OK,
            &v2::ListLabelsResponse {
                labels: labels.into_iter().map(modern).collect(),
                pagination,
            },
        )
    } else {
        json_response(
            StatusCode::OK,
            &v1::ListLabelsResponse { labels, pagination },
        )
    })
}
pub async fn create<const V2: bool>(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    let mut c = ContractChecks::default();
    let (raw, name, color) = if V2 {
        let f: v2::CreateLabelRequest = contract_body(req).await?;
        (0, f.name, f.color)
    } else {
        let f: v1::CreateLabelRequest = contract_body(req).await?;
        c.required_positive("workspace_id", f.workspace_id);
        (f.workspace_id.unwrap_or_default(), f.name, f.color)
    };
    label_fields(&mut c, &name, &color);
    c.finish()?;
    let b = statuses::scope(&s, &u, "flow:team:manage").await?;
    let w = if V2 {
        0
    } else {
        workspace(&s, &u, b, raw, true).await?
    };
    let label = s
        .store
        .create_label(b, w, name, color)
        .await
        .map_err(|_| failure("Failed to create label"))?;
    Ok(if V2 {
        json_response(
            StatusCode::OK,
            &v2::CreateLabelResponse {
                label: Some(Box::new(modern(label))),
            },
        )
    } else {
        json_response(
            StatusCode::OK,
            &v1::CreateLabelResponse {
                label: Some(Box::new(label)),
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
    let f: v1::UpdateLabelRequest = contract_body(req).await?;
    mutate::<V2>(&s, &u, &raw, Some((f.name, f.color))).await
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
    fields: Option<(String, String)>,
) -> Result<Response, Response> {
    let mut c = ContractChecks::default();
    let id = c.positive_path_id("id", raw)?;
    if let Some((name, color)) = &fields {
        label_fields(&mut c, name, color);
    }
    c.finish()?;
    let b = statuses::scope(s, u, "flow:team:manage").await?;
    let update = fields.is_some();
    let fail = || {
        failure(if update {
            "Failed to update label"
        } else {
            "Failed to delete label"
        })
    };
    let workspace = if V2 {
        None
    } else {
        let w = s
            .store
            .label_workspace(b, id)
            .await
            .map_err(|_| fail())?
            .ok_or_else(denied)?;
        let r = s.store.workspace_role(b, u.user_id, w).await.ok().flatten();
        if !can_write(u, r.as_deref()) {
            return Err(denied());
        }
        Some(w)
    };
    if !s
        .store
        .mutate_label(b, workspace, id, fields)
        .await
        .map_err(|_| fail())?
    {
        return Err(denied());
    }
    Ok(if update {
        json_response(
            StatusCode::OK,
            &v1::UpdateLabelResponse {
                message: "Label updated".into(),
            },
        )
    } else {
        json_response(
            StatusCode::OK,
            &v1::DeleteLabelResponse {
                message: "Label deleted".into(),
            },
        )
    })
}
pub async fn set<const V2: bool>(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    use crate::domain::LabelChange;
    let f: v1::SetTaskLabelsRequest = contract_body(req).await?;
    let mut checks = ContractChecks::default();
    checks.required_positive("task_id", f.task_id);
    checks.finish()?;
    let b = business(&s, &u).await?;
    let id = f.task_id.unwrap_or_default();
    let admin = u
        .effective_access
        .as_ref()
        .is_some_and(|a| a.is_owner || a.is_admin);
    let result = s
        .store
        .set_labels(b, u.user_id, id, admin, &f.label_ids)
        .await
        .map_err(|_| failure("Failed to set task labels"))?;
    match result {
        LabelChange::Denied => return Err(denied()),
        LabelChange::Unknown => {
            return Err(onekit_error_response(
                StatusCode::BAD_REQUEST,
                "One or more labels were not found",
            ))
        }
        LabelChange::Refused => {
            return Err(if V2 {
                failure("Failed to set task labels")
            } else {
                denied()
            })
        }
        LabelChange::Updated(Some(user)) if user > 0 => {
            s.backplane
                .invalidate(&[format!("cache:user:{user}:*")])
                .await
        }
        _ => {}
    }
    Ok(if V2 {
        json_response(
            StatusCode::OK,
            &v2::SetTaskLabelsResponse {
                message: "Labels set".into(),
            },
        )
    } else {
        json_response(
            StatusCode::OK,
            &v1::SetTaskLabelsResponse {
                message: "Task labels updated".into(),
            },
        )
    })
}
