use super::*;
use crate::{
    application::resume::Change,
    domain::{
        adjustments::clean_reason,
        resume::Failure,
        settlement::{stored_method, PaymentRequest, Reversal},
    },
};
use axum::routing::post;
use onion_platform::{auth::PosLocationScope, authorization::APP_POS};
use voxie_contracts::contracts::pos::orders::{
    refunds::v1::types::{ProcessRefundRequest, ProcessRefundResponse},
    v1::types::{VoidOrderRequest, VoidOrderResponse},
};

#[derive(Clone, Copy)]
enum Action {
    Void,
    Refund,
    ApproveVoid,
    OverrideVoid,
    ApproveRefund,
    OverrideRefund,
}

pub(super) fn routes() -> Router<Api> {
    Router::new()
        .route(
            "/pos/orders/payments/v1/orders/{order_id}/payment",
            post(payment),
        )
        .route(
            "/pos/orders/payments/v2/orders/{order_id}/payment",
            post(gift_payment),
        )
        .route(
            "/pos/orders/v1/orders/{order_id}/void",
            post(reverse).layer(Extension(Action::Void)),
        )
        .route(
            "/pos/orders/refunds/v1/orders/{order_id}/refund",
            post(reverse).layer(Extension(Action::Refund)),
        )
        .route(
            "/pos/orders/{id}/void/approve",
            post(reverse).layer(Extension(Action::ApproveVoid)),
        )
        .route(
            "/pos/orders/{id}/void/override",
            post(reverse).layer(Extension(Action::OverrideVoid)),
        )
        .route(
            "/pos/orders/{id}/refund/approve",
            post(reverse).layer(Extension(Action::ApproveRefund)),
        )
        .route(
            "/pos/orders/{id}/refund/override",
            post(reverse).layer(Extension(Action::OverrideRefund)),
        )
}

pub(super) fn payment_scope(
    user: &AuthUser,
    business: i64,
    permission: &str,
) -> Result<PosLocationScope, ApiError> {
    if business <= 0
        || user.business_id != business
        || user
            .effective_access
            .as_ref()
            .map(|access| access.business_id)
            != Some(business)
        || user
            .business
            .as_ref()
            .is_some_and(|tenant| tenant.id != business)
    {
        return Err(ApiError::permission_denied());
    }
    user.pos_location_scope(permission)
        .ok_or_else(ApiError::permission_denied)
}

async fn gift_payment(
    State(api): State<Api>,
    Extension(user): Extension<AuthUser>,
    Path(path): Path<String>,
    request: Request,
) -> Result<Response, Response> {
    use crate::domain::settlement::GiftPayment;
    use onion_platform::idempotency::{IDEMPOTENCY_HEADER, IDEMPOTENCY_MAX_LEN};
    use voxie_contracts::contracts::pos::orders::payments::v2::types::{
        SettleGiftPaymentRequest, SettleGiftPaymentResponse,
    };
    let business = api
        .business(
            &user,
            can_edit_items(&user) && user.has_app_permission(APP_POS, "pos:gift_cards:manage"),
        )
        .await?;
    let key = request
        .headers()
        .get(IDEMPOTENCY_HEADER)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.len() <= IDEMPOTENCY_MAX_LEN)
        .ok_or_else(|| {
            ApiError::new(
                StatusCode::PRECONDITION_REQUIRED,
                "Idempotency-Key required",
            )
            .into_response()
        })?
        .to_owned();
    let mut body: SettleGiftPaymentRequest = contract_body(request).await?;
    body.order_id = ContractChecks::default().positive_path_id("order_id", &path)?;
    let fail = |e| legacy::failure(e, "Failed to settle gift card payment");
    let scopes = [
        payment_scope(&user, business, "pos:orders:create").map_err(IntoResponse::into_response)?,
        payment_scope(&user, business, "pos:gift_cards:manage")
            .map_err(IntoResponse::into_response)?,
    ];
    let gift = GiftPayment::from_request(body, user.user_id, &key, scopes).map_err(fail)?;
    api.orders
        .pay(
            business,
            user.user_id,
            PaymentRequest::WithGift(&gift),
            api.observer.as_ref(),
        )
        .await
        .map_err(fail)?;
    Ok(json_response(
        StatusCode::OK,
        &SettleGiftPaymentResponse {
            order_id: gift.payment.order_id,
            message: "Payment processed".into(),
        },
    ))
}

async fn payment(
    State(api): State<Api>,
    Extension(user): Extension<AuthUser>,
    Path(path): Path<String>,
    request: Request,
) -> Result<Response, Response> {
    use voxie_contracts::contracts::pos::orders::payments::v1::types::{
        ProcessPaymentRequest, ProcessPaymentResponse,
    };
    let mut p: ProcessPaymentRequest = contract_body(request).await?;
    let mut checks = ContractChecks::default();
    p.order_id = checks.positive_path_id("order_id", &path)?;
    checks.required("payment_method", &p.payment_method);
    checks.required_positive_amount("amount_paid", p.amount_paid);
    if p.cash_amount.is_some() {
        checks.required_nonnegative("cash_amount", p.cash_amount)
    }
    for (key, lines) in [
        ("cash_tendered", &p.cash_tendered),
        ("change_given", &p.change_given),
    ] {
        checks.max_items(key, lines.len(), 10);
        for line in lines {
            let mut fields = ContractChecks::default();
            fields.length("currency", Some(&line.currency), 0, 10);
            fields.required_positive_amount("amount", Some(line.amount));
            fields.length("exchange_rate", line.exchange_rate.as_deref(), 0, 32);
            checks.nested(key, fields);
        }
    }
    checks.length(
        "order_exchange_rate",
        p.order_exchange_rate.as_deref(),
        0,
        32,
    );
    checks.finish()?;
    let business = api.business(&user, can_edit_items(&user)).await?;
    let scope =
        payment_scope(&user, business, "pos:orders:create").map_err(IntoResponse::into_response)?;
    let fail = |e| legacy::failure(e, "Failed to process payment");
    p.payment_method = stored_method(&p.payment_method).map_err(fail)?.into();
    api.orders
        .pay(
            business,
            user.user_id,
            PaymentRequest::Standard(&p, &scope),
            api.observer.as_ref(),
        )
        .await
        .map_err(fail)?;
    Ok(json_response(
        StatusCode::OK,
        &ProcessPaymentResponse {
            message: "Payment processed".into(),
        },
    ))
}

#[derive(serde::Deserialize, Default)]
#[serde(default)]
struct Approval {
    order_id: i64,
    reason: String,
    amount: f64,
}
#[derive(serde::Serialize)]
struct Receipt {
    refund_id: i64,
    message: &'static str,
}

async fn reverse(
    State(api): State<Api>,
    Extension(user): Extension<AuthUser>,
    Extension(action): Extension<Action>,
    Path(path): Path<String>,
    request: Request,
) -> Result<Response, Response> {
    use onion_platform::idempotency::{IDEMPOTENCY_HEADER, IDEMPOTENCY_MAX_LEN};
    use Action::*;
    let token = legacy::operator(&request);
    let key = request
        .headers()
        .get(IDEMPOTENCY_HEADER)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.len() <= IDEMPOTENCY_MAX_LEN)
        .map(str::to_owned);
    let permission = match action {
        Void => "pos:orders:void",
        Refund => "pos:orders:refund",
        ApproveVoid => "pos:orders:void:approve",
        OverrideVoid => "pos:orders:void:override",
        ApproveRefund => "pos:orders:refund:approve",
        OverrideRefund => "pos:orders:refund:override",
    };
    let mut checks = ContractChecks::default();
    let (reason, note, amount, cash) = match action {
        Void => {
            let req: VoidOrderRequest = contract_body(request).await?;
            (req.reason, req.note, None, None)
        }
        Refund => {
            let req: ProcessRefundRequest = contract_body(request).await?;
            (req.reason, req.note, req.amount, req.cash_amount)
        }
        _ => {
            let req: Approval = contract_body(request).await?;
            (req.reason, None, Some(req.amount), None)
        }
    };
    let parse = || {
        path.parse::<i64>()
            .ok()
            .filter(|n| *n > 0)
            .ok_or_else(|| ApiError::bad_request("Invalid order id").into_response())
    };
    let id = match action {
        Void | Refund => {
            let id = checks.positive_path_id("order_id", &path)?;
            if matches!(action, Refund) {
                checks.required_positive_amount("amount", amount);
                if cash.is_some() {
                    checks.required_nonnegative("cash_amount", cash)
                }
            }
            checks.required("reason", &reason);
            checks.length("note", note.as_deref(), 0, 1000);
            checks.finish()?;
            Some(id)
        }
        ApproveVoid | OverrideVoid => Some(parse()?),
        _ => None,
    };
    let business = api
        .business(
            &user,
            user.has_app_permission(APP_POS, permission) && user.has_any_app_scope(APP_POS),
        )
        .await?;
    let scope = payment_scope(&user, business, permission).map_err(IntoResponse::into_response)?;
    // A retried refund must not pay out twice, so the till names each one.
    if matches!(action, Refund | ApproveRefund | OverrideRefund) && key.is_none() {
        return Err(ApiError::new(
            StatusCode::PRECONDITION_REQUIRED,
            "Idempotency-Key required",
        )
        .into_response());
    }
    let id = match id {
        Some(id) => id,
        None => parse()?,
    };
    let approval = match action {
        ApproveVoid | ApproveRefund => "approved",
        OverrideVoid | OverrideRefund => "override",
        _ => "",
    };
    let refund = matches!(action, Refund | ApproveRefund | OverrideRefund);
    let internal = if refund {
        "Failed to process refund"
    } else {
        "Failed to void order"
    };
    let amount = amount.unwrap_or_default();
    if refund && amount <= 0.0 {
        return Err(ApiError::internal(internal).into_response());
    }
    let (reason, note) = clean_reason(&reason, note.as_deref().unwrap_or_default())
        .map_err(|e| legacy::failure(e, internal))?;
    let edit = Reversal {
        reason,
        note,
        refund: refund.then_some(crate::domain::settlement::Refund { amount, cash, key }),
        approval,
        scope,
    };
    let change = Change {
        business,
        id,
        user: &user,
        gate: &api.gate,
        token: &token,
        edit,
    };
    let result = api
        .orders
        .reverse(change, api.observer.as_ref())
        .await
        .map_err(|e| {
            if refund
                && !approval.is_empty()
                && !matches!(
                    e,
                    Failure::Actor(_)
                        | Failure::Conflict(_)
                        | Failure::ClosedSession
                        | Failure::RefundDrawer
                        | Failure::GiftRefund
                )
            {
                ApiError::internal(internal).into_response()
            } else {
                legacy::failure(e, internal)
            }
        })?;
    Ok(match result {
        None => json_response(
            StatusCode::OK,
            &VoidOrderResponse {
                message: "Order voided successfully".into(),
            },
        ),
        Some(refund_id) if approval.is_empty() => json_response(
            StatusCode::OK,
            &ProcessRefundResponse {
                refund_id,
                message: "Refund processed".into(),
            },
        ),
        Some(refund_id) => json_response(
            StatusCode::OK,
            &Receipt {
                refund_id,
                message: "Refund processed",
            },
        ),
    })
}
