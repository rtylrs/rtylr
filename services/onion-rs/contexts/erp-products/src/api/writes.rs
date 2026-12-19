use super::*;
use crate::infrastructure::writes::Error;
use axum::extract::Request;
use onion_platform::http::{contract_body, raw_json_response, validation_error_response};
fn validate(f: &CreateProductRequest) -> Result<(), Response> {
    let mut errors = Vec::new();
    for (key, n) in [
        ("category_id", f.category_id),
        ("supplier_id", f.supplier_id),
    ] {
        if n.is_some_and(|v| v < 0) {
            errors.push(format!("{key} must be greater than or equal to 0"))
        }
    }
    for (key, value) in [("name", &f.name), ("sku", &f.sku)] {
        if value.is_empty() {
            errors.push(format!("{key} is required"))
        }
    }
    for (key, n) in [
        ("cost_price", f.cost_price),
        ("sale_price", f.sale_price),
        ("low_stock_threshold", f.low_stock_threshold),
        ("reorder_quantity", f.reorder_quantity),
        ("stock_quantity", f.stock_quantity),
        (
            "opening_warehouse_id",
            f.opening_warehouse_id.unwrap_or(1) as f64,
        ),
        ("compare_at_price", f.compare_at_price),
        ("tax_rate", f.tax_rate),
        ("weight", f.weight),
        ("length", f.length),
        ("width", f.width),
        ("height", f.height),
        ("lead_time_days", f.lead_time_days.into()),
    ] {
        if key == "opening_warehouse_id" {
            if n <= 0. {
                errors.push("opening_warehouse_id must be greater than 0".into())
            }
        } else if n < 0. {
            errors.push(format!("{key} must be greater than or equal to 0"))
        }
    }
    if !errors.is_empty() {
        return Err(validation_error_response(errors));
    }
    Ok(())
}
fn failure(e: Error) -> Response {
    match e {
        Error::Missing => onekit_error_response(StatusCode::NOT_FOUND, "product not found"),
        Error::Reference => onekit_error_response(
            StatusCode::NOT_FOUND,
            "product reference not found in business",
        ),
        Error::Warehouse => onekit_error_response(StatusCode::NOT_FOUND, "Warehouse not found"),
        Error::Duplicate => onekit_error_response(
            StatusCode::CONFLICT,
            "product SKU or barcode already exists",
        ),
        Error::Storage => failed("Failed to update product"),
    }
}
pub async fn create(
    State(s): State<Arc<Catalog>>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    let f = contract_body(req).await?;
    validate(&f)?;
    let b = caller(&s, &u, "erp:products:create").await?;
    let product_id = s.store.create(b, &u, f).await.map_err(failure)?;
    s.invalidate(b).await;
    Ok(json_response(
        StatusCode::OK,
        &CreateProductResponse {
            product_id,
            message: "Product created".into(),
        },
    ))
}
pub async fn delete(
    State(s): State<Arc<Catalog>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
) -> Result<Response, Response> {
    let id = id(&raw)?;
    let b = caller(&s, &u, "erp:products:delete").await?;
    s.store.modify(b, &u, id, None).await.map_err(failure)?;
    s.invalidate(b).await;
    Ok(json_response(
        StatusCode::OK,
        &DeleteProductResponse {
            message: "Product deleted".into(),
        },
    ))
}
fn masked(status: StatusCode) -> Response {
    raw_json_response(status, "{\"message\":\"internal server error\"}\n")
}
pub async fn update(
    State(s): State<Arc<Catalog>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
    req: Request,
) -> Result<Response, Response> {
    // Go's custom PUT masks even validation failures and tracks field presence.
    let bad = || masked(StatusCode::BAD_REQUEST);
    let id = raw.parse::<i64>().ok().filter(|v| *v > 0).ok_or_else(bad)?;
    let bytes = axum::body::to_bytes(req.into_body(), 8 << 20)
        .await
        .map_err(|_| bad())?;
    let present: serde_json::Value = serde_json::from_slice(&bytes).map_err(|_| bad())?;
    let body: UpdateProductBody = serde_json::from_slice(&bytes).map_err(|_| bad())?;
    if body.name.is_empty() || body.sku.is_empty() || body.validate().is_err() {
        return Err(bad());
    }
    let b = caller(&s, &u, "erp:products:edit")
        .await
        .map_err(|e| masked(e.status()))?;
    s.store
        .modify(b, &u, id, Some(domain::Edit { present, body }))
        .await
        .map_err(|e| masked(failure(e).status()))?;
    s.invalidate(b).await;
    Ok(json_response(
        StatusCode::OK,
        &UpdateProductResponse {
            message: "Product updated".into(),
        },
    ))
}
