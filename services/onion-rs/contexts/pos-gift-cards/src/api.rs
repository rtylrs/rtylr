use std::sync::{Arc, OnceLock};

use axum::extract::{Path, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use chrono::{DateTime, NaiveDate, Utc};
use onion_platform::auth::AuthUser;
use onion_platform::authorization::APP_POS;
use onion_platform::http::{json_response, onekit_error_response, validation_error_response};
use regex::Regex;
use serde::{Deserialize, Serialize};
use voxie_contracts::contracts::pos::gift_card::v1::types::{
    CreateGiftCardRequest, CreateGiftCardResponse, GetGiftCardByCodeRequest,
    GetGiftCardByCodeResponse, GiftCard as ContractGiftCard, ListGiftCardsRequest,
    ListGiftCardsResponse, RedeemGiftCardRequest, RedeemGiftCardResponse,
};

use crate::application::GiftCardsService;
use crate::domain::{GiftCard, GiftCardError, GiftCardInput, RedeemInput};

const MAX_REQUEST_BODY_BYTES: usize = 8 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";

pub fn router(service: Arc<GiftCardsService>) -> Router {
    Router::new()
        .route(
            "/pos/gift-card/v1/gift-cards",
            get(list_gift_cards).post(create_gift_card),
        )
        .route(
            "/pos/gift-card/v1/gift-cards/{code}/redeem",
            axum::routing::post(redeem_gift_card),
        )
        .route(
            "/pos/gift-card/v1/gift-cards/{code}",
            get(get_gift_card_by_code),
        )
        .with_state(service)
}

fn format_time(value: Option<chrono::NaiveDateTime>) -> String {
    match value {
        Some(time) => time.format("%Y-%m-%dT%H:%M:%SZ").to_string(),
        None => "0001-01-01T00:00:00Z".to_string(),
    }
}

fn format_optional_time(value: Option<chrono::NaiveDateTime>) -> String {
    match value {
        Some(time) => time.format("%Y-%m-%dT%H:%M:%SZ").to_string(),
        None => String::new(),
    }
}

fn is_zero_f64(value: &f64) -> bool {
    *value == 0.0
}

fn is_false(value: &bool) -> bool {
    !*value
}

fn serialize_i64_string<S: serde::Serializer>(
    value: &i64,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(&value.to_string())
}

fn serialize_option_i64_string<S: serde::Serializer>(
    value: &Option<i64>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    match value {
        Some(value) => serializer.serialize_str(&value.to_string()),
        None => serializer.serialize_none(),
    }
}

#[derive(Serialize)]
struct JsonGiftCard {
    #[serde(serialize_with = "serialize_i64_string")]
    id: i64,
    #[serde(serialize_with = "serialize_i64_string")]
    owner_id: i64,
    #[serde(serialize_with = "serialize_i64_string")]
    business_id: i64,
    #[serde(serialize_with = "serialize_i64_string")]
    customer_id: i64,
    #[serde(skip_serializing_if = "String::is_empty")]
    code: String,
    #[serde(skip_serializing_if = "is_zero_f64")]
    initial_amount: f64,
    #[serde(skip_serializing_if = "is_zero_f64")]
    current_balance: f64,
    #[serde(skip_serializing_if = "String::is_empty")]
    customer_name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    customer_email: String,
    #[serde(skip_serializing_if = "is_false")]
    is_active: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    expires_at: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    created_at: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    updated_at: String,
}

impl From<ContractGiftCard> for JsonGiftCard {
    fn from(card: ContractGiftCard) -> Self {
        Self {
            id: card.id,
            owner_id: card.owner_id,
            business_id: card.business_id,
            customer_id: card.customer_id,
            code: card.code,
            initial_amount: card.initial_amount,
            current_balance: card.current_balance,
            customer_name: card.customer_name,
            customer_email: card.customer_email,
            is_active: card.is_active,
            expires_at: card.expires_at,
            created_at: card.created_at,
            updated_at: card.updated_at,
        }
    }
}

#[derive(Serialize)]
struct JsonListGiftCardsResponse {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    gift_cards: Vec<JsonGiftCard>,
}

impl From<ListGiftCardsResponse> for JsonListGiftCardsResponse {
    fn from(response: ListGiftCardsResponse) -> Self {
        Self {
            gift_cards: response
                .gift_cards
                .into_iter()
                .map(JsonGiftCard::from)
                .collect(),
        }
    }
}

#[derive(Serialize)]
struct JsonCreateGiftCardResponse {
    #[serde(serialize_with = "serialize_i64_string")]
    gift_card_id: i64,
    #[serde(skip_serializing_if = "String::is_empty")]
    message: String,
}

impl From<CreateGiftCardResponse> for JsonCreateGiftCardResponse {
    fn from(response: CreateGiftCardResponse) -> Self {
        Self {
            gift_card_id: response.gift_card_id,
            message: response.message,
        }
    }
}

#[derive(Serialize)]
struct JsonGetGiftCardByCodeResponse {
    #[serde(skip_serializing_if = "Option::is_none")]
    gift_card: Option<JsonGiftCard>,
}

impl From<GetGiftCardByCodeResponse> for JsonGetGiftCardByCodeResponse {
    fn from(response: GetGiftCardByCodeResponse) -> Self {
        Self {
            gift_card: response.gift_card.map(|card| JsonGiftCard::from(*card)),
        }
    }
}

#[derive(Serialize)]
struct JsonRedeemGiftCardResponse {
    #[serde(skip_serializing_if = "Option::is_none")]
    gift_card: Option<JsonGiftCard>,
    #[serde(skip_serializing_if = "String::is_empty")]
    message: String,
}

impl From<RedeemGiftCardResponse> for JsonRedeemGiftCardResponse {
    fn from(response: RedeemGiftCardResponse) -> Self {
        Self {
            gift_card: response.gift_card.map(|card| JsonGiftCard::from(*card)),
            message: response.message,
        }
    }
}

fn gift_card_payload(card: GiftCard) -> ContractGiftCard {
    ContractGiftCard {
        id: card.id,
        owner_id: card.owner_id,
        business_id: card.business_id,
        customer_id: card.customer_id,
        code: card.code,
        initial_amount: card.initial_amount,
        current_balance: card.current_balance,
        customer_name: card.customer_name,
        customer_email: card.customer_email,
        is_active: card.is_active,
        expires_at: format_optional_time(card.expires_at),
        created_at: format_time(card.created_at),
        updated_at: format_time(card.updated_at),
    }
}

async fn read_body_bytes(request: Request) -> Result<Vec<u8>, Response> {
    let (_parts, body) = request.into_parts();
    axum::body::to_bytes(body, MAX_REQUEST_BODY_BYTES)
        .await
        .map(|bytes| bytes.to_vec())
        .map_err(|_| onekit_error_response(StatusCode::PAYLOAD_TOO_LARGE, "request body too large"))
}

fn is_empty_json(bytes: &[u8]) -> bool {
    let trimmed = bytes
        .iter()
        .position(|byte| !matches!(byte, b' ' | b'\t' | b'\n' | b'\r'));
    match trimmed {
        None => true,
        Some(start) => &bytes[start..] == b"null",
    }
}

fn decode_json<T: serde::de::DeserializeOwned + Default>(bytes: &[u8]) -> Result<T, Response> {
    if is_empty_json(bytes) {
        return Ok(T::default());
    }
    serde_json::from_slice::<T>(bytes)
        .map_err(|_| onekit_error_response(StatusCode::BAD_REQUEST, "invalid request body"))
}

fn parse_encoded_i64(value: Option<String>, allow_empty: bool) -> Result<Option<i64>, Response> {
    let Some(raw) = value else {
        return Ok(None);
    };
    if allow_empty && raw.is_empty() {
        return Ok(None);
    }
    raw.parse::<i64>()
        .map(Some)
        .map_err(|_| onekit_error_response(StatusCode::BAD_REQUEST, "invalid request body"))
}

#[derive(Deserialize, Default)]
struct CreateGiftCardBody {
    #[serde(default)]
    code: Option<String>,
    #[serde(default)]
    paid_order_id: Option<String>,
    #[serde(default)]
    initial_amount: Option<f64>,
    #[serde(default)]
    customer_name: Option<String>,
    #[serde(default)]
    customer_email: Option<String>,
    #[serde(default)]
    expires_at: Option<String>,
}

#[derive(Deserialize, Default)]
struct RedeemGiftCardBody {
    #[serde(default)]
    code: Option<String>,
    #[serde(default)]
    order_id: Option<String>,
    #[serde(default)]
    amount: Option<f64>,
}

fn valid_email(value: &str) -> bool {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    let pattern = PATTERN
        .get_or_init(|| Regex::new(r"^[^@\s]+@[^@\s]+\.[^@\s]+$").expect("valid email regex"));
    pattern.is_match(value)
}

fn validate_create_request(req: &CreateGiftCardRequest) -> Vec<String> {
    let mut violations = Vec::new();
    if req.code.is_empty() {
        violations.push("code is required".to_string());
    }
    match req.paid_order_id {
        None => violations.push("paid_order_id is required".to_string()),
        Some(value) if value <= 0 => {
            violations.push("paid_order_id must be greater than 0".to_string())
        }
        Some(_) => {}
    }
    match req.initial_amount {
        None => violations.push("initial_amount is required".to_string()),
        Some(value) if value <= 0.0 => {
            violations.push("initial_amount must be greater than 0".to_string())
        }
        Some(_) => {}
    }
    if req.customer_name.is_empty() {
        violations.push("customer_name is required".to_string());
    }
    if req.customer_email.is_empty() {
        violations.push("customer_email is required".to_string());
    }
    if !req.customer_email.is_empty() && !valid_email(&req.customer_email) {
        violations.push("customer_email must be a valid email".to_string());
    }
    if req.expires_at.is_empty() {
        violations.push("expires_at is required".to_string());
    }
    violations
}

fn validate_get_by_code_request(req: &GetGiftCardByCodeRequest) -> Vec<String> {
    let mut violations = Vec::new();
    if req.code.is_empty() {
        violations.push("code is required".to_string());
    }
    violations
}

fn validate_redeem_request(req: &RedeemGiftCardRequest) -> Vec<String> {
    let mut violations = Vec::new();
    if req.code.is_empty() {
        violations.push("code is required".to_string());
    }
    match req.order_id {
        None => violations.push("order_id is required".to_string()),
        Some(value) if value <= 0 => violations.push("order_id must be greater than 0".to_string()),
        Some(_) => {}
    }
    match req.amount {
        None => violations.push("amount is required".to_string()),
        Some(value) if value <= 0.0 => violations.push("amount must be greater than 0".to_string()),
        Some(_) => {}
    }
    violations
}

async fn resolve_business(
    service: &GiftCardsService,
    auth_user: &AuthUser,
) -> Result<i64, Response> {
    service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
        .map_err(|_| onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED))
}

fn require_gift_card_manager(auth_user: &AuthUser) -> Result<(), Response> {
    if auth_user.has_app_permission(APP_POS, "pos:gift_cards:manage") {
        Ok(())
    } else {
        Err(onekit_error_response(
            StatusCode::FORBIDDEN,
            PERMISSION_DENIED,
        ))
    }
}

fn looks_like_date(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() == 10
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes[0..4].iter().all(u8::is_ascii_digit)
        && bytes[5..7].iter().all(u8::is_ascii_digit)
        && bytes[8..10].iter().all(u8::is_ascii_digit)
}

fn normalize_expires_at(raw: &str) -> Result<String, Response> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(String::new());
    }
    if looks_like_date(trimmed) && NaiveDate::parse_from_str(trimmed, "%Y-%m-%d").is_ok() {
        return Ok(trimmed.to_string());
    }
    if let Ok(parsed) = DateTime::parse_from_rfc3339(trimmed) {
        return Ok(parsed.with_timezone(&Utc).format("%Y-%m-%d").to_string());
    }
    Err(onekit_error_response(
        StatusCode::BAD_REQUEST,
        "expires_at must be a valid date in YYYY-MM-DD format",
    ))
}

async fn list_gift_cards(
    State(service): State<Arc<GiftCardsService>>,
    Extension(auth_user): Extension<AuthUser>,
) -> Response {
    let _ = ListGiftCardsRequest::default();
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let items = match service.list(business_id).await {
        Ok(items) => items,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list gift cards",
            )
        }
    };
    let response = ListGiftCardsResponse {
        gift_cards: items.into_iter().map(gift_card_payload).collect(),
    };
    json_response(StatusCode::OK, &JsonListGiftCardsResponse::from(response))
}

async fn create_gift_card(
    State(service): State<Arc<GiftCardsService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let body: CreateGiftCardBody = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let paid_order_id = match parse_encoded_i64(body.paid_order_id, false) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let req = CreateGiftCardRequest {
        code: body.code.unwrap_or_default(),
        paid_order_id,
        initial_amount: body.initial_amount,
        customer_name: body.customer_name.unwrap_or_default(),
        customer_email: body.customer_email.unwrap_or_default(),
        expires_at: body.expires_at.unwrap_or_default(),
    };
    let violations = validate_create_request(&req);
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    if let Err(response) = require_gift_card_manager(&auth_user) {
        return response;
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let code = req.code.trim().to_string();
    if code.is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Code is required");
    }
    let initial_amount = req.initial_amount.unwrap_or(0.0);
    if initial_amount <= 0.0 {
        return onekit_error_response(
            StatusCode::BAD_REQUEST,
            "Initial amount must be greater than zero",
        );
    }
    let expires_at = match normalize_expires_at(&req.expires_at) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let id = match service
        .create_for_owner(
            business_id,
            auth_user.user_id,
            GiftCardInput {
                paid_order_id: req.paid_order_id.unwrap_or(0),
                code,
                initial_amount,
                customer_name: req.customer_name.trim().to_string(),
                customer_email: req.customer_email.trim().to_string(),
                expires_at,
            },
        )
        .await
    {
        Ok(id) => id,
        Err(GiftCardError::CodeExists) => {
            return onekit_error_response(
                StatusCode::CONFLICT,
                "A gift card with this code already exists",
            )
        }
        Err(GiftCardError::InvalidTender) => {
            return onekit_error_response(
                StatusCode::BAD_REQUEST,
                "paid order is invalid or not fully paid",
            )
        }
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to create gift card",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &JsonCreateGiftCardResponse::from(CreateGiftCardResponse {
            gift_card_id: id,
            message: "Gift card created successfully".to_string(),
        }),
    )
}

async fn get_gift_card_by_code(
    State(service): State<Arc<GiftCardsService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_code): Path<String>,
) -> Response {
    let req = GetGiftCardByCodeRequest {
        code: raw_code.clone(),
    };
    let violations = validate_get_by_code_request(&req);
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let code = req.code.trim().to_string();
    if code.is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Code is required");
    }
    let card = match service.get_by_code(business_id, &code).await {
        Ok(card) => card,
        Err(GiftCardError::NotFound) => {
            return onekit_error_response(StatusCode::NOT_FOUND, "Gift card not found")
        }
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to fetch gift card",
            )
        }
    };
    let response = GetGiftCardByCodeResponse {
        gift_card: Some(Box::new(gift_card_payload(card))),
    };
    json_response(
        StatusCode::OK,
        &JsonGetGiftCardByCodeResponse::from(response),
    )
}

async fn redeem_gift_card(
    State(service): State<Arc<GiftCardsService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_code): Path<String>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let body: RedeemGiftCardBody = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let order_id = match parse_encoded_i64(body.order_id, false) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let _ = body.code;
    let req = RedeemGiftCardRequest {
        code: raw_code,
        order_id,
        amount: body.amount,
    };
    let violations = validate_redeem_request(&req);
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    if let Err(response) = require_gift_card_manager(&auth_user) {
        return response;
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let code = req.code.trim().to_string();
    if code.is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Code is required");
    }
    let amount = req.amount.unwrap_or(0.0);
    if amount <= 0.0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Amount must be greater than zero");
    }
    let card = match service
        .redeem_for_order(
            business_id,
            auth_user.user_id,
            RedeemInput {
                order_id: req.order_id.unwrap_or(0),
                code,
                amount,
            },
        )
        .await
    {
        Ok(card) => card,
        Err(GiftCardError::NotFound) => {
            return onekit_error_response(StatusCode::NOT_FOUND, "Gift card not found")
        }
        Err(GiftCardError::Inactive) => {
            return onekit_error_response(StatusCode::BAD_REQUEST, "Gift card is inactive")
        }
        Err(GiftCardError::Expired) => {
            return onekit_error_response(StatusCode::BAD_REQUEST, "Gift card has expired")
        }
        Err(GiftCardError::InsufficientBalance) => {
            return onekit_error_response(StatusCode::CONFLICT, "Insufficient gift card balance")
        }
        Err(GiftCardError::InvalidOrder) => {
            return onekit_error_response(
                StatusCode::BAD_REQUEST,
                "Invalid gift card order reference",
            )
        }
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to redeem gift card",
            )
        }
    };
    let response = RedeemGiftCardResponse {
        gift_card: Some(Box::new(gift_card_payload(card))),
        message: "Gift card redeemed successfully".to_string(),
    };
    json_response(StatusCode::OK, &JsonRedeemGiftCardResponse::from(response))
}
