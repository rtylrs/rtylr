use super::{
    can_edit_items, contract_body, json_response, legacy, Api, ApiError, AuthUser, ContractChecks,
    Extension, IntoResponse, Path, Request, Response, State, StatusCode,
};
use crate::{
    application::resume::Change,
    domain::adjustments::{Adjustment, Discount},
};
use onion_platform::authorization::APP_POS;
use voxie_contracts::contracts::pos::orders::{
    discounts::v1::types::{DiscountOrderRequest, DiscountOrderResponse},
    splits::v1::types::{SplitOrderRequest, SplitOrderResponse},
};

pub(super) async fn discount(
    State(api): State<Api>,
    Extension(user): Extension<AuthUser>,
    Path(path): Path<String>,
    request: Request,
) -> Result<Response, Response> {
    let token = legacy::operator(&request);
    let mut req: DiscountOrderRequest = contract_body(request).await?;
    let mut checks = ContractChecks::default();
    req.order_id = checks.positive_path_id("order_id", &path)?;
    checks.required("discount_type", &req.discount_type);
    checks.required_nonnegative("discount_value", req.discount_value);
    checks.required("reason", &req.reason);
    checks.length("note", req.note.as_deref(), 0, 1000);
    checks.finish()?;
    let business = api
        .business(
            &user,
            user.has_app_permission(APP_POS, "pos:orders:discount")
                && user.has_any_app_scope(APP_POS),
        )
        .await?;
    let fail = |e| legacy::failure(e, "Failed to apply discount");
    let discount = Discount::new(
        &req.discount_type,
        req.discount_value.unwrap_or_default(),
        &req.reason,
        req.note.as_deref().unwrap_or_default(),
    )
    .map_err(fail)?;
    let change = Change {
        business,
        id: req.order_id,
        user: &user,
        gate: &api.gate,
        token: &token,
        edit: Adjustment::Discount(discount),
    };
    api.orders
        .adjust(change, api.observer.as_ref())
        .await
        .map_err(fail)?;
    Ok(json_response(
        StatusCode::OK,
        &DiscountOrderResponse {
            message: "Discount applied successfully".into(),
        },
    ))
}

pub(super) async fn split(
    State(api): State<Api>,
    Extension(user): Extension<AuthUser>,
    Path(path): Path<String>,
    request: Request,
) -> Result<Response, Response> {
    let token = legacy::operator(&request);
    let mut req: SplitOrderRequest = contract_body(request).await?;
    let mut checks = ContractChecks::default();
    req.order_id = checks.positive_path_id("order_id", &path)?;
    checks.nonempty_list("splits", req.splits.is_empty());
    checks.finish()?;
    let business = api.business(&user, can_edit_items(&user)).await?;
    if req.splits.len() < 2 {
        return Err(ApiError::bad_request("At least two splits are required").into_response());
    }
    let edit = Adjustment::Split(req.splits.into_iter().map(|group| group.item_ids).collect());
    let change = Change {
        business,
        id: req.order_id,
        user: &user,
        gate: &api.gate,
        token: &token,
        edit,
    };
    let order_ids = api
        .orders
        .adjust(change, api.observer.as_ref())
        .await
        .map_err(|e| legacy::failure(e, "Failed to split order"))?;
    Ok(json_response(
        StatusCode::OK,
        &SplitOrderResponse {
            order_ids,
            message: "Order split successfully".into(),
        },
    ))
}
