use crate::{application::Pager, domain::PagerError};
use axum::{
    extract::{Path, State},
    http::StatusCode,
    middleware::from_fn_with_state,
    response::Response,
    routing::get,
    Router,
};
use onion_platform::{
    http::{json_response, ContractChecks},
    rate_limit::{contract_meta_rate_limits, enforce, meta_rate_limit_middleware, RouteLimit},
};
use std::{sync::Arc, time::Duration};
use voxie_contracts::contracts::pager::v1::types::{
    DayCount, GetPublicVenueResponse, GetPushKeyResponse, GetSettingsResponse, GetStatsRequest,
    GetStatsResponse,
};

pub fn staff_router(service: Pager) -> Router {
    Router::new()
        .route("/pager/v1/settings", get(settings).put(update))
        .route("/pager/v1/stats", get(stats))
        .route("/pager/v1/tickets", get(board))
        .route("/pager/v1/tickets/{id}/ready", axum::routing::post(ready))
        .route("/pager/v1/tickets/{id}/undo", axum::routing::post(undo))
        .route(
            "/pager/v1/tickets/{id}/collect",
            axum::routing::post(collect),
        )
        .route(
            "/pager/v1/tickets/{id}/order-status",
            axum::routing::post(order_status),
        )
        .route(
            "/pager/v1/orders/{order_id}/ticket",
            axum::routing::post(counter),
        )
        .route("/pager/v1/tickets/{id}/remind", axum::routing::post(remind))
        .route("/pager/v1/tickets/{id}/label", axum::routing::post(label))
        .route("/pager/v1/tickets/{id}/eta", axum::routing::post(eta))
        .route("/pager/v1/busy", axum::routing::post(busy))
        .with_state(service)
}

fn timestamp(value: Option<chrono::NaiveDateTime>) -> String {
    value
        .map(|date| date.format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string())
        .unwrap_or_default()
}

macro_rules! transition {
    ($handler:ident,$action:ident,$input:ident,$output:ident) => {
        async fn $handler(
            State(service): State<Pager>,
            axum::Extension(user): axum::Extension<onion_platform::auth::AuthUser>,
            Path(id): Path<String>,
            request: axum::extract::Request,
        ) -> Result<Response, Response> {
            use voxie_contracts::contracts::pager::v1::types::{$input, $output};
            let mut body: $input = onion_platform::http::contract_body(request).await?;
            let mut checks = ContractChecks::default();
            body.id = checks.positive_path_id("id", &id)?;
            checks.finish_with(validation_error)?;
            let ticket = service
                .transition(&user, body.id, crate::domain::ticket::Action::$action)
                .await
                .map_err(pager_error)?;
            Ok(json_response(
                StatusCode::OK,
                &$output {
                    ticket: Some(Box::new(wire_ticket(ticket))),
                },
            ))
        }
    };
}
transition!(ready, Ready, MarkReadyRequest, MarkReadyResponse);
transition!(undo, Undo, UndoReadyRequest, UndoReadyResponse);
transition!(
    collect,
    Collect,
    CollectTicketRequest,
    CollectTicketResponse
);

async fn counter(
    State(service): State<Pager>,
    axum::Extension(user): axum::Extension<onion_platform::auth::AuthUser>,
    Path(id): Path<String>,
    request: axum::extract::Request,
) -> Result<Response, Response> {
    use voxie_contracts::contracts::pager::v1::types::{
        OpenOrderTicketRequest, OpenOrderTicketResponse,
    };
    let mut body: OpenOrderTicketRequest = onion_platform::http::contract_body(request).await?;
    let mut checks = ContractChecks::default();
    body.order_id = checks.positive_path_id("order_id", &id)?;
    checks.finish_with(validation_error)?;
    let ticket = service
        .counter(&user, body.order_id)
        .await
        .map_err(pager_error)?;
    Ok(json_response(
        StatusCode::OK,
        &OpenOrderTicketResponse {
            public_token: ticket.token.clone(),
            ticket: Some(Box::new(wire_ticket(ticket))),
        },
    ))
}

async fn order_status(
    State(service): State<Pager>,
    axum::Extension(user): axum::Extension<onion_platform::auth::AuthUser>,
    Path(id): Path<String>,
    request: axum::extract::Request,
) -> Result<Response, Response> {
    use voxie_contracts::contracts::pager::v1::types::{
        SetOrderStatusRequest, SetOrderStatusResponse,
    };
    let mut body: SetOrderStatusRequest = onion_platform::http::contract_body(request).await?;
    let mut checks = ContractChecks::default();
    body.id = checks.positive_path_id("id", &id)?;
    checks.required("status", &body.status);
    checks.length("status", Some(&body.status), 1, 16);
    checks.length("reason", body.reason.as_deref(), 0, 120);
    checks.finish_with(validation_error)?;
    let ticket = service
        .order_status(
            &user,
            body.id,
            &body.status,
            body.reason.as_deref().unwrap_or_default(),
        )
        .await
        .map_err(pager_error)?;
    Ok(json_response(
        StatusCode::OK,
        &SetOrderStatusResponse {
            ticket: Some(Box::new(wire_ticket(ticket))),
        },
    ))
}

async fn remind(
    State(service): State<Pager>,
    axum::Extension(user): axum::Extension<onion_platform::auth::AuthUser>,
    Path(id): Path<String>,
    request: axum::extract::Request,
) -> Result<Response, Response> {
    use voxie_contracts::contracts::pager::v1::types::{RemindTicketRequest, RemindTicketResponse};
    let mut body: RemindTicketRequest = onion_platform::http::contract_body(request).await?;
    let mut checks = ContractChecks::default();
    body.id = checks.positive_path_id("id", &id)?;
    checks.finish_with(validation_error)?;
    let ticket = service.remind(&user, body.id).await.map_err(pager_error)?;
    Ok(json_response(
        StatusCode::OK,
        &RemindTicketResponse {
            ticket: Some(Box::new(wire_ticket(ticket))),
        },
    ))
}

async fn label(
    State(service): State<Pager>,
    axum::Extension(user): axum::Extension<onion_platform::auth::AuthUser>,
    Path(id): Path<String>,
    request: axum::extract::Request,
) -> Result<Response, Response> {
    use voxie_contracts::contracts::pager::v1::types::{LabelTicketRequest, LabelTicketResponse};
    let mut body: LabelTicketRequest = onion_platform::http::contract_body(request).await?;
    let mut checks = ContractChecks::default();
    body.id = checks.positive_path_id("id", &id)?;
    checks.required("label", &body.label);
    checks.length("label", Some(&body.label), 1, 64);
    checks.range("prep_minutes", body.prep_minutes, 0, 120);
    checks.finish_with(validation_error)?;
    let t = service
        .label(&user, body.id, &body.label, body.prep_minutes)
        .await
        .map_err(pager_error)?;
    Ok(json_response(
        StatusCode::OK,
        &LabelTicketResponse {
            ticket: Some(Box::new(wire_ticket(t))),
        },
    ))
}

async fn eta(
    State(service): State<Pager>,
    axum::Extension(user): axum::Extension<onion_platform::auth::AuthUser>,
    Path(id): Path<String>,
    request: axum::extract::Request,
) -> Result<Response, Response> {
    use voxie_contracts::contracts::pager::v1::types::{SetTicketEtaRequest, SetTicketEtaResponse};
    let mut body: SetTicketEtaRequest = onion_platform::http::contract_body(request).await?;
    let mut checks = ContractChecks::default();
    body.id = checks.positive_path_id("id", &id)?;
    checks.range("minutes", Some(body.minutes), 1, 120);
    checks.finish_with(validation_error)?;
    let t = service
        .eta(&user, body.id, body.minutes)
        .await
        .map_err(pager_error)?;
    Ok(json_response(
        StatusCode::OK,
        &SetTicketEtaResponse {
            ticket: Some(Box::new(wire_ticket(t))),
        },
    ))
}

fn wire_ticket(
    t: crate::domain::ticket::Ticket,
) -> voxie_contracts::contracts::pager::v1::types::Ticket {
    voxie_contracts::contracts::pager::v1::types::Ticket {
        id: t.id,
        code: t.shown_code(),
        label: t.label,
        label_kind: t.kind,
        status: t.status,
        created_at: timestamp(Some(t.created)),
        ready_at: timestamp(t.ready),
        reminded_at: timestamp(t.reminded),
        acknowledged_at: timestamp(t.acknowledged),
        expected_ready_at: timestamp(t.expected),
        phone_seen_at: timestamp(t.seen),
        push_on: t.push,
        order_id: t.order,
        order_status: t.order_status,
        source: t.source,
        alert_at: timestamp(t.alert),
        cancel_reason: t.cancel_reason,
    }
}

async fn board(
    State(service): State<Pager>,
    axum::Extension(user): axum::Extension<onion_platform::auth::AuthUser>,
) -> Result<Response, Response> {
    use voxie_contracts::contracts::pager::v1::types::ListTicketsResponse;
    let (tickets, settings, now) = service.board(&user).await.map_err(pager_error)?;
    Ok(json_response(
        StatusCode::OK,
        &ListTicketsResponse {
            tickets: tickets.into_iter().map(wire_ticket).collect(),
            server_time: timestamp(Some(now)),
            can_manage_orders: crate::application::can_manage_orders(&user),
            busy_extra_minutes: settings.busy_extra_minutes.into(),
            busy_until: timestamp(settings.busy_until),
        },
    ))
}

async fn update(
    State(service): State<Pager>,
    axum::Extension(user): axum::Extension<onion_platform::auth::AuthUser>,
    request: axum::extract::Request,
) -> Result<Response, Response> {
    use voxie_contracts::contracts::pager::v1::types::UpdateSettingsResponse;
    let body: voxie_contracts::contracts::pager::v1::types::UpdateSettingsRequest =
        onion_platform::http::contract_body(request).await?;
    let mut checks = ContractChecks::default();
    checks.length("review_url", body.review_url.as_deref(), 0, 500);
    checks.range("prep_minutes", body.prep_minutes, 0, 120);
    checks.length("ringtone", body.ringtone.as_deref(), 0, 16);
    checks.length("menu_order_types", body.menu_order_types.as_deref(), 0, 64);
    checks.range("orders_per_15min", body.orders_per_15min, 0, 50);
    checks.range("busy_extra_minutes", body.busy_extra_minutes, 0, 20);
    checks.range("busy_for_minutes", body.busy_for_minutes, 0, 60);
    checks.finish_with(validation_error)?;
    let s = service.update(&user, body).await.map_err(pager_error)?;
    Ok(json_response(
        StatusCode::OK,
        &UpdateSettingsResponse {
            enabled: s.enabled,
            label_mode: s.label_mode,
            review_url: s.review_url,
            prep_minutes: s.prep_minutes.into(),
            customer_numbers: s.customer_numbers,
            ringtone: s.ringtone,
            menu_orders: s.menu_orders,
            menu_order_types: s.menu_order_types,
            counter_orders: s.counter_orders,
            orders_per_15min: s.orders_per_15min.into(),
            busy_extra_minutes: s.busy_extra_minutes.into(),
            busy_until: timestamp(s.busy_until),
        },
    ))
}

async fn busy(
    State(service): State<Pager>,
    axum::Extension(user): axum::Extension<onion_platform::auth::AuthUser>,
    request: axum::extract::Request,
) -> Result<Response, Response> {
    use voxie_contracts::contracts::pager::v1::types::{SetBusyModeRequest, SetBusyModeResponse};
    let body: SetBusyModeRequest = onion_platform::http::contract_body(request).await?;
    let mut checks = ContractChecks::default();
    checks.range("extra_minutes", Some(body.extra_minutes), 0, 20);
    checks.finish_with(validation_error)?;
    let settings = service
        .busy(&user, body.extra_minutes, body.for_minutes)
        .await
        .map_err(pager_error)?;
    Ok(json_response(
        StatusCode::OK,
        &SetBusyModeResponse {
            busy_extra_minutes: settings.busy_extra_minutes.into(),
            busy_until: timestamp(settings.busy_until),
        },
    ))
}

async fn stats(
    State(service): State<Pager>,
    axum::Extension(user): axum::Extension<onion_platform::auth::AuthUser>,
    axum::extract::RawQuery(raw): axum::extract::RawQuery,
) -> Result<Response, Response> {
    let request = GetStatsRequest {
        days: raw
            .as_deref()
            .map(|q| onion_platform::http::parse_query_i32(Some(q), "days"))
            .transpose()?,
    };
    let s = service
        .stats(&user, request.days.unwrap_or_default())
        .await
        .map_err(pager_error)?;
    Ok(json_response(
        StatusCode::OK,
        &GetStatsResponse {
            days: s.period.days,
            timezone: s.period.zone.to_string(),
            orders: s.daily.iter().sum(),
            ready_orders: s.ready,
            avg_wait_seconds: s.average,
            median_wait_seconds: s.median,
            longest_wait_seconds: s.longest,
            by_hour: s.hourly.to_vec(),
            by_day: s
                .period
                .start
                .iter_days()
                .zip(s.daily)
                .map(|(date, orders)| DayCount {
                    date: date.to_string(),
                    orders,
                })
                .collect(),
        },
    ))
}

async fn settings(
    State(service): State<Pager>,
    axum::Extension(user): axum::Extension<onion_platform::auth::AuthUser>,
) -> Response {
    let s = match service.settings(&user).await {
        Ok(settings) => settings,
        Err(error) => return pager_error(error),
    };
    json_response(
        StatusCode::OK,
        &GetSettingsResponse {
            enabled: s.enabled,
            label_mode: s.label_mode,
            review_url: s.review_url,
            prep_minutes: s.prep_minutes.into(),
            customer_numbers: s.customer_numbers,
            ringtone: s.ringtone,
            menu_orders: s.menu_orders,
            menu_order_types: s.menu_order_types,
            counter_orders: s.counter_orders,
            orders_per_15min: s.orders_per_15min.into(),
            busy_extra_minutes: s.busy_extra_minutes.into(),
            busy_until: timestamp(s.busy_until),
        },
    )
}

async fn push_key(State(service): State<Pager>) -> Response {
    json_response(
        StatusCode::OK,
        &GetPushKeyResponse {
            public_key: service.push_key,
        },
    )
}

pub fn public_router(service: Pager) -> Router {
    Router::new()
        .route(
            "/pager/v1/public/venues/{slug}/join",
            axum::routing::post(join),
        )
        .route(
            "/pager/v1/public/venues/{slug}/scan",
            axum::routing::post(scan),
        )
        // The legacy scanBudget limits scan/join per venue to 20 over 15 minutes on
        // top of the contract's per-minute @meta budget.
        .route_layer(from_fn_with_state(
            Arc::new(RouteLimit::new(20, Duration::from_secs(900))),
            enforce,
        ))
        .route("/pager/v1/public/venues/{slug}", get(venue))
        .route(
            "/pager/v1/public/tickets/{public_token}/push",
            axum::routing::post(subscribe),
        )
        .route("/pager/v1/public/tickets/{public_token}", get(view))
        .route(
            "/pager/v1/public/tickets/{public_token}/acknowledge",
            axum::routing::post(acknowledge),
        )
        .route("/pager/v1/public/push-key", get(push_key))
        .layer(from_fn_with_state(
            Arc::new(contract_meta_rate_limits()),
            meta_rate_limit_middleware,
        ))
        .with_state(service)
}

#[derive(serde::Serialize)]
struct ErrorBody {
    message: &'static str,
    code: &'static str,
}

#[derive(serde::Serialize)]
struct ValidationErrorBody {
    code: &'static str,
    message: String,
    violations: Vec<String>,
}

async fn view(
    State(service): State<Pager>,
    Path(token): Path<String>,
) -> Result<Response, Response> {
    use voxie_contracts::contracts::pager::v1::types::GetPublicTicketResponse;
    let view = service.view(&token).await.map_err(pager_error)?;
    let t = wire_ticket(view.ticket);
    Ok(json_response(
        StatusCode::OK,
        &GetPublicTicketResponse {
            label: t.label,
            label_kind: t.label_kind,
            code: t.code,
            status: t.status,
            venue_name: view.name,
            venue_logo_url: view.logo,
            ahead: view.ahead,
            ready_at: t.ready_at,
            reminded_at: t.reminded_at,
            acknowledged_at: t.acknowledged_at,
            expected_ready_at: t.expected_ready_at,
            review_url: view.settings.review_url,
            ringtone: view.settings.ringtone,
            server_time: timestamp(Some(view.now)),
            order_status: t.order_status,
            source: t.source,
            alert_at: t.alert_at,
            cancel_reason: t.cancel_reason,
        },
    ))
}
async fn subscribe(
    State(service): State<Pager>,
    Path(token): Path<String>,
    request: axum::extract::Request,
) -> Result<Response, Response> {
    use voxie_contracts::contracts::pager::v1::types::{
        SubscribePushRequest, SubscribePushResponse,
    };
    let body: SubscribePushRequest = onion_platform::http::contract_body(request).await?;
    let mut checks = ContractChecks::default();
    for (key, value, max) in [
        ("endpoint", &body.endpoint, 1024),
        ("p256dh", &body.p256dh, 128),
        ("auth", &body.auth, 64),
    ] {
        checks.required(key, value);
        checks.length(key, Some(value), 1, max);
    }
    checks.finish_with(validation_error)?;
    service
        .subscribe(
            &token,
            onion_platform::webpush::Subscription {
                endpoint: body.endpoint,
                p256dh: body.p256dh,
                auth: body.auth,
            },
        )
        .await
        .map_err(pager_error)?;
    Ok(json_response(StatusCode::OK, &SubscribePushResponse {}))
}

async fn acknowledge(
    State(service): State<Pager>,
    Path(token): Path<String>,
    request: axum::extract::Request,
) -> Result<Response, Response> {
    use voxie_contracts::contracts::pager::v1::types::{
        AcknowledgeTicketRequest, AcknowledgeTicketResponse,
    };
    let mut body: AcknowledgeTicketRequest = onion_platform::http::contract_body(request).await?;
    body.public_token = token;
    service
        .acknowledge(&body.public_token)
        .await
        .map_err(pager_error)?;
    Ok(json_response(StatusCode::OK, &AcknowledgeTicketResponse {}))
}

async fn join(
    State(service): State<Pager>,
    Path(slug): Path<String>,
    request: axum::extract::Request,
) -> Result<Response, Response> {
    use voxie_contracts::contracts::pager::v1::types::{JoinTicketRequest, JoinTicketResponse};
    let mut body: JoinTicketRequest = onion_platform::http::contract_body(request).await?;
    let mut checks = ContractChecks::default();
    checks.required("number", &body.number);
    checks.length("number", Some(&body.number), 1, 32);
    checks.finish_with(validation_error)?;
    body.slug = slug;
    let ticket = service
        .join(&body.slug, &body.number)
        .await
        .map_err(pager_error)?;
    Ok(json_response(
        StatusCode::OK,
        &JoinTicketResponse {
            public_token: ticket.token,
            label: ticket.code,
            status: "waiting".into(),
        },
    ))
}

async fn scan(
    State(service): State<Pager>,
    Path(slug): Path<String>,
    request: axum::extract::Request,
) -> Result<Response, Response> {
    use voxie_contracts::contracts::pager::v1::types::{ScanTicketRequest, ScanTicketResponse};
    let mut body: ScanTicketRequest = onion_platform::http::contract_body(request).await?;
    body.slug = slug;
    let ticket = service.scan(&body.slug).await.map_err(pager_error)?;
    Ok(json_response(
        StatusCode::OK,
        &ScanTicketResponse {
            public_token: ticket.token,
            code: ticket.code,
            status: "waiting".into(),
        },
    ))
}

async fn venue(State(service): State<Pager>, Path(slug): Path<String>) -> Response {
    match service.public_venue(&slug).await {
        Ok(venue) => json_response(
            StatusCode::OK,
            &GetPublicVenueResponse {
                name: venue.name,
                logo_url: venue.logo_url,
                enabled: venue.enabled,
                customer_numbers: venue.customer_numbers,
            },
        ),
        Err(error) => pager_error(error),
    }
}

fn validation_error(violations: Vec<String>) -> Response {
    let message = violations.join("; ");
    json_response(
        StatusCode::BAD_REQUEST,
        &ValidationErrorBody {
            code: "validation_failed",
            message,
            violations,
        },
    )
}

fn pager_error(error: PagerError) -> Response {
    let invalid =
        |code, message| json_response(StatusCode::BAD_REQUEST, &ErrorBody { code, message });
    match error {
        PagerError::NotOrder => json_response(
            StatusCode::CONFLICT,
            &ErrorBody {
                code: "not_an_order",
                message: "This ticket does not follow a POS order",
            },
        ),
        PagerError::CounterOff => json_response(
            StatusCode::CONFLICT,
            &ErrorBody {
                code: "counter_orders_off",
                message: "This venue does not page counter orders",
            },
        ),
        PagerError::InvalidOrderStatus => invalid(
            "invalid_order_status",
            "Choose confirmed, preparing, ready, served or cancelled",
        ),
        PagerError::OrderMissing => json_response(
            StatusCode::NOT_FOUND,
            &ErrorBody {
                code: "order_not_found",
                message: "Order not found",
            },
        ),
        PagerError::OrderRefused => json_response(
            StatusCode::CONFLICT,
            &ErrorBody {
                code: "order_status_refused",
                message: "The POS did not accept this change for the order",
            },
        ),
        PagerError::InvalidTransition => json_response(
            StatusCode::CONFLICT,
            &ErrorBody {
                code: "invalid_transition",
                message: "The ticket is no longer in a state that allows this",
            },
        ),
        PagerError::InvalidPush => invalid(
            "invalid_push_subscription",
            "This browser's push subscription is not accepted",
        ),
        PagerError::TooManyPushes => json_response(
            StatusCode::TOO_MANY_REQUESTS,
            &ErrorBody {
                code: "too_many_push_subscriptions",
                message: "Too many browsers are following this ticket",
            },
        ),
        PagerError::TicketNotFound => json_response(
            StatusCode::NOT_FOUND,
            &ErrorBody {
                code: "ticket_not_found",
                message: "Ticket not found",
            },
        ),
        PagerError::JoinOff => json_response(
            StatusCode::CONFLICT,
            &ErrorBody {
                code: "join_by_number_off",
                message: "This venue gives you a code to show at the counter instead",
            },
        ),
        PagerError::LabelTaken => json_response(
            StatusCode::CONFLICT,
            &ErrorBody {
                code: "label_taken",
                message: "Another open order already has this number",
            },
        ),
        PagerError::InvalidLabel => invalid(
            "invalid_label",
            "Enter an order number of 1 to 12 letters and digits, or a name of up to 40 characters",
        ),
        PagerError::TypeNumber => json_response(
            StatusCode::CONFLICT,
            &ErrorBody {
                code: "type_your_number",
                message: "Type the order number on your receipt",
            },
        ),
        PagerError::TooManyOpen => json_response(
            StatusCode::TOO_MANY_REQUESTS,
            &ErrorBody {
                code: "too_many_open_tickets",
                message: "This venue has too many open tickets right now",
            },
        ),
        PagerError::InvalidLabelMode => invalid(
            "invalid_label_mode",
            "The label mode must be number, name or either",
        ),
        PagerError::InvalidPrep => {
            invalid("invalid_prep_minutes", "Enter a time from 0 to 120 minutes")
        }
        PagerError::InvalidRingtone => invalid(
            "invalid_ringtone",
            "Choose bell, chime, marimba, ring or beep",
        ),
        PagerError::InvalidOrderTypes => invalid(
            "invalid_menu_order_types",
            "Choose from self_service, pickup and dine_in",
        ),
        PagerError::InvalidCapacity => invalid(
            "invalid_capacity",
            "Enter from 0 to 50 orders per 15 minutes",
        ),
        PagerError::InvalidReview => invalid(
            "invalid_review_url",
            "Enter a review link that starts with https://",
        ),
        PagerError::InvalidBusyMode => json_response(
            StatusCode::BAD_REQUEST,
            &ErrorBody {
                message: "Busy Mode adds 10, 15 or 20 minutes for 15, 30 or 60 minutes",
                code: "invalid_busy_mode",
            },
        ),
        PagerError::Forbidden => json_response(
            StatusCode::FORBIDDEN,
            &ErrorBody {
                message: "You don't have permission to access this resource",
                code: "forbidden",
            },
        ),
        PagerError::VenueNotFound => json_response(
            StatusCode::NOT_FOUND,
            &ErrorBody {
                message: "This pager link is not active",
                code: "venue_not_found",
            },
        ),
        PagerError::Internal => json_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            &ErrorBody {
                message: "Something went wrong, please try again",
                code: "internal",
            },
        ),
    }
}
