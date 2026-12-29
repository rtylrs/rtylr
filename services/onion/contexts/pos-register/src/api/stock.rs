use super::*;
use chrono::{DateTime, Utc};
use onion_erp_stock_transfers::{
    domain::{StockAction, StockChange, StockUse},
    infrastructure::pos::{record, record_use, repeated_use, StockError},
};
use onion_platform::auth::has_scoped_app_permission;
use onion_pos_orders::{application::resume::device_at, domain::resume::Refusal};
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
            "This client_key was already used for another entry",
        ),
        StockError::RegisterOff => ApiError::new(
            StatusCode::CONFLICT,
            "The Register is not turned on for this business",
        ),
        StockError::UnknownStaff => {
            ApiError::not_found("This person does not work at this location")
        }
        StockError::UnknownOrder => ApiError::not_found("This location has no such order"),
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
    token: &str,
    mut input: StockChange,
    fallback: &'static str,
) -> Result<i64, Response> {
    let allowed = |user: &AuthUser| {
        let at = |location: i64| {
            has_scoped_app_permission(
                user,
                APP_POS,
                "pos:employees:manage",
                "pos_location",
                &location.to_string(),
            )
        };
        at(input.branch) && !matches!(input.action, StockAction::Transfer(to) if !at(to))
    };
    if !allowed(u) {
        return Err(ApiError::permission_denied().into_response());
    }
    let b = business(s, u).await?;
    let (actor, employee) = Change {
        business: b,
        user: u,
        id: 0,
        edit: (),
        token,
        gate: &s.gate,
    }
    .identify_at(s.orders.repository.as_ref(), input.branch)
    .await
    .map_err(refused)?;
    if !allowed(&employee) {
        return Err(ApiError::permission_denied().into_response());
    }
    input.employee = actor.employee;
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
            let token = operator_header(&req);
            let r: $req = contract_body(req).await?;
            let mut checks = ContractChecks::default();
            checks.required_positive("branch_id", r.branch_id);
            checks.required_positive("product_id", r.product_id);
            checks.required_positive_amount("quantity", r.quantity);
            if StockAction::$kind != StockAction::Adjust {
                checks.required("note", &r.note)
            }
            checks.finish()?;
            let input = StockChange {
                action: StockAction::$kind,
                branch: r.branch_id.unwrap_or_default(),
                product: r.product_id.unwrap_or_default(),
                quantity: r.quantity.unwrap_or_default(),
                note: r.note,
                employee: u.user_id,
            };
            let movement_id = change(&s, &u, &token, input, $fallback).await?;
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
pub(super) fn may_waste(user: &AuthUser, location: i64) -> bool {
    user.has_app_permission(APP_POS, "pos:employees:manage")
        || has_scoped_app_permission(
            user,
            APP_POS,
            "pos:register:use",
            "pos_location",
            &location.to_string(),
        )
}
pub(super) fn refused(reason: Refusal) -> Response {
    match reason {
        Refusal::Expired => ApiError::unauthorized("PIN sign-in has expired: enter your PIN again"),
        Refusal::Invalid => ApiError::unauthorized("Invalid PIN sign-in"),
        Refusal::Unavailable => ApiError::unauthorized("PIN sign-in is not accepted here"),
        Refusal::Device => {
            ApiError::forbidden("This device's account has no access to this location")
        }
        Refusal::Location => ApiError::forbidden("PIN sign-in is for another location"),
        Refusal::Denied => ApiError::permission_denied(),
        Refusal::Roster => ApiError::forbidden("Your PIN is not set up at this location"),
        Refusal::Unchecked => ApiError::internal("Could not check the PIN sign-in"),
    }
    .into_response()
}
/// Who took the stock: the PIN employee of the token, or the signed-in account without one.
struct TakenBy {
    employee: i64,
    roster: Option<i64>,
    /// False for staff who are no longer active at the location.
    verified: bool,
}
async fn waste_actor(
    s: &Register,
    u: &AuthUser,
    b: i64,
    location: i64,
    token: &str,
    occurred: Option<DateTime<Utc>>,
) -> Result<TakenBy, Response> {
    let change = Change {
        business: b,
        user: u,
        id: 0,
        edit: (),
        token,
        gate: &s.gate,
    };
    match change
        .identify_when(s.orders.repository.as_ref(), location, occurred)
        .await
    {
        Ok((actor, user)) if may_waste(&user, location) => Ok(TakenBy {
            employee: actor.employee,
            roster: actor.roster,
            verified: true,
        }),
        Ok(_) => Err(ApiError::permission_denied().into_response()),
        // Staff who left the till since the PIN sign-in: an entry is never lost for that
        // (decision 22). It is kept under them, flagged, if the device may record waste here.
        Err(Refusal::Denied | Refusal::Roster) if !token.is_empty() => {
            let (user, roster) = s
                .gate
                .verified_staff(token, b, u.user_id, location, occurred)
                .map_err(refused)?;
            let staff = s
                .catalog
                .left_roster(b, location, user, roster)
                .await
                .map_err(|_| ApiError::internal("Failed to record waste").into_response())?;
            if !staff || !may_waste(u, location) {
                return Err(ApiError::permission_denied().into_response());
            }
            Ok(TakenBy {
                employee: user,
                roster: Some(roster),
                verified: false,
            })
        }
        Err(reason) => Err(refused(reason)),
    }
}
/// A time a till sent.
pub(super) fn made_at(field: &str, raw: Option<&str>) -> Result<Option<DateTime<Utc>>, Response> {
    let Some(raw) = raw.map(str::trim).filter(|v| !v.is_empty()) else {
        return Ok(None);
    };
    let at = DateTime::parse_from_rfc3339(raw)
        .map_err(|_| {
            ApiError::bad_request(format!("{field} must be an RFC 3339 time")).into_response()
        })?
        .with_timezone(&Utc);
    Ok(Some(at))
}
/// Whether a new entry may carry this time: at most the week an operator token still counts for,
/// and no further ahead than a wrong clock.
fn acceptable(at: DateTime<Utc>) -> bool {
    let now = Utc::now();
    at <= now + chrono::Duration::minutes(10) && at >= now - chrono::Duration::days(7)
}
pub(super) fn use_kind(raw: Option<&str>) -> Option<&'static str> {
    match raw.map(str::trim).unwrap_or_default() {
        "" | "waste" => Some("waste"),
        "staff_meal" => Some("staff_meal"),
        "used_in_service" => Some("used_in_service"),
        _ => None,
    }
}
/// What each kind must say, and what only one of them may say.
fn use_fits(
    r: &WasteStockRequest,
    kind: &str,
    reason: Option<&str>,
    note: &str,
) -> Result<(), &'static str> {
    let register = r.from_register.unwrap_or_default();
    if kind != "waste" && !register {
        return Err("Only the Register records this use_kind");
    }
    if (kind == "staff_meal") != r.related_user_id.is_some() {
        return Err("related_user_id is who had the meal: give it for staff_meal, and only then");
    }
    if kind != "used_in_service" && r.order_id.is_some() {
        return Err("order_id is only for used_in_service");
    }
    if register && reason == Some("other") && note.is_empty() {
        return Err("A note is required when the reason is other");
    }
    Ok(())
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
    if r.related_user_id.is_some() {
        checks.required_positive("related_user_id", r.related_user_id);
    }
    if r.order_id.is_some() {
        checks.required_positive("order_id", r.order_id);
    }
    let kind = use_kind(r.use_kind.as_deref());
    if kind != Some("used_in_service") && reason.is_none() && note.is_empty() {
        checks.required("reason", "");
    }
    checks.finish()?;
    let refuse = |message: &str| ApiError::bad_request(message).into_response();
    let kind =
        kind.ok_or_else(|| refuse("use_kind must be waste, staff_meal or used_in_service"))?;
    use_fits(&r, kind, reason, note).map_err(refuse)?;
    let occurred = made_at("occurred_at", r.occurred_at.as_deref())?;
    if key.is_some_and(|key| !key.bytes().all(|c| c.is_ascii_graphic())) {
        return Err(refuse("client_key must be printable ASCII without spaces"));
    }
    let b = business(&s, &u).await?;
    let location = r.branch_id.unwrap_or_default();
    let mut input = StockChange {
        action: StockAction::Waste,
        branch: location,
        product: r.product_id.unwrap_or_default(),
        quantity: r.quantity.unwrap_or_default(),
        note: if note.is_empty() {
            reason.unwrap_or_default().into()
        } else {
            note.into()
        },
        employee: 0,
    };
    let mut stock_use = StockUse {
        // A till that sends no key gets one of its own, which only this request uses.
        client_key: key.map_or_else(|| format!("server:{}", uuid::Uuid::new_v4()), Into::into),
        kind,
        reason: reason.map(Into::into),
        note: (!note.is_empty()).then(|| note.into()),
        occurred_at: occurred.map(|at| at.naive_utc()),
        related_user: r.related_user_id,
        order: r.order_id,
        register: r.from_register.unwrap_or_default(),
        roster: None,
        actor_verified: false,
        recorded_by: u.user_id,
    };
    let failed = |e| failure(e, "Failed to record waste");
    // The first answer may have been lost, so an entry that is already recorded still gets it from
    // an account of its location, also when its PIN sign-in no longer counts.
    let may_ask_again = key.is_some() && (may_waste(&u, location) || device_at(&u, location));
    let done = if occurred.is_none_or(acceptable) {
        match waste_actor(&s, &u, b, location, &token, occurred).await {
            Ok(taken_by) => {
                input.employee = taken_by.employee;
                stock_use.roster = taken_by.roster;
                stock_use.actor_verified = taken_by.verified;
                record_use(&s.catalog.0, b, input, stock_use)
                    .await
                    .map_err(failed)?
            }
            // As when the till has been signed in with another account since. Only a repeat of the
            // whole entry is told apart: any other use of a key hears the refusal alone.
            Err(refusal) if may_ask_again => {
                match repeated_use(&s.catalog.0, b, &input, &stock_use).await {
                    Ok(Some(repeated)) => repeated,
                    Ok(None) | Err(StockError::KeyReused) => return Err(refusal),
                    Err(e) => return Err(failed(e)),
                }
            }
            Err(refusal) => return Err(refusal),
        }
    } else {
        // Too late for a new entry, and for its PIN sign-in.
        let repeated = if may_ask_again {
            match repeated_use(&s.catalog.0, b, &input, &stock_use).await {
                // Only somebody who may record waste here hears that the key is taken.
                Err(StockError::KeyReused) if !may_waste(&u, location) => None,
                repeated => repeated.map_err(failed)?,
            }
        } else {
            None
        };
        repeated.ok_or_else(|| refuse("occurred_at must be within the last 7 days and not ahead of now: check the clock of this till"))?
    };
    if !done.duplicate {
        changed(&s, b).await;
    }
    Ok(json_response(
        StatusCode::OK,
        &WasteStockResponse {
            movement_id: done.movement_id,
            message: match kind {
                "staff_meal" => "Staff meal recorded successfully",
                "used_in_service" => "Stock used in service recorded successfully",
                _ => "Waste recorded successfully",
            }
            .into(),
            duplicate: done.duplicate,
        },
    ))
}
pub(super) async fn transfer(
    State(s): State<Arc<Register>>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    let token = operator_header(&req);
    let r: TransferStockRequest = contract_body(req).await?;
    let mut checks = ContractChecks::default();
    checks.required_positive("from_branch_id", r.from_branch_id);
    checks.required_positive("to_branch_id", r.to_branch_id);
    checks.required_positive("product_id", r.product_id);
    checks.required_positive_amount("quantity", r.quantity);
    checks.required("note", &r.note);
    checks.finish()?;
    let input = StockChange {
        action: StockAction::Transfer(r.to_branch_id.unwrap_or_default()),
        branch: r.from_branch_id.unwrap_or_default(),
        product: r.product_id.unwrap_or_default(),
        quantity: r.quantity.unwrap_or_default(),
        note: r.note,
        employee: u.user_id,
    };
    let movement_id = change(&s, &u, &token, input, "Failed to transfer stock").await?;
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
