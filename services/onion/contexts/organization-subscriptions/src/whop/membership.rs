use super::*;

pub(super) async fn action(
    State(state): State<Billing>,
    Extension(user): Extension<AuthUser>,
    request: Request,
) -> Response {
    if user.user_id <= 0
        || user.business_id <= 0
        || !(user.is_business_admin() || user.has_dashboard_permission("hub:billing:manage"))
    {
        return onekit_error_response(Code::FORBIDDEN, "Billing management required");
    }
    let input = match contract_body(request).await {
        Ok(v) => v,
        Err(r) => return r,
    };
    match manage(&state, user.business_id, input).await {
        Ok(result) => json_response(Code::OK, &result),
        Err(code) => onekit_error_response(code, "Membership action unavailable"),
    }
}

fn valid_id(id: &str, prefix: &str) -> bool {
    id.len() <= 100
        && id
            .strip_prefix(prefix)
            .is_some_and(|s| !s.is_empty() && s.bytes().all(|c| c.is_ascii_alphanumeric()))
}

async fn outstanding(api: &Whop, id: &str) -> Result<Option<(String, String)>, Code> {
    let path = format!(
        "payments?account_id={}&membership_id={id}&status=open&first=10",
        api.account
    );
    let list = api
        .request(Method::GET, &path, "", Value::Null)
        .await
        .map_err(|_| Code::BAD_GATEWAY)?;
    let mut candidates = list["data"]
        .as_array()
        .ok_or(Code::BAD_GATEWAY)?
        .iter()
        .filter(|p| {
            p["account_id"] == api.account
                && p["membership_id"] == id
                && p["status"] == "open"
                && p["retryable"] == true
                && matches!(
                    p["billing_reason"].as_str(),
                    Some("subscription_cycle" | "subscription")
                )
        });
    let Some(p) = candidates.next() else {
        return Ok(None);
    };
    if candidates.next().is_some() {
        return Ok(None);
    }
    let payment = p["id"]
        .as_str()
        .filter(|s| valid_id(s, "pay_"))
        .ok_or(Code::BAD_GATEWAY)?;
    let amount = p["total"]["amount"].as_str().ok_or(Code::BAD_GATEWAY)?;
    let currency = p["total"]["currency"].as_str().ok_or(Code::BAD_GATEWAY)?;
    Ok(Some((
        payment.to_owned(),
        format!("{} {amount}", currency.to_uppercase()),
    )))
}

async fn manage(
    state: &Billing,
    business: i64,
    input: wire::MembershipActionRequest,
) -> Result<wire::MembershipActionResponse, Code> {
    let id = &input.membership_id;
    if !valid_id(id, "mem_") {
        return Err(Code::BAD_REQUEST);
    }
    let linked = sqlx::query_scalar::<_, String>(
        "SELECT c.membership_id FROM whop_checkouts c JOIN subscriptions s
        ON s.business_id=c.business_id AND BINARY s.whop_membership_id=c.membership_id
        WHERE s.business_id=? AND c.membership_id=?",
    )
    .bind(business)
    .bind(id)
    .fetch_optional(&state.pool)
    .await
    .map_err(|_| Code::INTERNAL_SERVER_ERROR)?;
    if linked.is_none() {
        return Err(Code::FORBIDDEN);
    }
    let api = state.provider.as_ref().ok_or(Code::SERVICE_UNAVAILABLE)?;
    let path = format!("memberships/{id}");
    let mut m = api
        .request(Method::GET, &path, "", Value::Null)
        .await
        .map_err(|_| Code::BAD_GATEWAY)?;
    if m["account"]["id"] != api.account || m["id"] != *id {
        return Err(Code::BAD_GATEWAY);
    }
    let mut retry = None;
    match input.action.as_str() {
        "details" => {
            if m["status"] == "past_due" {
                retry = outstanding(api, id).await?
            }
        }
        "cancel" | "undo" if m["status"] == "active" => {
            let cancel = input.action == "cancel";
            if m["cancel_at_period_end"] != cancel {
                m = api
                    .request(
                        Method::PATCH,
                        &path,
                        "",
                        json!({"cancel_at_period_end":cancel}),
                    )
                    .await
                    .map_err(|_| Code::BAD_GATEWAY)?;
                if m["account"]["id"] != api.account
                    || m["id"] != *id
                    || m["cancel_at_period_end"] != cancel
                {
                    return Err(Code::BAD_GATEWAY);
                }
            }
        }
        "retry" if m["status"] == "past_due" => {
            let (payment, amount) = outstanding(api, id).await?.ok_or(Code::CONFLICT)?;
            if input.payment_id.as_ref() != Some(&payment)
                || input.retry_amount.as_ref() != Some(&amount)
            {
                return Err(Code::CONFLICT);
            }
            api.request(
                Method::POST,
                &format!("payments/{payment}/retry"),
                &format!("rtylr-retry-{payment}"),
                Value::Null,
            )
            .await
            .map_err(|_| Code::BAD_GATEWAY)?;
        }
        _ => return Err(Code::CONFLICT),
    }
    if let Some(changed) = apply(&state.pool, &m)
        .await
        .map_err(|_| Code::INTERNAL_SERVER_ERROR)?
    {
        state.access.invalidate_billing(changed).await;
    }
    let (retry_payment_id, retry_amount) = retry.unwrap_or_default();
    let mut seat_checkout_url = String::new();
    let mut seat_amount = String::new();
    if m["status"] == "active" && m["cancel_at_period_end"] == false {
        if let Some((url,amount,target))=sqlx::query_as::<_,(String,i64,i32)>("SELECT o.purchase_url,o.amount_cents,o.target FROM whop_seat_orders o JOIN whop_seat_sync s USING(membership_id,revision) WHERE o.membership_id=? AND o.payment_id IS NULL AND o.period_end=? AND o.period_end>UTC_TIMESTAMP(6)")
            .bind(id).bind(super::timestamp(&m["current_period_end"])).fetch_optional(&state.pool).await.map_err(|_|Code::INTERNAL_SERVER_ERROR)?{
            let seats=state.service.current_active_seat_count(business).await.map_err(|_|Code::SERVICE_UNAVAILABLE)?;
            if seats==i64::from(target)+crate::domain::FREE_INCLUDED_SEAT_LIMIT {
                seat_checkout_url=url;
                seat_amount=format!("${}.{:02} USD",amount/100,amount%100);
            }
        }
    }
    Ok(wire::MembershipActionResponse {
        seat_checkout_url,
        seat_amount,
        manage_url: m["manage_url"].as_str().unwrap_or_default().into(),
        cancel_at_period_end: m["cancel_at_period_end"] == true,
        current_period_end: m["current_period_end"].as_str().unwrap_or_default().into(),
        retry_payment_id,
        retry_amount,
        status: m["status"].as_str().unwrap_or_default().into(),
    })
}
