use super::*;
use crate::domain::{description, image, public_item};
use crate::infrastructure::MenuWriteError;
use axum::extract::Path;
use onion_platform::authorization::{APP_MENU, APP_POS};
use voxie_contracts::contracts::pos::menu_item::v1::types::{
    CreateMenuItemRequest, CreateMenuItemResponse, ListMenuItemsResponse,
    ListPublicMenuItemsResponse, UpdateMenuItemBody, UpdateMenuItemResponse,
};

fn denied() -> Response {
    ApiError::permission_denied().into_response()
}
fn can_edit_items(user: &AuthUser) -> bool {
    user.has_app_permission(APP_MENU, "menu:menus:edit")
        || user.has_app_permission(APP_MENU, "menu:items:edit")
}
fn bad(message: &'static str) -> Response {
    ApiError::bad_request(message).into_response()
}
pub(super) fn write_failed(error: MenuWriteError, message: &'static str) -> Response {
    match error {
        MenuWriteError::Category => bad("Choose one of your business's categories"),
        MenuWriteError::Storage(sqlx::Error::RowNotFound) => {
            ApiError::not_found("Menu item not found").into_response()
        }
        MenuWriteError::Storage(_) => ApiError::internal(message).into_response(),
    }
}
async fn invalidate(s: &Register, b: i64) {
    s.orders
        .backplane
        .invalidate(&[format!("cache:menu:{b}:*")])
        .await;
}
pub(super) async fn public(
    State(s): State<Arc<Register>>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    let b = parse_query_i64(raw.as_deref(), "business_id")?;
    let location = parse_query_i64(raw.as_deref(), "location_id")?;
    let mut checks = ContractChecks::default();
    checks.required_positive("business_id", Some(b));
    checks.finish()?;
    let failed = |_| ApiError::internal("Failed to load public menu").into_response();
    let enabled = !onion_pos_orders::infrastructure::menu_addons(&s.catalog.0, b)
        .await
        .map_err(failed)?
        .is_empty();
    let items = if enabled {
        s.catalog
            .public_menu(b, location)
            .await
            .map_err(failed)?
            .into_iter()
            .map(public_item)
            .collect()
    } else {
        Vec::new()
    };
    Ok(json_response(
        StatusCode::OK,
        &ListPublicMenuItemsResponse { items },
    ))
}
pub(super) async fn catalog(
    State(s): State<Arc<Register>>,
    Extension(u): Extension<AuthUser>,
) -> Result<Response, Response> {
    if !u.has_app_permission(APP_POS, "pos:orders:create") || !u.has_any_app_scope(APP_POS) {
        return Err(denied());
    }
    let b = business(&s, &u).await?;
    let mut items = s
        .catalog
        .menu(b)
        .await
        .map_err(|_| ApiError::internal("Failed to load POS catalog").into_response())?;
    for item in &mut items {
        item.unit_cost = None
    }
    Ok(json_response(
        StatusCode::OK,
        &ListMenuItemsResponse { items },
    ))
}
pub(super) async fn list(
    State(s): State<Arc<Register>>,
    Extension(u): Extension<AuthUser>,
) -> Result<Response, Response> {
    if !u.has_app_permission(APP_MENU, "menu:menus:view") {
        return Err(denied());
    }
    let b = business(&s, &u).await?;
    let items = s
        .catalog
        .menu(b)
        .await
        .map_err(|_| ApiError::internal("Failed to list menu items").into_response())?;
    Ok(json_response(
        StatusCode::OK,
        &ListMenuItemsResponse { items },
    ))
}
pub(super) async fn create(
    State(s): State<Arc<Register>>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    let mut r: CreateMenuItemRequest = contract_body(req).await?;
    let mut checks = ContractChecks::default();
    checks.required("name", &r.name);
    checks.required("sku", &r.sku);
    checks.required_nonnegative("sale_price", Some(r.sale_price));
    checks.finish()?;
    if !can_edit_items(&u) {
        return Err(denied());
    }
    let b = business(&s, &u).await?;
    r.name = r.name.trim().into();
    if r.name.is_empty() {
        return Err(bad("Name is required"));
    }
    r.image_url = r.image_url.as_deref().map(image).transpose().map_err(bad)?;
    r.description = r.description.as_deref().map(description);
    let item_id = s
        .catalog
        .create_menu(b, r)
        .await
        .map_err(|e| write_failed(e, "Failed to create menu item"))?;
    invalidate(&s, b).await;
    Ok(json_response(
        StatusCode::OK,
        &CreateMenuItemResponse {
            item_id,
            message: "Menu item created successfully".into(),
        },
    ))
}
/// Reads and checks an edit. A field that is left out keeps its value, so a
/// null in these is refused rather than read as left out.
pub(super) async fn edit(
    raw: &str,
    req: Request,
) -> Result<(i64, Option<UpdateMenuItemBody>), Response> {
    let sent: serde_json::Value = contract_body(req).await?;
    if ["name", "sale_price", "is_active", "stock"]
        .iter()
        .any(|field| sent.get(field).is_some_and(serde_json::Value::is_null))
    {
        return Err(bad("invalid request body"));
    }
    let body: Option<UpdateMenuItemBody> =
        serde_json::from_value(sent).map_err(|_| bad("invalid request body"))?;
    let mut checks = ContractChecks::default();
    let id = checks.positive_path_id("id", raw)?;
    if let Some(r) = &body {
        let mut fields = ContractChecks::default();
        for (key, value) in [("sale_price", r.sale_price), ("stock", r.stock)] {
            if value.is_some() {
                fields.required_nonnegative(key, value);
            }
        }
        checks.nested("body", fields);
    }
    checks.finish()?;
    Ok((id, body))
}
pub(super) async fn update(
    State(s): State<Arc<Register>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
    req: Request,
) -> Result<Response, Response> {
    let (id, body) = edit(&raw, req).await?;
    if !can_edit_items(&u) {
        return Err(denied());
    }
    let b = business(&s, &u).await?;
    let mut r = body.ok_or_else(|| bad("Menu item body is required"))?;
    r.description = r.description.as_deref().map(description);
    r.image_url = r.image_url.as_deref().map(image).transpose().map_err(bad)?;
    s.catalog
        .update_menu(b, id, r)
        .await
        .map_err(|e| write_failed(e, "Failed to update menu item"))?;
    invalidate(&s, b).await;
    Ok(json_response(
        StatusCode::OK,
        &UpdateMenuItemResponse {
            message: "Menu item updated successfully".into(),
        },
    ))
}
