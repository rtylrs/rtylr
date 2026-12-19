use super::*;
use voxie_contracts::contracts::pos::cash::v1::types::{
    CreateCurrencySwapRequest, CreateCurrencySwapResponse, CurrencySwap,
};

pub(super) async fn create(
    State(s): State<Arc<Register>>,
    Extension(u): Extension<AuthUser>,
    request: Request,
) -> Result<Response, Response> {
    let r: CreateCurrencySwapRequest = contract_body(request).await?;
    let mut checks = ContractChecks::default();
    if r.swap_key.is_none() {
        checks.required("swap_key", "")
    }
    checks.length("swap_key", r.swap_key.as_deref(), 8, 64);
    checks.required_positive("branch_id", r.branch_id);
    checks.required_positive("session_id", r.session_id);
    for (label, code, amount, rate) in [
        ("out", &r.out_currency, r.out_amount, &r.out_exchange_rate),
        ("in", &r.in_currency, r.in_amount, &r.in_exchange_rate),
    ] {
        let key = format!("{label}_currency");
        if code.is_none() {
            checks.required(&key, "")
        }
        checks.length(&key, code.as_deref(), 0, 10);
        checks.required_positive_amount(&format!("{label}_amount"), amount);
        checks.length(&format!("{label}_exchange_rate"), rate.as_deref(), 0, 32);
    }
    checks.length("reason", r.reason.as_deref(), 0, 2000);
    checks.length("operator_token", r.operator_token.as_deref(), 0, 4096);
    checks.finish()?;
    let business = s
        .tenant
        .resolve_business_id(u.business_id, u.user_id)
        .await
        .map_err(|_| ApiError::permission_denied().into_response())?;
    let amount = |v: Option<f64>| {
        CurrencyAmount::from_float64(v.unwrap_or_default()).map_err(|_| {
            ApiError::bad_request("Amount must have at most three decimal places").into_response()
        })
    };
    let out = amount(r.out_amount)?;
    let incoming = amount(r.in_amount)?;
    let at = domain::occurred(domain::text(&r.occurred_at))
        .map_err(|e| ApiError::bad_request(e).into_response())?;
    let change = Change {
        business,
        user: &u,
        id: 0,
        edit: (),
        gate: &s.gate,
        token: domain::text(&r.operator_token),
    };
    let actor = onion_pos_orders::api::register_actor(
        &s.orders,
        change,
        r.branch_id.unwrap_or_default(),
        at,
    )
    .await?;
    let key = domain::text(&r.swap_key);
    if !(8..=64).contains(&key.len()) {
        return Err(failure(Failure::Invalid));
    }
    let leg = |kind: &str, code: Option<String>, rate, amount| -> Result<_, Response> {
        if domain::text(&code).is_empty() {
            return Err(failure(Failure::Invalid));
        }
        let input = Input {
            r#type: Some(kind.into()),
            branch_id: r.branch_id,
            terminal_id: r.terminal_id,
            session_id: r.session_id,
            reason: r.reason.clone(),
            currency: code,
            exchange_rate: rate,
            ..Default::default()
        };
        let who = onion_pos_orders::application::resume::Actor {
            employee: actor.employee,
            roster: actor.roster,
        };
        let mut e = domain::draft(input, business, u.user_id, who, amount, at).map_err(failure)?;
        e.swap_key = Some(key.into());
        Ok((e, amount))
    };
    let legs = [
        leg("swap_out", r.out_currency, r.out_exchange_rate, out)?,
        leg("swap_in", r.in_currency, r.in_exchange_rate, incoming)?,
    ];
    if legs[0].0.currency == legs[1].0.currency {
        return Err(
            ApiError::bad_request("A currency swap needs two different currencies").into_response(),
        );
    }
    let ([out, incoming], duplicate) =
        infrastructure::swap(&s.ledger.0, legs, at)
            .await
            .map_err(|e| match e {
                Failure::Storage | Failure::Duplicate => {
                    ApiError::internal("Failed to record currency swap").into_response()
                }
                other => failure(other),
            })?;
    if !duplicate {
        s.orders
            .backplane
            .invalidate(&[format!("cache:pos_cash_movements:{business}:*")])
            .await;
    }
    history::swapped(&s.ledger.0, &out, &incoming)
        .await
        .map_err(|_| ApiError::internal("Failed to record the entry in History").into_response())?;
    let swap = CurrencySwap {
        swap_key: key.into(),
        out_leg: Some(Box::new(out)),
        in_leg: Some(Box::new(incoming)),
    };
    Ok(json_response(
        StatusCode::OK,
        &CreateCurrencySwapResponse {
            swap: Some(Box::new(swap)),
            duplicate,
        },
    ))
}
