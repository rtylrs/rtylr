use super::*;
use crate::domain::{
    register::{cash_out as aggregate, Window},
    Ranking,
};
use onion_platform::http::{parse_query_i32, parse_query_i64};
async fn access(s: &Insights, u: &AuthUser) -> Result<i64, Response> {
    let b = business(s, u, "insights:financial:view").await?;
    if !s.store.register_access(b, u.user_id).await.unwrap_or(false) {
        return Err(onekit_error_response(
            StatusCode::FORBIDDEN,
            "You don't have permission to access this resource",
        ));
    }
    Ok(b)
}
fn page(q: Option<&str>, default: i32) -> Result<Ranking, Response> {
    let page = parse_query_i32(q, "page")?;
    let limit = parse_query_i32(q, "limit")?;
    Ranking::new(page, if limit < 1 { default } else { limit }, "", "")
        .map_err(|e| onekit_error_response(StatusCode::BAD_REQUEST, &e))
}
pub async fn locations(
    State(s): State<Arc<Insights>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    let p = page(q.as_deref(), 50)?;
    let b = access(&s, &u).await?;
    let result = s
        .store
        .locations(b, p)
        .await
        .map_err(|_| failure("Failed to load register locations"))?;
    Ok(json_response(StatusCode::OK, &result))
}
enum Kind {
    Cash,
    Drawer,
    Waste,
}
async fn report(
    s: &Insights,
    u: &AuthUser,
    q: Option<&str>,
    kind: Kind,
    message: &str,
) -> Result<(i64, Window, Ranking, String), Response> {
    let location = first_query_value(q, "location_id")
        .map(|_| parse_query_i64(q, "location_id"))
        .transpose()?;
    let p = page(q, 20)?;
    let b = access(s, u).await?;
    if location.is_some_and(|v| v <= 0) {
        return Err(onekit_error_response(
            StatusCode::BAD_REQUEST,
            "Invalid location_id",
        ));
    }
    let get = |key| first_query_value(q, key).unwrap_or_default();
    let mut group = get("group_by").trim().to_lowercase();
    if group.is_empty() {
        group = if matches!(kind, Kind::Waste) {
            "product"
        } else {
            "type"
        }
        .into()
    }
    if matches!(kind, Kind::Waste) && !matches!(group.as_str(), "product" | "location") {
        return Err(onekit_error_response(
            StatusCode::BAD_REQUEST,
            "Invalid group_by; expected product or location",
        ));
    }
    if matches!(kind, Kind::Cash)
        && !matches!(
            group.as_str(),
            "type" | "location" | "category" | "supplier"
        )
    {
        return Err(onekit_error_response(
            StatusCode::BAD_REQUEST,
            "Invalid group_by; expected type, category, supplier, or location",
        ));
    }
    let (base, zone) = s
        .store
        .preferences(b, location)
        .await
        .map_err(|_| failure(message))?
        .ok_or_else(|| onekit_error_response(StatusCode::NOT_FOUND, "Location not found"))?;
    let w = Window::new(
        chrono::Utc::now(),
        &zone,
        base,
        location,
        &get("from"),
        &get("to"),
    )
    .ok_or_else(|| onekit_error_response(StatusCode::BAD_REQUEST, "Invalid date range"))?;
    Ok((b, w, p, group))
}
pub async fn cash_out(
    State(s): State<Arc<Insights>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    let message = "Failed to load register cash out report";
    let (b, w, p, group) = report(&s, &u, q.as_deref(), Kind::Cash, message).await?;
    let rows = s
        .store
        .cash_buckets(b, &w, &group)
        .await
        .map_err(|_| failure(message))?;
    Ok(json_response(StatusCode::OK, &aggregate(w, group, p, rows)))
}
pub async fn drawers(
    State(s): State<Arc<Insights>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    let message = "Failed to load drawer differences report";
    let (b, w, p, _) = report(&s, &u, q.as_deref(), Kind::Drawer, message).await?;
    let result = s
        .store
        .drawers(b, w, p)
        .await
        .map_err(|_| failure(message))?;
    Ok(json_response(StatusCode::OK, &result))
}
pub async fn waste(
    State(s): State<Arc<Insights>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    let message = "Failed to load waste cost report";
    let (b, w, p, group) = report(&s, &u, q.as_deref(), Kind::Waste, message).await?;
    let rows = s.store.waste(b, &w).await.map_err(|_| failure(message))?;
    let result = crate::domain::register::waste::summarize(w, p, group, rows);
    Ok(json_response(StatusCode::OK, &result))
}
