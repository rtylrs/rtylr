use super::*;
use chrono::Utc;
use onion_platform::http::parse_query_i32;
use voxie_contracts::contracts::insights::product::v1::types::*;
const VIEW: &str = "insights:dashboard:view";
pub async fn performance(
    State(s): State<Arc<Insights>>,
    Extension(u): Extension<AuthUser>,
) -> Result<Response, Response> {
    let b = business(&s, &u, VIEW).await?;
    let result = s
        .store
        .performance(b)
        .await
        .map_err(|_| failure("Failed to load product performance"))?;
    Ok(json_response(StatusCode::OK, &result))
}
pub async fn best(
    State(s): State<Arc<Insights>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    let limit = parse_query_i32(q.as_deref(), "limit")?;
    let b = business(&s, &u, VIEW).await?;
    let result = s
        .store
        .best(b, Utc::now().naive_utc(), limit)
        .await
        .map_err(|_| failure("Failed to load best sellers"))?;
    Ok(json_response(StatusCode::OK, &result))
}
pub async fn categories(
    State(s): State<Arc<Insights>>,
    Extension(u): Extension<AuthUser>,
) -> Result<Response, Response> {
    let b = business(&s, &u, VIEW).await?;
    let result = s
        .store
        .categories(b, Utc::now().naive_utc())
        .await
        .map_err(|_| failure("Failed to load category performance"))?;
    Ok(json_response(StatusCode::OK, &result))
}
pub async fn slow(
    State(s): State<Arc<Insights>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    let days = parse_query_i32(q.as_deref(), "days")?;
    let b = business(&s, &u, VIEW).await?;
    let result = s
        .store
        .slow(b, Utc::now().naive_utc(), days)
        .await
        .map_err(|_| failure("Failed to load slow movers"))?;
    Ok(json_response(StatusCode::OK, &result))
}
pub async fn margins(
    State(s): State<Arc<Insights>>,
    Extension(u): Extension<AuthUser>,
) -> Result<Response, Response> {
    let b = business(&s, &u, VIEW).await?;
    let buckets = s
        .store
        .buckets(b)
        .await
        .map_err(|_| failure("Failed to load product margins"))?;
    let products = s
        .store
        .margins(b)
        .await
        .map_err(|_| failure("Failed to load product margin rows"))?;
    Ok(json_response(
        StatusCode::OK,
        &GetProductMarginsResponse { buckets, products },
    ))
}
