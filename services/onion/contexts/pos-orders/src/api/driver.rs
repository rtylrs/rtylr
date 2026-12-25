use super::{
    can_edit_items, contract_body, json_response, legacy, settlement::payment_scope, Api, AuthUser,
    ContractChecks, Extension, IntoResponse, Path, Request, Response, State, StatusCode,
};
use crate::{application::resume::Change, domain::driver::DriverChange};
use voxie_contracts::contracts::pos::orders::v1::types::{
    SetOrderDriverRequest, SetOrderDriverResponse,
};

pub(super) async fn set(
    State(api): State<Api>,
    Extension(user): Extension<AuthUser>,
    Path(path): Path<String>,
    request: Request,
) -> Result<Response, Response> {
    let token = legacy::operator(&request);
    let mut req: SetOrderDriverRequest = contract_body(request).await?;
    let mut checks = ContractChecks::default();
    req.order_id = checks.positive_path_id("order_id", &path)?;
    checks.required_nonnegative("driver_user_id", req.driver_user_id.map(|id| id as f64));
    checks.finish()?;
    let business = api.business(&user, can_edit_items(&user)).await?;
    let scope =
        payment_scope(&user, business, "pos:orders:create").map_err(IntoResponse::into_response)?;
    let change = Change {
        business,
        id: req.order_id,
        user: &user,
        gate: &api.gate,
        token: &token,
        edit: DriverChange {
            driver: req.driver_user_id.filter(|id| *id > 0),
            scope,
        },
    };
    let driver = api
        .orders
        .set_driver(change)
        .await
        .map_err(|e| legacy::failure(e, "Failed to save the driver"))?;
    Ok(json_response(
        StatusCode::OK,
        &SetOrderDriverResponse {
            driver_user_id: driver.as_ref().map(|driver| driver.user),
            driver_name: driver.map(|driver| driver.name),
        },
    ))
}
