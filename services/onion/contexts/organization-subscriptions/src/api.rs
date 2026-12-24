use std::sync::Arc;

use axum::extract::{RawQuery, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use chrono::{NaiveDate, NaiveDateTime};
use onion_platform::auth::AuthUser;
use onion_platform::http::{
    contract_body, first_query_value, json_response, onekit_error_response,
};
use voxie_contracts::contracts::hub::subscription::v1::types as wire;

use crate::application::SubscriptionService;
use crate::domain::{
    BillingDetail, BillingHistoryMonth, BillingLineItem, Plan, Subscription, SubscriptionError,
};

const PERMISSION_DENIED: &str = "You don't have permission to access this resource";

pub fn router(service: Arc<SubscriptionService>) -> Router {
    Router::new()
        .route(
            "/hub/subscription/v1/my",
            get(get_my_subscription).post(upsert_subscription),
        )
        .route("/hub/subscription/v1/plans", get(list_plans))
        .route("/hub/subscription/v1/billing", get(get_billing_detail))
        .route(
            "/hub/subscription/v1/billing/history",
            get(get_billing_history),
        )
        .with_state(service)
}

fn permission_denied() -> Response {
    onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED)
}

fn can_view_billing(user: &AuthUser) -> bool {
    user.is_business_admin()
        || user.has_dashboard_permission("hub:billing:view")
        || user.has_dashboard_permission("hub:billing:manage")
}

async fn get_my_subscription(
    State(service): State<Arc<SubscriptionService>>,
    auth_user: Option<Extension<AuthUser>>,
) -> Response {
    let Some(Extension(auth_user)) = auth_user else {
        return permission_denied();
    };
    if auth_user.business_id <= 0 {
        return json_response(StatusCode::OK, &wire::GetMySubscriptionResponse::default());
    }
    match service.get_my_subscription(auth_user.business_id).await {
        Ok(sub) => {
            let mut payload = to_proto_subscription(&sub);
            if !can_view_billing(&auth_user) {
                payload.paddle_subscription_id.clear();
            }
            json_response(
                StatusCode::OK,
                &wire::GetMySubscriptionResponse {
                    subscription: Some(Box::new(payload)),
                },
            )
        }
        Err(SubscriptionError::SubscriptionNotFound) => {
            json_response(StatusCode::OK, &wire::GetMySubscriptionResponse::default())
        }
        Err(_) => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to get subscription",
        ),
    }
}

async fn list_plans(
    State(service): State<Arc<SubscriptionService>>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let region = first_query_value(raw_query.as_deref(), "region").unwrap_or_default();
    match service.list_plans_for_region(&region).await {
        Ok(plans) => json_response(
            StatusCode::OK,
            &wire::ListPlansResponse {
                plans: plans.iter().map(to_proto_plan).collect(),
            },
        ),
        Err(_) => onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to list plans"),
    }
}

async fn get_billing_detail(
    State(service): State<Arc<SubscriptionService>>,
    auth_user: Option<Extension<AuthUser>>,
) -> Response {
    let Some(Extension(auth_user)) = auth_user else {
        return permission_denied();
    };
    if !can_view_billing(&auth_user) {
        return permission_denied();
    }
    if auth_user.business_id <= 0 {
        return json_response(StatusCode::OK, &wire::GetBillingDetailResponse::default());
    }
    match service.get_billing_detail(auth_user.business_id).await {
        Ok(detail) => json_response(
            StatusCode::OK,
            &wire::GetBillingDetailResponse {
                billing: Some(Box::new(to_proto_billing_detail(&detail))),
            },
        ),
        Err(_) => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to get billing detail",
        ),
    }
}

async fn get_billing_history(
    State(service): State<Arc<SubscriptionService>>,
    auth_user: Option<Extension<AuthUser>>,
) -> Response {
    let Some(Extension(auth_user)) = auth_user else {
        return permission_denied();
    };
    if !can_view_billing(&auth_user) {
        return permission_denied();
    }
    if auth_user.business_id <= 0 {
        return json_response(StatusCode::OK, &wire::GetBillingHistoryResponse::default());
    }
    match service.get_billing_history(auth_user.business_id, 12).await {
        Ok(months) => json_response(
            StatusCode::OK,
            &wire::GetBillingHistoryResponse {
                history: months.iter().map(to_proto_billing_history_month).collect(),
            },
        ),
        Err(_) => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to get billing history",
        ),
    }
}

async fn upsert_subscription(
    State(service): State<Arc<SubscriptionService>>,
    auth_user: Option<Extension<AuthUser>>,
    request: Request,
) -> Response {
    let req: wire::UpsertSubscriptionRequest = match contract_body(request).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    let Some(Extension(auth_user)) = auth_user else {
        return permission_denied();
    };
    if auth_user.user_id <= 0 || auth_user.business_id <= 0 || !auth_user.is_console_admin() {
        return permission_denied();
    }
    let plan_slug = req.plan_slug.trim();
    if plan_slug.is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "plan_slug is required");
    }
    match service
        .upsert_subscription(auth_user.business_id, plan_slug)
        .await
    {
        Ok(()) => json_response(
            StatusCode::OK,
            &wire::UpsertSubscriptionResponse {
                message: "Subscription updated".to_string(),
            },
        ),
        Err(SubscriptionError::PlanNotFound) => {
            onekit_error_response(StatusCode::NOT_FOUND, "Plan not found")
        }
        Err(_) => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to update subscription",
        ),
    }
}

fn format_datetime(value: NaiveDateTime) -> String {
    value.format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

fn format_optional_datetime(value: Option<NaiveDateTime>) -> Option<String> {
    value.map(format_datetime)
}

fn format_date(value: NaiveDate) -> String {
    format!("{}T00:00:00Z", value.format("%Y-%m-%d"))
}

fn format_optional_date(value: Option<NaiveDate>) -> Option<String> {
    value.map(format_date)
}

fn to_proto_subscription(sub: &Subscription) -> wire::Subscription {
    wire::Subscription {
        id: sub.id,
        plan_name: sub.plan_name.clone(),
        plan_slug: sub.plan_slug.clone(),
        apps: sub.apps.clone(),
        price_per_seat_cents: sub.price_per_seat_cents as i32,
        status: sub.status.clone(),
        is_granted: sub.is_granted,
        seat_count: sub.seat_count as i32,
        included_seat_limit: sub.included_seat_limit as i32,
        included_seat_count: sub.included_seat_count as i32,
        billable_seat_count: sub.billable_seat_count as i32,
        grant_expires_at: format_optional_datetime(sub.grant_expires_at),
        trial_ends_at: format_optional_datetime(sub.trial_ends_at),
        next_billing_date: format_optional_date(sub.next_billing_date),
        paddle_subscription_id: sub.paddle_subscription_id.clone(),
    }
}

fn to_proto_plan(plan: &Plan) -> wire::Plan {
    wire::Plan {
        id: plan.id,
        name: plan.name.clone(),
        slug: plan.slug.clone(),
        apps: plan.apps.clone(),
        price_per_seat_cents: plan.price_per_seat_cents as i32,
        annual_price_per_seat_cents: plan.annual_price_per_seat_cents as i32,
        trial_days: plan.trial_days as i32,
        tagline: plan.tagline.clone(),
        max_seats: plan.max_seats.map(|value| value as i32),
        max_locations: plan.max_locations.map(|value| value as i32),
        ai_credits_per_month: plan.ai_credits_per_month as i32,
        features: plan.features.clone(),
        tier_order: plan.tier_order as i32,
        is_solo: plan.is_solo,
        is_featured: plan.is_featured,
        is_active: plan.is_active,
        currency: plan.currency.clone(),
        region: plan.region.clone(),
    }
}

fn to_proto_billing_detail(detail: &BillingDetail) -> wire::BillingDetail {
    wire::BillingDetail {
        billing_month: format_date(detail.billing_month),
        next_billing_date: format_optional_date(detail.next_billing_date),
        line_items: detail
            .line_items
            .iter()
            .map(to_proto_billing_line_item)
            .collect(),
        total_cents: detail.total_cents as i32,
        plan_name: detail.plan_name.clone(),
        price_per_seat_cents: detail.price_per_seat_cents as i32,
        current_seat_count: detail.current_seat_count as i32,
        included_seat_limit: detail.included_seat_limit as i32,
        included_seat_count: detail.included_seat_count as i32,
        billable_seat_count: detail.billable_seat_count as i32,
        seat_discount_cents: detail.seat_discount_cents as i32,
        status: detail.status.clone(),
        is_granted: detail.is_granted,
        grant_expires_at: format_optional_datetime(detail.grant_expires_at),
        trial_ends_at: format_optional_datetime(detail.trial_ends_at),
        paddle_subscription_id: detail.paddle_subscription_id.clone(),
    }
}

fn to_proto_billing_history_month(month: &BillingHistoryMonth) -> wire::BillingHistoryMonth {
    wire::BillingHistoryMonth {
        month: format_date(month.month),
        total_cents: month.total_cents as i32,
        line_items: month
            .line_items
            .iter()
            .map(to_proto_billing_line_item)
            .collect(),
        status: month.status.clone(),
    }
}

fn to_proto_billing_line_item(item: &BillingLineItem) -> wire::BillingLineItem {
    wire::BillingLineItem {
        period_start: format_datetime(item.period_start),
        period_end: format_optional_datetime(item.period_end),
        seat_count: item.seat_count as i32,
        included_seat_limit: item.included_seat_limit as i32,
        included_seat_count: item.included_seat_count as i32,
        billable_seat_count: item.billable_seat_count as i32,
        included_cents: item.included_cents as i32,
        price_per_seat_cents: item.price_per_seat_cents as i32,
        amount_cents: item.amount_cents as i32,
        r#type: item.r#type.clone(),
        description: item.description.clone(),
        is_granted: item.is_granted,
        grant_expires_at: format_optional_datetime(item.grant_expires_at),
        addon_id: item.addon_id.clone(),
        quantity: item.quantity as i32,
        unit_price_cents: item.unit_price_cents as i32,
    }
}
