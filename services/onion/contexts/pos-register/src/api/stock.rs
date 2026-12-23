use super::*;
use onion_erp_stock_transfers::{
    domain::{StockAction, StockChange, StockUse},
    infrastructure::pos::{record, record_use, StockError},
};
use onion_platform::auth::has_scoped_app_permission;
use onion_pos_orders::domain::resume::Refusal;
use voxie_contracts::contracts::pos::stock::v1::types::{
    AdjustStockRequest, AdjustStockResponse, ReceiveStockRequest, ReceiveStockResponse,
    TransferStockRequest, TransferStockResponse, WasteStockRequest, WasteStockResponse,
};

fn failure(e: StockError, fallback: &'static str) -> Response {
    match e {
        StockError::Missing => ApiError::not_found("Inventory product was not found"),
        StockError::Insufficient => ApiError::new(
            StatusCode::CONFLICT,
            "Insufficient stock for this operation",
        ),
        StockError::KeyReused => ApiError::new(
            StatusCode::CONFLICT,
            "This client_key was already used for another waste entry",
        ),
        StockError::Storage => ApiError::internal(fallback),
    }
    .into_response()
}
async fn changed(s: &Register, b: i64) {
    s.orders
        .backplane
        .invalidate(&[format!("cache:product:{b}:*"), format!("cache:menu:{b}:*")])
        .await;
}
async fn change(
    s: &Register,
    u: &AuthUser,
    input: StockChange,
    fallback: &'static str,
) -> Result<i64, Response> {
    if !u.has_app_permission(APP_POS, "pos:employees:manage") {
        return Err(ApiError::permission_denied().into_response());
    }
    let b = business(s, u).await?;
    let id = record(&s.catalog.0, b, input)
        .await
        .map_err(|e| failure(e, fallback))?;
    changed(s, b).await;
    Ok(id)
}
macro_rules! action {
    ($handler:ident,$req:ty,$res:ident,$kind:ident,$message:literal,$fallback:literal) => {
        pub(super) async fn $handler(
            State(s): State<Arc<Register>>,
            Extension(u): Extension<AuthUser>,
            req: Request,
        ) -> Result<Response, Response> {
            let r: $req = contract_body(req).await?;
            let mut checks = ContractChecks::default();
            checks.required_positive("branch_id", r.branch_id);
            checks.required_positive("product_id", r.product_id);
            checks.required_positive_amount("quantity", r.quantity);
            if StockAction::$kind != StockAction::Adjust {
                checks.required("note", &r.note)
            }
            checks.required_positive("employee_id", r.employee_id);
            checks.finish()?;
            let input = StockChange {
                action: StockAction::$kind,
                branch: r.branch_id.unwrap_or_default(),
                product: r.product_id.unwrap_or_default(),
                quantity: r.quantity.unwrap_or_default(),
                note: r.note,
                employee: r.employee_id.unwrap_or_default(),
            };
            let movement_id = change(&s, &u, input, $fallback).await?;
            Ok(json_response(
                StatusCode::OK,
                &$res {
                    movement_id,
                    message: $message.into(),
                },
            ))
        }
    };
}
action!(
    receive,
    ReceiveStockRequest,
    ReceiveStockResponse,
    Receive,
    "Stock received successfully",
    "Failed to receive stock"
);
action!(
    adjust,
    AdjustStockRequest,
    AdjustStockResponse,
    Adjust,
    "Stock adjusted successfully",
    "Failed to adjust stock"
);
fn may_waste(user: &AuthUser, location: i64) -> bool {
    user.has_app_permission(APP_POS, "pos:employees:manage")
        || has_scoped_app_permission(
            user,
            APP_POS,
            "pos:register:use",
            "pos_location",
            &location.to_string(),
        )
}
fn refused(reason: Refusal) -> Response {
    match reason {
        Refusal::Expired => ApiError::unauthorized("PIN sign-in has expired: enter your PIN again"),
        Refusal::Invalid => ApiError::unauthorized("Invalid PIN sign-in"),
        Refusal::Unavailable => ApiError::unauthorized("PIN sign-in is not accepted here"),
        Refusal::Device => {
            ApiError::forbidden("This device's account has no access to this location")
        }
        Refusal::Location => ApiError::forbidden("PIN sign-in is for another location"),
        Refusal::Denied => ApiError::permission_denied(),
    }
    .into_response()
}
/// The user and roster entry a PIN token names. It does not check the signature: call it only
/// for a token the gate has already accepted.
fn signed_staff(token: &str) -> Option<(i64, i64)> {
    use jsonwebtoken::{decode, Algorithm, DecodingKey, Validation};
    let mut validation = Validation::new(Algorithm::HS256);
    validation.insecure_disable_signature_validation();
    validation.validate_exp = false;
    validation.validate_aud = false;
    validation.required_spec_claims.clear();
    let claims = decode::<serde_json::Value>(token, &DecodingKey::from_secret(&[]), &validation)
        .ok()?
        .claims;
    Some((claims["uid"].as_i64()?, claims["puid"].as_i64()?))
}
/// Who wasted the stock: the PIN employee of the token, or the signed-in account without one.
/// The flag is false for staff who are no longer active at the location.
async fn waste_actor(
    s: &Register,
    u: &AuthUser,
    b: i64,
    location: i64,
    token: &str,
) -> Result<(i64, bool), Response> {
    let change = Change {
        business: b,
        user: u,
        id: 0,
        edit: (),
        token,
        gate: &s.gate,
    };
    match change
        .identify_when(s.orders.repository.as_ref(), location, None)
        .await
    {
        Ok((actor, user)) if may_waste(&user, location) => Ok((actor.employee, true)),
        Ok(_) => Err(ApiError::permission_denied().into_response()),
        // The gate answers Denied only after it accepted the token for this business, device and
        // location, when the employee has left the roster since. An entry is never lost for that
        // (decision 22): it is kept under them, flagged, if the device may record waste here.
        Err(Refusal::Denied) if !token.is_empty() => {
            let (user, roster) = signed_staff(token).ok_or_else(|| refused(Refusal::Invalid))?;
            let staff = s
                .catalog
                .roster_entry(b, location, user, roster)
                .await
                .map_err(|_| ApiError::internal("Failed to record waste").into_response())?;
            if !staff || !may_waste(u, location) {
                return Err(ApiError::permission_denied().into_response());
            }
            Ok((user, false))
        }
        Err(reason) => Err(refused(reason)),
    }
}
pub(super) async fn waste(
    State(s): State<Arc<Register>>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    let token = operator_header(&req);
    let r: WasteStockRequest = contract_body(req).await?;
    let reason = r.reason.as_deref().map(str::trim).filter(|v| !v.is_empty());
    let note = r.note.as_deref().map(str::trim).unwrap_or_default();
    let key = r
        .client_key
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty());
    let mut checks = ContractChecks::default();
    checks.required_positive("branch_id", r.branch_id);
    checks.required_positive("product_id", r.product_id);
    checks.required_positive_amount("quantity", r.quantity);
    checks.length("reason", reason, 0, 255);
    checks.length("note", Some(note), 0, 1000);
    checks.length("client_key", key, 8, 64);
    if reason.is_none() && note.is_empty() {
        checks.required("reason", "");
    }
    checks.finish()?;
    if key.is_some_and(|key| !key.bytes().all(|c| c.is_ascii_graphic())) {
        return Err(
            ApiError::bad_request("client_key must be printable ASCII without spaces")
                .into_response(),
        );
    }
    let b = business(&s, &u).await?;
    let location = r.branch_id.unwrap_or_default();
    let (employee, actor_verified) = waste_actor(&s, &u, b, location, &token).await?;
    let input = StockChange {
        action: StockAction::Waste,
        branch: location,
        product: r.product_id.unwrap_or_default(),
        quantity: r.quantity.unwrap_or_default(),
        note: if note.is_empty() {
            reason.unwrap_or_default().into()
        } else {
            note.into()
        },
        employee,
    };
    let stock_use = StockUse {
        // A till that sends no key gets one of its own, which only this request uses.
        client_key: key.map_or_else(|| format!("server:{}", uuid::Uuid::new_v4()), Into::into),
        kind: "waste",
        reason: reason.map(Into::into),
        actor_verified,
        recorded_by: u.user_id,
    };
    let done = record_use(&s.catalog.0, b, input, stock_use)
        .await
        .map_err(|e| failure(e, "Failed to record waste"))?;
    if !done.duplicate {
        changed(&s, b).await;
    }
    Ok(json_response(
        StatusCode::OK,
        &WasteStockResponse {
            movement_id: done.movement_id,
            message: "Waste recorded successfully".into(),
            duplicate: done.duplicate,
        },
    ))
}
pub(super) async fn transfer(
    State(s): State<Arc<Register>>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    let r: TransferStockRequest = contract_body(req).await?;
    let mut checks = ContractChecks::default();
    checks.required_positive("from_branch_id", r.from_branch_id);
    checks.required_positive("to_branch_id", r.to_branch_id);
    checks.required_positive("product_id", r.product_id);
    checks.required_positive_amount("quantity", r.quantity);
    checks.required("note", &r.note);
    checks.required_positive("employee_id", r.employee_id);
    checks.finish()?;
    let input = StockChange {
        action: StockAction::Transfer(r.to_branch_id.unwrap_or_default()),
        branch: r.from_branch_id.unwrap_or_default(),
        product: r.product_id.unwrap_or_default(),
        quantity: r.quantity.unwrap_or_default(),
        note: r.note,
        employee: r.employee_id.unwrap_or_default(),
    };
    let movement_id = change(&s, &u, input, "Failed to transfer stock").await?;
    Ok(json_response(
        StatusCode::OK,
        &TransferStockResponse {
            movement_id,
            message: "Stock transferred successfully".into(),
        },
    ))
}
use onion_platform::authorization::APP_POS;
use voxie_contracts::contracts::pos::stock::v1::types::{
    ListInventoryResponse, ListStockMovementsResponse, LowStockResponse,
};

async fn reports(s: &Register, u: &AuthUser) -> Result<i64, Response> {
    if !u.has_app_permission(APP_POS, "pos:reports:view") {
        return Err(ApiError::permission_denied().into_response());
    }
    business(s, u).await
}
pub(super) async fn movements(
    State(s): State<Arc<Register>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    let branch = parse_query_i64(raw.as_deref(), "branch_id")?;
    let product = parse_query_i64(raw.as_deref(), "product_id")?;
    let b = reports(&s, &u).await?;
    if branch == 0 || product == 0 {
        return Err(ApiError::bad_request("branch_id and product_id are required").into_response());
    }
    let movements = s
        .catalog
        .movements(b, branch, product)
        .await
        .map_err(|_| ApiError::internal("Failed to list stock movements").into_response())?;
    Ok(json_response(
        StatusCode::OK,
        &ListStockMovementsResponse { movements },
    ))
}
pub(super) async fn inventory(
    State(s): State<Arc<Register>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    let branch = parse_query_i64(raw.as_deref(), "branch_id")?;
    let b = reports(&s, &u).await?;
    if branch == 0 {
        return Err(ApiError::bad_request("branch_id is required").into_response());
    }
    let inventory = s
        .catalog
        .inventory(b, branch, false)
        .await
        .map_err(|_| ApiError::internal("Failed to list inventory").into_response())?;
    Ok(json_response(
        StatusCode::OK,
        &ListInventoryResponse { inventory },
    ))
}
pub(super) async fn low(
    State(s): State<Arc<Register>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    let branch = parse_query_i64(raw.as_deref(), "branch_id")?;
    let mut checks = ContractChecks::default();
    checks.required_positive(
        "branch_id",
        first_query_value(raw.as_deref(), "branch_id").map(|_| branch),
    );
    checks.finish()?;
    let b = reports(&s, &u).await?;
    let items = s
        .catalog
        .inventory(b, branch, true)
        .await
        .map_err(|_| ApiError::internal("Failed to list low stock items").into_response())?;
    Ok(json_response(StatusCode::OK, &LowStockResponse { items }))
}
