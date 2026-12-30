use super::stock::{made_at, may_waste, refused, use_kind};
use super::*;
use chrono::Utc;
use onion_erp_stock_transfers::infrastructure::pos::{discard, Discard};
use onion_pos_orders::application::resume::device_at;
use voxie_contracts::contracts::pos::stock::v1::types::{
    DiscardStockUseRequest, DiscardStockUseResponse,
};

/// Keeps in the History that a till gave up an entry the server had refused. The till deletes the
/// entry either way, so this asks no more than who pressed Discard: not whether they may use the
/// Register, and not whether the Register is on, since both are reasons an entry is refused for.
pub(super) async fn record(
    State(s): State<Arc<Register>>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    let token = operator_header(&req);
    let r: DiscardStockUseRequest = contract_body(req).await?;
    let key = r.client_key.as_deref().map(str::trim).unwrap_or_default();
    let mut checks = ContractChecks::default();
    checks.required_positive("branch_id", r.branch_id);
    checks.required_positive("product_id", r.product_id);
    checks.required_positive_amount("quantity", r.quantity);
    checks.required("client_key", key);
    checks.length("client_key", Some(key), 8, 64);
    checks.finish()?;
    let refuse = |message: &str| ApiError::bad_request(message).into_response();
    if !key.bytes().all(|c| c.is_ascii_graphic()) {
        return Err(refuse("client_key must be printable ASCII without spaces"));
    }
    let kind = use_kind(r.use_kind.as_deref())
        .ok_or_else(|| refuse("use_kind must be waste, staff_meal or used_in_service"))?;
    let occurred_at = made_at("occurred_at", r.occurred_at.as_deref())?;
    // A till clock that runs ahead must not cost the line.
    let discarded_at = made_at("discarded_at", r.discarded_at.as_deref())?
        .ok_or_else(|| refuse("discarded_at is required"))?
        .min(Utc::now());
    let b = business(&s, &u).await?;
    let location = r.branch_id.unwrap_or_default();
    if !may_waste(&u, location) && !device_at(&u, location) {
        return Err(ApiError::permission_denied().into_response());
    }
    // A till clock that runs behind puts Discard before the sign-in, so now is asked as well.
    let proven = [discarded_at, Utc::now()].into_iter().find_map(|at| {
        s.gate
            .verified_staff(&token, b, u.user_id, location, Some(at))
            .ok()
    });
    let (employee, roster, claimed_by) = match proven {
        Some((user, roster)) if s.gate.not_signed_out(&token, b, u.user_id).await => {
            (user, Some(roster), None)
        }
        // The till has another account or location since, or the sign-in was signed out or ended
        // long ago. Its person is then only named, and the line is the account's. A token this
        // server never signed for the business writes nothing.
        _ => {
            let user = s.gate.signed_staff(&token, b).map_err(refused)?;
            (u.user_id, None, Some(user))
        }
    };
    let made_by = s
        .gate
        .signed_staff(r.made_by_token.as_deref().unwrap_or_default().trim(), b)
        .ok();
    let input = Discard {
        location,
        client_key: key.into(),
        kind,
        product: r.product_id.unwrap_or_default(),
        quantity: r.quantity.unwrap_or_default(),
        reason: r.reason.unwrap_or_default(),
        note: r.note.unwrap_or_default(),
        occurred_at,
        discarded_at,
        employee,
        roster,
        recorded_by: u.user_id,
        claimed_by,
        made_by,
        made_by_name: r.made_by_name.unwrap_or_default(),
        refusal: r.refusal.unwrap_or_default(),
    };
    let recorded = discard(&s.catalog.0, b, &input)
        .await
        .map_err(|_| ApiError::internal("Failed to record the discard in History").into_response())?
        .ok_or_else(|| ApiError::not_found("Location not found").into_response())?;
    Ok(json_response(
        StatusCode::OK,
        &DiscardStockUseResponse { recorded },
    ))
}
