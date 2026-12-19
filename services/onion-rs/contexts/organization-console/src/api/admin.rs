use std::sync::Arc;

use axum::extract::{Path, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::Extension;
use chrono::{Datelike, NaiveDate, NaiveDateTime, Utc};
use onion_platform::auth::AuthUser;
use onion_platform::http::{onekit_error_response, validation_error_response};
use serde::de::DeserializeOwned;
use voxie_contracts::contracts::console::admin::v1::types::{
    BanUserRequest, BanUserResponse, Business, CreateBusinessOwnerRequest,
    CreateBusinessOwnerResponse, CreateUserRequest, CreateUserResponse, DeleteBusinessRequest,
    DeleteBusinessResponse, DeletePlanRegionPriceRequest, DeletePlanRegionPriceResponse,
    DeleteSubscriptionRequest, DeleteSubscriptionResponse, DeleteUserRequest, DeleteUserResponse,
    GetStatsResponse, GetUserResponse, GetUserSubscriptionRequest, GetUserSubscriptionResponse,
    ListBusinessesRequest, ListBusinessesResponse, ListPlanRegionPricesResponse, ListPlansResponse,
    ListSubscriptionsRequest, ListSubscriptionsResponse, ListUsersRequest, ListUsersResponse, Plan,
    PlanRegionPrice, SetConsoleAdminRequest, SetConsoleAdminResponse, Stats, Subscription,
    UnbanUserRequest, UnbanUserResponse, UpdateBusinessRequest, UpdateBusinessResponse,
    UpdatePlanRequest, UpdatePlanResponse, UpdateUserRequest, UpdateUserResponse,
    UpsertPlanRegionPriceRequest, UpsertPlanRegionPriceResponse, UpsertSubscriptionRequest,
    UpsertSubscriptionResponse, User,
};

use crate::api::common::{
    admin_auth, admin_query_i32, admin_query_i64, admin_query_optional_i64, admin_query_string,
    decode_admin_request, parse_path_i64, read_request_body, FieldKind, BODY_LIMIT,
};
use crate::application::ConsoleService;
use crate::domain::{
    parse_optional_time, BusinessRow, ConsoleError, CreateBusinessOwnerInput, DeletedUser,
    PlanRegionPriceRow, PlanRow, SubscriptionRow, SubscriptionWriteInput, UserRow,
    FREE_INCLUDED_SEAT_LIMIT,
};

fn format_time(value: Option<NaiveDateTime>) -> String {
    value
        .map(|time| time.format("%Y-%m-%dT%H:%M:%SZ").to_string())
        .unwrap_or_default()
}

fn optional_time(value: Option<NaiveDateTime>) -> Option<String> {
    value.map(|time| time.format("%Y-%m-%dT%H:%M:%SZ").to_string())
}

fn user_payload(user: &UserRow) -> User {
    User {
        id: user.id,
        email: user.email.clone(),
        full_name: user.full_name.clone().unwrap_or_default(),
        business_id: user.business_id,
        is_console_admin: user.is_console_admin,
        is_banned: user.is_banned,
        ban_reason: user.ban_reason.clone(),
        banned_at: optional_time(user.banned_at),
        created_at: format_time(user.created_at),
    }
}

fn business_payload(business: &BusinessRow) -> Business {
    Business {
        id: business.id,
        owner_id: business.owner_id,
        name: business.name.clone(),
        slug: String::new(),
        created_at: format_time(business.created_at),
    }
}

fn subscription_payload(subscription: SubscriptionRow) -> Subscription {
    let days_remaining = subscription.current_period_ends_at.map(|ends_at| {
        let now = Utc::now().naive_utc();
        let duration = ends_at.signed_duration_since(now);
        let days = (duration.num_milliseconds() as f64 / 86_400_000.0) as i32;
        days.max(0)
    });
    let updated = format_time(subscription.updated_at);
    Subscription {
        id: subscription.id,
        owner_id: subscription.owner_id,
        owner_name: subscription.owner_name.unwrap_or_default(),
        owner_email: subscription.owner_email.unwrap_or_default(),
        business_id: Some(subscription.business_id),
        business_name: subscription.business_name.unwrap_or_default(),
        plan_id: subscription.plan_id,
        plan_name: subscription.plan_name,
        status: subscription.status,
        seat_count: subscription.seat_count as i32,
        active_seat_count: subscription.active_seat_count as i32,
        included_seat_limit: FREE_INCLUDED_SEAT_LIMIT as i32,
        included_seat_count: subscription.included_seat_count as i32,
        billable_seat_count: subscription.billable_seat_count as i32,
        trial_ends_at: optional_time(subscription.trial_ends_at),
        next_billing_date: subscription
            .next_billing_date
            .map(|time| time.format("%Y-%m-%d").to_string()),
        current_period_ends_at: optional_time(subscription.current_period_ends_at),
        paddle_subscription_id: subscription.paddle_subscription_id,
        paddle_customer_id: subscription.paddle_customer_id,
        days_remaining,
        created_at: format_time(subscription.created_at),
        updated_at: Some(updated),
    }
}

fn plan_payload(plan: &PlanRow) -> Plan {
    Plan {
        id: plan.id,
        name: plan.name.clone(),
        price_per_seat_cents: plan.price_per_seat_cents as i32,
        annual_price_per_seat_cents: plan.annual_price_per_seat_cents as i32,
        is_active: plan.is_active,
        created_at: format_time(plan.created_at),
    }
}

fn region_price_payload(row: &PlanRegionPriceRow) -> PlanRegionPrice {
    PlanRegionPrice {
        plan_id: row.plan_id,
        region: row.region.clone(),
        currency: row.currency.clone(),
        price_per_seat_cents: row.price_per_seat_cents as i32,
        annual_price_per_seat_cents: row.annual_price_per_seat_cents as i32,
        paddle_price_id: row.paddle_price_id.clone(),
        is_active: row.is_active,
    }
}

fn map_billing_business_error(error: &ConsoleError) -> Option<Response> {
    match error {
        ConsoleError::NoRows => Some(onekit_error_response(
            StatusCode::NOT_FOUND,
            "Business not found",
        )),
        ConsoleError::BusinessRequired => Some(onekit_error_response(
            StatusCode::BAD_REQUEST,
            "business_id is required",
        )),
        ConsoleError::OwnerHasSeveralBusinesses => Some(onekit_error_response(
            StatusCode::BAD_REQUEST,
            "This owner has several businesses; pass business_id",
        )),
        ConsoleError::NotOrganizationOwner => Some(onekit_error_response(
            StatusCode::BAD_REQUEST,
            "This user owns no active business",
        )),
        ConsoleError::BusinessNotOwnedByUser => Some(onekit_error_response(
            StatusCode::BAD_REQUEST,
            "Business does not belong to this owner",
        )),
        _ => None,
    }
}

fn read_validation<T: DeserializeOwned + Default>(
    bytes: &[u8],
    schema: &[(&str, FieldKind)],
) -> Result<T, Response> {
    decode_admin_request(bytes, schema)
        .map_err(|message| onekit_error_response(StatusCode::BAD_REQUEST, &message))
}

async fn body_bytes(request: Request) -> Result<Vec<u8>, Response> {
    let (_parts, body) = request.into_parts();
    read_request_body(body, BODY_LIMIT)
        .await
        .map_err(|_| onekit_error_response(StatusCode::PAYLOAD_TOO_LARGE, "request body too large"))
}

fn validate_id(id: i64, field: &str, violations: &mut Vec<String>) {
    if id <= 0 {
        violations.push(format!("{field} must be greater than 0"));
    }
}

fn parse_time_value(value: Option<&str>) -> Result<Option<NaiveDateTime>, ()> {
    match value {
        None => Ok(None),
        Some(value) => parse_optional_time(value),
    }
}

pub async fn delete_user_message(
    service: &ConsoleService,
    actor_id: i64,
    id: i64,
) -> Result<String, Response> {
    let deleted: DeletedUser = match service.delete_user(actor_id, id).await {
        Ok(deleted) => deleted,
        Err(error) => {
            let partly = if error.is_partly_erased() {
                " Some of their app data was already erased; delete them again to finish."
            } else {
                ""
            };
            if error.is_no_rows() {
                return Err(onekit_error_response(
                    StatusCode::NOT_FOUND,
                    "User not found",
                ));
            }
            if let Some(businesses) = error.in_use() {
                let list = businesses
                    .iter()
                    .map(|business| format!("{} (#{})", business.name, business.id))
                    .collect::<Vec<_>>()
                    .join(", ");
                return Err(onekit_error_response(
                    StatusCode::CONFLICT,
                    &format!(
                        "This user owns businesses other members still use: {list}. Transfer their ownership or remove the other members first.{partly}"
                    ),
                ));
            }
            if error.is_delete_self() {
                return Err(onekit_error_response(
                    StatusCode::CONFLICT,
                    "You can't delete your own account",
                ));
            }
            if error.is_delete_console_admin() {
                return Err(onekit_error_response(
                    StatusCode::CONFLICT,
                    "Remove console admin access before deleting this user",
                ));
            }
            if error.is_user_has_billed_plan() {
                return Err(onekit_error_response(
                    StatusCode::CONFLICT,
                    &format!(
                        "This user's Paddle subscription can still bill. Cancel it in Paddle first.{partly}"
                    ),
                ));
            }
            if !partly.is_empty() {
                return Err(onekit_error_response(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    &format!("Failed to delete user.{partly}"),
                ));
            }
            return Err(onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to delete user",
            ));
        }
    };
    let message = match deleted.deactivated_business_ids.len() {
        0 => "User deleted".to_string(),
        1 => "User deleted. Deactivated the 1 business only they used.".to_string(),
        count => format!("User deleted. Deactivated the {count} businesses only they used."),
    };
    Ok(message)
}

pub async fn get_stats(
    State(service): State<Arc<ConsoleService>>,
    auth: Option<Extension<AuthUser>>,
) -> Response {
    if let Err(response) = admin_auth(auth) {
        return response;
    }
    let row = match service.get_stats().await {
        Ok(row) => row,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to load console stats",
            )
        }
    };
    onion_platform::http::json_response(
        StatusCode::OK,
        &GetStatsResponse {
            stats: Some(Box::new(Stats {
                total_users: row.total_users,
                banned_users: row.banned_users,
                active_subscriptions: row.active_subs,
                total_businesses: row.total_businesses,
                total_grants: row.manual_grants,
                manual_addon_grants: row.manual_addon_grants,
                console_admins: row.console_admins,
            })),
        },
    )
}

pub async fn list_users(
    State(service): State<Arc<ConsoleService>>,
    auth: Option<Extension<AuthUser>>,
    request: Request,
) -> Response {
    let query = request.uri().query();
    let req = ListUsersRequest {
        limit: match admin_query_i32(query, "limit") {
            Ok(value) => value,
            Err(response) => return response,
        },
        offset: match admin_query_i32(query, "offset") {
            Ok(value) => value,
            Err(response) => return response,
        },
        id: match admin_query_optional_i64(query, "id") {
            Ok(value) => value,
            Err(response) => return response,
        },
        email: admin_query_string(query, "email"),
        name: admin_query_string(query, "name"),
    };
    if let Err(response) = admin_auth(auth) {
        return response;
    }
    let mut limit = req.limit as i64;
    if limit <= 0 || limit > 200 {
        limit = 50;
    }
    let result = match service
        .list_users(
            limit,
            req.offset as i64,
            req.id.unwrap_or(0),
            &req.email,
            &req.name,
        )
        .await
    {
        Ok(value) => value,
        Err(_) => {
            return onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to list users")
        }
    };
    onion_platform::http::json_response(
        StatusCode::OK,
        &ListUsersResponse {
            users: result.0.iter().map(user_payload).collect(),
            total: result.1,
        },
    )
}

pub async fn get_user(
    State(service): State<Arc<ConsoleService>>,
    Path(id): Path<String>,
    auth: Option<Extension<AuthUser>>,
) -> Response {
    let mut violations = Vec::new();
    let id = match parse_path_i64(&id, "id") {
        Ok(id) => {
            validate_id(id, "id", &mut violations);
            id
        }
        Err(response) => {
            if !violations.is_empty() {
                return validation_error_response(violations);
            }
            return response;
        }
    };
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    if let Err(response) = admin_auth(auth) {
        return response;
    }
    match service.get_user(id).await {
        Ok(user) => onion_platform::http::json_response(
            StatusCode::OK,
            &GetUserResponse {
                user: Some(Box::new(user_payload(&user))),
            },
        ),
        Err(ConsoleError::NoRows) => onekit_error_response(StatusCode::NOT_FOUND, "User not found"),
        Err(_) => onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to get user"),
    }
}

pub async fn create_user(
    State(service): State<Arc<ConsoleService>>,
    auth: Option<Extension<AuthUser>>,
    request: Request,
) -> Response {
    let bytes = match body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: CreateUserRequest = match read_validation(
        &bytes,
        &[
            ("email", FieldKind::Str),
            ("password", FieldKind::Str),
            ("full_name", FieldKind::Str),
            ("is_console_admin", FieldKind::Bool),
        ],
    ) {
        Ok(req) => req,
        Err(response) => return response,
    };
    if !req.email.is_empty() && !onion_platform::http::valid_email(&req.email) {
        return validation_error_response(vec!["email must be a valid email".to_string()]);
    }
    if let Err(response) = admin_auth(auth) {
        return response;
    }
    let user = match service
        .create_user(
            req.email.trim(),
            &req.password,
            req.full_name.trim(),
            req.is_console_admin,
        )
        .await
    {
        Ok(user) => user,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to create user",
            )
        }
    };
    onion_platform::http::json_response(
        StatusCode::OK,
        &CreateUserResponse {
            user: Some(Box::new(user_payload(&user))),
            message: "User created".to_string(),
        },
    )
}

pub async fn update_user(
    State(service): State<Arc<ConsoleService>>,
    Path(id): Path<String>,
    auth: Option<Extension<AuthUser>>,
    request: Request,
) -> Response {
    let bytes = match body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let mut req: UpdateUserRequest = match read_validation(
        &bytes,
        &[
            ("id", FieldKind::I64),
            ("full_name", FieldKind::OptStr),
            ("email", FieldKind::OptStr),
        ],
    ) {
        Ok(req) => req,
        Err(response) => return response,
    };
    req.id = match parse_path_i64(&id, "id") {
        Ok(id) => id,
        Err(response) => return response,
    };
    let mut violations = Vec::new();
    validate_id(req.id, "id", &mut violations);
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    if let Err(response) = admin_auth(auth) {
        return response;
    }
    let current = match service.get_user(req.id).await {
        Ok(user) => user,
        Err(_) => {
            return onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to get user")
        }
    };
    let mut name = current.full_name.unwrap_or_default();
    let mut email = current.email;
    if let Some(full_name) = req.full_name {
        name = full_name.trim().to_string();
    }
    if let Some(value) = req.email {
        email = value.trim().to_string();
    }
    if service.update_user(req.id, &name, &email).await.is_err() {
        return onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to update user");
    }
    onion_platform::http::json_response(
        StatusCode::OK,
        &UpdateUserResponse {
            message: "User updated".to_string(),
        },
    )
}

pub async fn delete_user(
    State(service): State<Arc<ConsoleService>>,
    Path(id): Path<String>,
    auth: Option<Extension<AuthUser>>,
) -> Response {
    let id = match parse_path_i64(&id, "id") {
        Ok(id) => id,
        Err(response) => return response,
    };
    let mut violations = Vec::new();
    validate_id(id, "id", &mut violations);
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    let user = match admin_auth(auth) {
        Ok(user) => user,
        Err(response) => return response,
    };
    match delete_user_message(&service, user.user_id, id).await {
        Ok(message) => {
            onion_platform::http::json_response(StatusCode::OK, &DeleteUserResponse { message })
        }
        Err(response) => response,
    }
}

pub async fn ban_user(
    State(service): State<Arc<ConsoleService>>,
    Path(id): Path<String>,
    auth: Option<Extension<AuthUser>>,
    request: Request,
) -> Response {
    let bytes = match body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let mut req: BanUserRequest = match read_validation(
        &bytes,
        &[("id", FieldKind::I64), ("reason", FieldKind::Str)],
    ) {
        Ok(req) => req,
        Err(response) => return response,
    };
    req.id = match parse_path_i64(&id, "id") {
        Ok(id) => id,
        Err(response) => return response,
    };
    let mut violations = Vec::new();
    validate_id(req.id, "id", &mut violations);
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    if let Err(response) = admin_auth(auth) {
        return response;
    }
    if service.ban_user(req.id, req.reason.trim()).await.is_err() {
        return onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to ban user");
    }
    onion_platform::http::json_response(
        StatusCode::OK,
        &BanUserResponse {
            message: "User banned".to_string(),
        },
    )
}

pub async fn unban_user(
    State(service): State<Arc<ConsoleService>>,
    Path(id): Path<String>,
    auth: Option<Extension<AuthUser>>,
    request: Request,
) -> Response {
    let bytes = match body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let mut req: UnbanUserRequest = match read_validation(&bytes, &[("id", FieldKind::I64)]) {
        Ok(req) => req,
        Err(response) => return response,
    };
    req.id = match parse_path_i64(&id, "id") {
        Ok(id) => id,
        Err(response) => return response,
    };
    let mut violations = Vec::new();
    validate_id(req.id, "id", &mut violations);
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    if let Err(response) = admin_auth(auth) {
        return response;
    }
    if service.unban_user(req.id).await.is_err() {
        return onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to unban user");
    }
    onion_platform::http::json_response(
        StatusCode::OK,
        &UnbanUserResponse {
            message: "User unbanned".to_string(),
        },
    )
}

pub async fn set_console_admin(
    State(service): State<Arc<ConsoleService>>,
    Path(id): Path<String>,
    auth: Option<Extension<AuthUser>>,
    request: Request,
) -> Response {
    let bytes = match body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let mut req: SetConsoleAdminRequest = match read_validation(
        &bytes,
        &[
            ("id", FieldKind::I64),
            ("is_console_admin", FieldKind::Bool),
        ],
    ) {
        Ok(req) => req,
        Err(response) => return response,
    };
    req.id = match parse_path_i64(&id, "id") {
        Ok(id) => id,
        Err(response) => return response,
    };
    let mut violations = Vec::new();
    validate_id(req.id, "id", &mut violations);
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    if let Err(response) = admin_auth(auth) {
        return response;
    }
    if service
        .set_console_admin(req.id, req.is_console_admin)
        .await
        .is_err()
    {
        return onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to update console access",
        );
    }
    onion_platform::http::json_response(
        StatusCode::OK,
        &SetConsoleAdminResponse {
            message: "Console access updated".to_string(),
        },
    )
}

pub async fn get_user_subscription(
    State(service): State<Arc<ConsoleService>>,
    Path(user_id): Path<String>,
    auth: Option<Extension<AuthUser>>,
    request: Request,
) -> Response {
    let mut req = GetUserSubscriptionRequest::default();
    req.user_id = match parse_path_i64(&user_id, "user_id") {
        Ok(id) => id,
        Err(response) => return response,
    };
    req.business_id = match admin_query_optional_i64(request.uri().query(), "business_id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let mut violations = Vec::new();
    validate_id(req.user_id, "user_id", &mut violations);
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    if let Err(response) = admin_auth(auth) {
        return response;
    }
    let subscription = match service
        .get_subscription_for_user(req.user_id, req.business_id.unwrap_or(0))
        .await
    {
        Ok(subscription) => subscription,
        Err(ConsoleError::RecordNotFound) => {
            return onion_platform::http::json_response(
                StatusCode::OK,
                &GetUserSubscriptionResponse::default(),
            )
        }
        Err(error) => {
            if let Some(response) = map_billing_business_error(&error) {
                return response;
            }
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to get subscription",
            );
        }
    };
    onion_platform::http::json_response(
        StatusCode::OK,
        &GetUserSubscriptionResponse {
            subscription: Some(Box::new(subscription_payload(subscription))),
        },
    )
}

pub async fn list_businesses(
    State(service): State<Arc<ConsoleService>>,
    auth: Option<Extension<AuthUser>>,
    request: Request,
) -> Response {
    let query = request.uri().query();
    let req = ListBusinessesRequest {
        limit: match admin_query_i32(query, "limit") {
            Ok(value) => value,
            Err(response) => return response,
        },
        offset: match admin_query_i32(query, "offset") {
            Ok(value) => value,
            Err(response) => return response,
        },
        id: match admin_query_optional_i64(query, "id") {
            Ok(value) => value,
            Err(response) => return response,
        },
        name: admin_query_string(query, "name"),
        owner_id: match admin_query_optional_i64(query, "owner_id") {
            Ok(value) => value,
            Err(response) => return response,
        },
    };
    if let Err(response) = admin_auth(auth) {
        return response;
    }
    let mut limit = req.limit as i64;
    if limit <= 0 || limit > 200 {
        limit = 50;
    }
    let (businesses, total) = match service
        .list_businesses(
            limit,
            req.offset as i64,
            req.id.unwrap_or(0),
            &req.name,
            req.owner_id.unwrap_or(0),
        )
        .await
    {
        Ok(value) => value,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list businesses",
            )
        }
    };
    onion_platform::http::json_response(
        StatusCode::OK,
        &ListBusinessesResponse {
            businesses: businesses.iter().map(business_payload).collect(),
            total,
        },
    )
}

pub async fn update_business(
    State(service): State<Arc<ConsoleService>>,
    Path(id): Path<String>,
    auth: Option<Extension<AuthUser>>,
    request: Request,
) -> Response {
    let bytes = match body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let mut req: UpdateBusinessRequest =
        match read_validation(&bytes, &[("id", FieldKind::I64), ("name", FieldKind::Str)]) {
            Ok(req) => req,
            Err(response) => return response,
        };
    req.id = match parse_path_i64(&id, "id") {
        Ok(id) => id,
        Err(response) => return response,
    };
    let mut violations = Vec::new();
    validate_id(req.id, "id", &mut violations);
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    if let Err(response) = admin_auth(auth) {
        return response;
    }
    let name = req.name.trim();
    if name.is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "name is required");
    }
    if service.update_business(req.id, name).await.is_err() {
        return onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to update business",
        );
    }
    onion_platform::http::json_response(
        StatusCode::OK,
        &UpdateBusinessResponse {
            message: "Business updated".to_string(),
        },
    )
}

pub async fn delete_business(
    State(service): State<Arc<ConsoleService>>,
    Path(id): Path<String>,
    auth: Option<Extension<AuthUser>>,
) -> Response {
    let id = match parse_path_i64(&id, "id") {
        Ok(id) => id,
        Err(response) => return response,
    };
    let mut violations = Vec::new();
    validate_id(id, "id", &mut violations);
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    if let Err(response) = admin_auth(auth) {
        return response;
    }
    if service.delete_business(id).await.is_err() {
        return onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to delete business",
        );
    }
    onion_platform::http::json_response(
        StatusCode::OK,
        &DeleteBusinessResponse {
            message: "Business deleted".to_string(),
        },
    )
}

pub async fn create_business_owner(
    State(service): State<Arc<ConsoleService>>,
    auth: Option<Extension<AuthUser>>,
    request: Request,
) -> Response {
    let bytes = match body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: CreateBusinessOwnerRequest = match read_validation(
        &bytes,
        &[
            ("email", FieldKind::Str),
            ("password", FieldKind::Str),
            ("full_name", FieldKind::Str),
            ("business_name", FieldKind::Str),
            ("industry", FieldKind::Str),
            ("country", FieldKind::Str),
            ("timezone", FieldKind::Str),
            ("currency", FieldKind::Str),
            ("grant_plan", FieldKind::Bool),
            ("plan_id", FieldKind::OptI64),
            ("subscription_status", FieldKind::Str),
            ("grant_days", FieldKind::OptI32),
        ],
    ) {
        Ok(req) => req,
        Err(response) => return response,
    };
    if !req.email.is_empty() && !onion_platform::http::valid_email(&req.email) {
        return validation_error_response(vec!["email must be a valid email".to_string()]);
    }
    if let Err(response) = admin_auth(auth) {
        return response;
    }
    let result = match service
        .create_business_owner(CreateBusinessOwnerInput {
            email: req.email,
            password: req.password,
            full_name: req.full_name,
            business_name: req.business_name,
            industry: req.industry,
            country: req.country,
            timezone: req.timezone,
            currency: req.currency,
            grant_plan: req.grant_plan,
            plan_id: req.plan_id.unwrap_or(0),
            subscription_status: req.subscription_status,
            grant_days: req.grant_days.unwrap_or(0) as i64,
        })
        .await
    {
        Ok(result) => result,
        Err(error) => {
            return onekit_error_response(StatusCode::BAD_REQUEST, &error.to_string());
        }
    };
    onion_platform::http::json_response(
        StatusCode::OK,
        &CreateBusinessOwnerResponse {
            owner: Some(Box::new(user_payload(&result.owner))),
            business: Some(Box::new(business_payload(&result.business))),
            subscription: result
                .subscription
                .map(|subscription| Box::new(subscription_payload(subscription))),
            message: result.message,
        },
    )
}

pub async fn list_subscriptions(
    State(service): State<Arc<ConsoleService>>,
    auth: Option<Extension<AuthUser>>,
    request: Request,
) -> Response {
    let query = request.uri().query();
    let req = ListSubscriptionsRequest {
        limit: match admin_query_i32(query, "limit") {
            Ok(value) => value,
            Err(response) => return response,
        },
        offset: match admin_query_i32(query, "offset") {
            Ok(value) => value,
            Err(response) => return response,
        },
        status: admin_query_string(query, "status"),
    };
    if let Err(response) = admin_auth(auth) {
        return response;
    }
    let mut limit = req.limit as i64;
    if limit <= 0 || limit > 200 {
        limit = 50;
    }
    let (subscriptions, total) = match service
        .list_subscriptions(limit, req.offset as i64, &req.status)
        .await
    {
        Ok(value) => value,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list subscriptions",
            )
        }
    };
    onion_platform::http::json_response(
        StatusCode::OK,
        &ListSubscriptionsResponse {
            subscriptions: subscriptions
                .into_iter()
                .map(subscription_payload)
                .collect(),
            total,
        },
    )
}

pub async fn upsert_subscription(
    State(service): State<Arc<ConsoleService>>,
    auth: Option<Extension<AuthUser>>,
    request: Request,
) -> Response {
    let bytes = match body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: UpsertSubscriptionRequest = match read_validation(
        &bytes,
        &[
            ("business_id", FieldKind::OptI64),
            ("owner_id", FieldKind::OptI64),
            ("plan_id", FieldKind::I64),
            ("status", FieldKind::Str),
            ("seat_count", FieldKind::OptI32),
            ("trial_ends_at", FieldKind::OptStr),
            ("next_billing_date", FieldKind::OptStr),
            ("current_period_ends_at", FieldKind::OptStr),
            ("total_days", FieldKind::OptI32),
            ("paddle_subscription_id", FieldKind::OptStr),
            ("paddle_customer_id", FieldKind::OptStr),
        ],
    ) {
        Ok(req) => req,
        Err(response) => return response,
    };
    let mut violations = Vec::new();
    if req.plan_id <= 0 {
        violations.push("plan_id must be greater than 0".to_string());
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    if let Err(response) = admin_auth(auth) {
        return response;
    }
    let trial = match parse_time_value(req.trial_ends_at.as_deref()) {
        Ok(value) => value,
        Err(_) => return onekit_error_response(StatusCode::BAD_REQUEST, "Invalid trial_ends_at"),
    };
    let next = match parse_time_value(req.next_billing_date.as_deref()) {
        Ok(value) => value,
        Err(_) => {
            return onekit_error_response(StatusCode::BAD_REQUEST, "Invalid next_billing_date")
        }
    };
    let period = match parse_time_value(req.current_period_ends_at.as_deref()) {
        Ok(value) => value,
        Err(_) => {
            return onekit_error_response(StatusCode::BAD_REQUEST, "Invalid current_period_ends_at")
        }
    };
    let error = service
        .upsert_subscription(SubscriptionWriteInput {
            business_id: req.business_id.unwrap_or(0),
            owner_id: req.owner_id.unwrap_or(0),
            plan_id: req.plan_id,
            status: req.status,
            seat_count: req.seat_count.unwrap_or(0) as i64,
            trial_ends_at: trial,
            next_billing_date: next,
            current_period_ends_at: period,
            total_days: req.total_days.map(|value| value as i64),
            paddle_subscription_id: req.paddle_subscription_id.unwrap_or_default(),
            paddle_customer_id: req.paddle_customer_id.unwrap_or_default(),
        })
        .await;
    if let Err(error) = error {
        if matches!(&error, ConsoleError::InvalidSubscription(_)) {
            return onekit_error_response(StatusCode::BAD_REQUEST, &error.to_string());
        }
        if let Some(response) = map_billing_business_error(&error) {
            return response;
        }
        return onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to upsert subscription",
        );
    }
    onion_platform::http::json_response(
        StatusCode::OK,
        &UpsertSubscriptionResponse {
            message: "Subscription updated".to_string(),
        },
    )
}

pub async fn delete_subscription(
    State(service): State<Arc<ConsoleService>>,
    Path(id): Path<String>,
    auth: Option<Extension<AuthUser>>,
) -> Response {
    let id = match parse_path_i64(&id, "id") {
        Ok(id) => id,
        Err(response) => return response,
    };
    let mut violations = Vec::new();
    validate_id(id, "id", &mut violations);
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    if let Err(response) = admin_auth(auth) {
        return response;
    }
    if service.delete_subscription(id).await.is_err() {
        return onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to delete subscription",
        );
    }
    onion_platform::http::json_response(
        StatusCode::OK,
        &DeleteSubscriptionResponse {
            message: "Subscription deleted".to_string(),
        },
    )
}

pub async fn list_plans(
    State(service): State<Arc<ConsoleService>>,
    auth: Option<Extension<AuthUser>>,
) -> Response {
    if let Err(response) = admin_auth(auth) {
        return response;
    }
    let plans = match service.list_plans().await {
        Ok(plans) => plans,
        Err(_) => {
            return onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to list plans")
        }
    };
    onion_platform::http::json_response(
        StatusCode::OK,
        &ListPlansResponse {
            plans: plans.iter().map(plan_payload).collect(),
        },
    )
}

pub async fn update_plan(
    State(service): State<Arc<ConsoleService>>,
    Path(id): Path<String>,
    auth: Option<Extension<AuthUser>>,
    request: Request,
) -> Response {
    let bytes = match body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let mut req: UpdatePlanRequest = match read_validation(
        &bytes,
        &[
            ("id", FieldKind::I64),
            ("name", FieldKind::OptStr),
            ("price_per_seat_cents", FieldKind::OptI32),
            ("annual_price_per_seat_cents", FieldKind::OptI32),
            ("is_active", FieldKind::OptBool),
        ],
    ) {
        Ok(req) => req,
        Err(response) => return response,
    };
    req.id = match parse_path_i64(&id, "id") {
        Ok(id) => id,
        Err(response) => return response,
    };
    let mut violations = Vec::new();
    validate_id(req.id, "id", &mut violations);
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    if let Err(response) = admin_auth(auth) {
        return response;
    }
    let plans = match service.list_plans().await {
        Ok(plans) => plans,
        Err(_) => {
            return onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to get plan")
        }
    };
    let Some(current) = plans.iter().find(|plan| plan.id == req.id) else {
        return onekit_error_response(StatusCode::NOT_FOUND, "Plan not found");
    };
    let name = req.name.unwrap_or_else(|| current.name.clone());
    let monthly = req
        .price_per_seat_cents
        .map(|value| value as i64)
        .unwrap_or(current.price_per_seat_cents);
    let annual = req
        .annual_price_per_seat_cents
        .map(|value| value as i64)
        .unwrap_or(current.annual_price_per_seat_cents);
    let active = req.is_active.unwrap_or(current.is_active);
    if service
        .update_plan(req.id, &name, monthly, annual, active)
        .await
        .is_err()
    {
        return onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to update plan");
    }
    onion_platform::http::json_response(
        StatusCode::OK,
        &UpdatePlanResponse {
            message: "Plan updated".to_string(),
        },
    )
}

pub async fn list_plan_region_prices(
    State(service): State<Arc<ConsoleService>>,
    auth: Option<Extension<AuthUser>>,
) -> Response {
    if let Err(response) = admin_auth(auth) {
        return response;
    }
    let rows = match service.list_plan_region_prices().await {
        Ok(rows) => rows,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list regional prices",
            )
        }
    };
    onion_platform::http::json_response(
        StatusCode::OK,
        &ListPlanRegionPricesResponse {
            prices: rows.iter().map(region_price_payload).collect(),
        },
    )
}

pub async fn upsert_plan_region_price(
    State(service): State<Arc<ConsoleService>>,
    Path((plan_id, region)): Path<(String, String)>,
    auth: Option<Extension<AuthUser>>,
    request: Request,
) -> Response {
    let bytes = match body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let mut req: UpsertPlanRegionPriceRequest = match read_validation(
        &bytes,
        &[
            ("plan_id", FieldKind::I64),
            ("region", FieldKind::Str),
            ("currency", FieldKind::Str),
            ("price_per_seat_cents", FieldKind::I32),
            ("annual_price_per_seat_cents", FieldKind::I32),
            ("paddle_price_id", FieldKind::OptStr),
            ("is_active", FieldKind::OptBool),
        ],
    ) {
        Ok(req) => req,
        Err(response) => return response,
    };
    req.plan_id = match parse_path_i64(&plan_id, "plan_id") {
        Ok(id) => id,
        Err(response) => return response,
    };
    req.region = region;
    let mut violations = Vec::new();
    if req.plan_id <= 0 {
        violations.push("plan_id must be greater than 0".to_string());
    }
    let region_len = req.region.chars().count();
    if region_len < 2 || region_len > 2 {
        violations.push("region must be between 2 and 2 characters".to_string());
    }
    let currency_len = req.currency.chars().count();
    if currency_len < 3 || currency_len > 3 {
        violations.push("currency must be between 3 and 3 characters".to_string());
    }
    if req.price_per_seat_cents < 0 {
        violations.push("price_per_seat_cents must be greater than or equal to 0".to_string());
    }
    if req.annual_price_per_seat_cents < 0 {
        violations
            .push("annual_price_per_seat_cents must be greater than or equal to 0".to_string());
    }
    if let Some(value) = &req.paddle_price_id {
        if value.chars().count() > 100 {
            violations.push("paddle_price_id must be between 0 and 100 characters".to_string());
        }
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    if let Err(response) = admin_auth(auth) {
        return response;
    }
    let plans = match service.list_plans().await {
        Ok(plans) => plans,
        Err(_) => {
            return onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to get plan")
        }
    };
    if !plans.iter().any(|plan| plan.id == req.plan_id) {
        return onekit_error_response(StatusCode::NOT_FOUND, "Plan not found");
    }
    let active = req.is_active.unwrap_or(true);
    let error = service
        .upsert_plan_region_price(PlanRegionPriceRow {
            plan_id: req.plan_id,
            region: req.region,
            currency: req.currency,
            price_per_seat_cents: req.price_per_seat_cents as i64,
            annual_price_per_seat_cents: req.annual_price_per_seat_cents as i64,
            paddle_price_id: req.paddle_price_id.unwrap_or_default(),
            is_active: active,
        })
        .await;
    if let Err(error) = error {
        if matches!(error, ConsoleError::InvalidRegionPrice) {
            return onekit_error_response(
                StatusCode::BAD_REQUEST,
                "Region and currency must be ISO codes and prices cannot be negative",
            );
        }
        return onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to save regional price",
        );
    }
    onion_platform::http::json_response(
        StatusCode::OK,
        &UpsertPlanRegionPriceResponse {
            message: "Regional price saved".to_string(),
        },
    )
}

pub async fn delete_plan_region_price(
    State(service): State<Arc<ConsoleService>>,
    Path((plan_id, region)): Path<(String, String)>,
    auth: Option<Extension<AuthUser>>,
) -> Response {
    let plan_id = match parse_path_i64(&plan_id, "plan_id") {
        Ok(id) => id,
        Err(response) => return response,
    };
    let mut violations = Vec::new();
    if plan_id <= 0 {
        violations.push("plan_id must be greater than 0".to_string());
    }
    let region_len = region.chars().count();
    if region_len < 2 || region_len > 2 {
        violations.push("region must be between 2 and 2 characters".to_string());
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    if let Err(response) = admin_auth(auth) {
        return response;
    }
    let deleted = match service.delete_plan_region_price(plan_id, &region).await {
        Ok(deleted) => deleted,
        Err(ConsoleError::InvalidRegionPrice) => {
            return onekit_error_response(
                StatusCode::BAD_REQUEST,
                "Region must be an ISO 3166-1 alpha-2 code",
            )
        }
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to delete regional price",
            )
        }
    };
    if !deleted {
        return onekit_error_response(StatusCode::NOT_FOUND, "Regional price not found");
    }
    onion_platform::http::json_response(
        StatusCode::OK,
        &DeletePlanRegionPriceResponse {
            message: "Regional price deleted".to_string(),
        },
    )
}
