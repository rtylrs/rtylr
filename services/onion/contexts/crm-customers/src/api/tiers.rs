use super::{
    bad, caller, contract_body, failed, json_response, onekit_error_response, parse_query_i64, Arc,
    AuthUser, ContractChecks, Customers, Extension, Path, RawQuery, Request, Response, State,
    StatusCode,
};
use crate::{domain::TierError, loyalty::*};

fn error(e: TierError, message: &str) -> Response {
    match e {
        TierError::Missing => {
            onekit_error_response(StatusCode::NOT_FOUND, "Loyalty tier not found")
        }
        TierError::InUse => onekit_error_response(
            StatusCode::CONFLICT,
            "Loyalty tier has active members and cannot be deleted",
        ),
        TierError::Storage => failed(message),
    }
}
pub async fn list<const LEGACY: bool>(
    State(s): State<Arc<Customers>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    let (mut page, mut page_size) = if LEGACY {
        (
            parse_query_i64(raw.as_deref(), "page")?,
            parse_query_i64(raw.as_deref(), "page_size")?,
        )
    } else {
        (0, 0)
    };
    let all = page == 0 && page_size == 0;
    page = page.max(1);
    page_size = if page_size < 1 {
        20
    } else {
        page_size.min(100)
    };
    if page - 1 > i64::from(i32::MAX) / page_size {
        return Err(bad("Loyalty tier page offset is too large"));
    }
    let b = caller(&s, &u, "crm:loyalty:manage", false).await?;
    let (tiers, total) = s
        .repo
        .tiers(b, (!all).then_some(((page - 1) * page_size, page_size)))
        .await
        .map_err(|_| failed("Failed to list loyalty tiers"))?;
    if LEGACY {
        #[derive(serde::Serialize)]
        struct Page {
            tiers: Vec<LoyaltyTier>,
            total: i64,
            page: i64,
            page_size: i64,
            has_more: bool,
        }
        if all {
            page_size = total
        }
        return Ok(json_response(
            StatusCode::OK,
            &Page {
                tiers,
                total,
                page,
                page_size,
                has_more: page * page_size < total,
            },
        ));
    }
    Ok(json_response(
        StatusCode::OK,
        &ListLoyaltyTiersResponse { tiers },
    ))
}
fn validate(f: &CreateLoyaltyTierRequest) -> ContractChecks {
    let mut checks = ContractChecks::default();
    checks.required("name", &f.name);
    checks.required_nonnegative("min_points", f.min_points.map(|n| n as f64));
    checks.required_nonnegative("discount_pct", f.discount_pct);
    checks.required("perks", &f.perks);
    checks.required_nonnegative("sort_order", f.sort_order.map(|n| n as f64));
    checks
}
pub async fn create(
    State(s): State<Arc<Customers>>,
    Extension(u): Extension<AuthUser>,
    request: Request,
) -> Result<Response, Response> {
    let f = contract_body(request).await?;
    validate(&f).finish()?;
    save(&s, &u, None, f, false).await
}
pub async fn update(
    State(s): State<Arc<Customers>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
    request: Request,
) -> Result<Response, Response> {
    let f: Option<CreateLoyaltyTierRequest> = contract_body(request).await?;
    let mut checks = ContractChecks::default();
    let id = checks.positive_path_id("id", &raw)?;
    if let Some(f) = &f {
        checks.nested("body", validate(f))
    }
    checks.finish()?;
    save(
        &s,
        &u,
        Some(id),
        f.ok_or_else(|| bad("Loyalty tier body is required"))?,
        false,
    )
    .await
}
pub async fn legacy<const UPDATE: bool>(
    State(s): State<Arc<Customers>>,
    Extension(u): Extension<AuthUser>,
    request: Request,
) -> Result<Response, Response> {
    #[derive(Default, serde::Deserialize)]
    #[serde(default)]
    struct Input {
        id: i64,
        name: String,
        min_points: i64,
        discount_pct: f64,
        perks: Option<serde_json::Value>,
        sort_order: i64,
    }
    let f: Input = contract_body(request).await?;
    if UPDATE && f.id == 0 {
        return Err(bad("Tier ID is required"));
    }
    if f.name.is_empty() {
        return Err(bad("Tier name is required"));
    }
    if f.min_points < 0 {
        return Err(bad("Minimum points must not be negative"));
    }
    if f.discount_pct < 0. {
        return Err(bad("Discount percentage must not be negative"));
    }
    save(
        &s,
        &u,
        UPDATE.then_some(f.id),
        CreateLoyaltyTierRequest {
            name: f.name,
            min_points: Some(f.min_points),
            discount_pct: Some(f.discount_pct),
            perks: f
                .perks
                .map(|v| v.to_string())
                .unwrap_or_else(|| "[]".into()),
            sort_order: Some(f.sort_order),
        },
        true,
    )
    .await
}
async fn save(
    s: &Customers,
    u: &AuthUser,
    id: Option<i64>,
    f: CreateLoyaltyTierRequest,
    legacy: bool,
) -> Result<Response, Response> {
    let b = caller(s, u, "crm:loyalty:manage", false).await?;
    let tier_id = s.repo.save_tier(b, u.user_id, id, f).await.map_err(|e| {
        error(
            e,
            if id.is_some() {
                "Failed to update loyalty tier"
            } else {
                "Failed to create loyalty tier"
            },
        )
    })?;
    if id.is_some() {
        return Ok(json_response(
            StatusCode::OK,
            &UpdateLoyaltyTierResponse {
                message: "Loyalty tier updated successfully".into(),
            },
        ));
    }
    let message = "Loyalty tier created successfully".to_string();
    if legacy {
        #[derive(serde::Serialize)]
        struct Created {
            tier_id: i64,
            message: String,
        }
        return Ok(json_response(StatusCode::OK, &Created { tier_id, message }));
    }
    Ok(json_response(
        StatusCode::OK,
        &CreateLoyaltyTierResponse { tier_id, message },
    ))
}
pub async fn remove(
    State(s): State<Arc<Customers>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
) -> Result<Response, Response> {
    let b = caller(&s, &u, "crm:loyalty:manage", false).await?;
    let id = raw
        .parse::<i64>()
        .ok()
        .filter(|n| *n > 0)
        .ok_or_else(|| bad("Invalid tier ID"))?;
    s.repo
        .remove_tier(b, id)
        .await
        .map_err(|e| error(e, "Failed to delete loyalty tier"))?;
    Ok(json_response(
        StatusCode::OK,
        &serde_json::json!({"message":"Loyalty tier deleted successfully"}),
    ))
}
