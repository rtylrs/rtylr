use std::sync::Arc;

use axum::extract::{Path, RawQuery, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::authorization::APP_FINANCE;
use onion_platform::http::{
    json_response, onekit_error_response, parse_query_i64, validation_error_response,
};
use serde::Serialize;
use serde_json::Value;
use voxie_contracts::contracts::finance::quote::v1::types::{
    ConvertQuoteRequest, ConvertQuoteResponse, CreateQuoteRequest, CreateQuoteResponse,
    GetQuoteResponse, ListQuotesRequest, ListQuotesResponse, Quote as ContractQuote,
    QuoteLine as ContractQuoteLine, UpdateQuoteStatusRequest, UpdateQuoteStatusResponse,
};

use crate::application::QuotesService;
use crate::domain::{
    is_valid_quote_status, validate_quote_input, Quote as DomainQuote, QuoteError, QuoteInput,
};

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";

pub fn router(service: Arc<QuotesService>) -> Router {
    Router::new()
        .route(
            "/finance/quote/v1/quotes",
            get(list_quotes).post(create_quote),
        )
        .route("/finance/quote/v1/quotes/{id}", get(get_quote))
        .route(
            "/finance/quote/v1/quotes/{id}/status",
            axum::routing::patch(update_quote_status),
        )
        .route(
            "/finance/quote/v1/quotes/{id}/convert",
            axum::routing::post(convert_quote),
        )
        .with_state(service)
}

fn permission_denied() -> Response {
    onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED)
}

fn format_time(value: Option<chrono::NaiveDateTime>) -> String {
    value
        .map(|time| time.format("%Y-%m-%dT%H:%M:%SZ").to_string())
        .unwrap_or_else(|| "0001-01-01T00:00:00Z".to_string())
}

fn serialize_i64_string<S: serde::Serializer>(
    value: &i64,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(&value.to_string())
}

fn is_zero_i32(value: &i32) -> bool {
    *value == 0
}

fn is_zero_i64(value: &i64) -> bool {
    *value == 0
}

fn is_zero_f64(value: &f64) -> bool {
    *value == 0.0
}

fn is_false(value: &bool) -> bool {
    !*value
}

#[derive(Serialize)]
struct QuoteLineOutput {
    #[serde(skip_serializing_if = "String::is_empty")]
    description: String,
    #[serde(skip_serializing_if = "is_zero_i32")]
    quantity: i32,
    #[serde(skip_serializing_if = "is_zero_f64")]
    unit_price: f64,
    #[serde(skip_serializing_if = "is_zero_f64")]
    tax_rate: f64,
    #[serde(skip_serializing_if = "is_zero_f64")]
    total: f64,
}

impl From<ContractQuoteLine> for QuoteLineOutput {
    fn from(line: ContractQuoteLine) -> Self {
        Self {
            description: line.description,
            quantity: line.quantity,
            unit_price: line.unit_price,
            tax_rate: line.tax_rate,
            total: line.total,
        }
    }
}

#[derive(Serialize)]
struct QuoteOutput {
    #[serde(serialize_with = "serialize_i64_string")]
    id: i64,
    #[serde(serialize_with = "serialize_i64_string")]
    owner_id: i64,
    #[serde(skip_serializing_if = "String::is_empty")]
    customer_name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    customer_email: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    status: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    lines: Vec<QuoteLineOutput>,
    #[serde(skip_serializing_if = "is_zero_f64")]
    subtotal: f64,
    #[serde(skip_serializing_if = "is_zero_f64")]
    tax: f64,
    #[serde(skip_serializing_if = "is_zero_f64")]
    discount: f64,
    #[serde(skip_serializing_if = "is_zero_f64")]
    total: f64,
    #[serde(skip_serializing_if = "String::is_empty")]
    valid_until: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    notes: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    created_at: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    updated_at: String,
}

impl From<ContractQuote> for QuoteOutput {
    fn from(quote: ContractQuote) -> Self {
        Self {
            id: quote.id,
            owner_id: quote.owner_id,
            customer_name: quote.customer_name,
            customer_email: quote.customer_email,
            status: quote.status,
            lines: quote.lines.into_iter().map(QuoteLineOutput::from).collect(),
            subtotal: quote.subtotal,
            tax: quote.tax,
            discount: quote.discount,
            total: quote.total,
            valid_until: quote.valid_until,
            notes: quote.notes,
            created_at: quote.created_at,
            updated_at: quote.updated_at,
        }
    }
}

#[derive(Serialize)]
struct ListQuotesOutput {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    quotes: Vec<QuoteOutput>,
    #[serde(skip_serializing_if = "is_zero_i64")]
    page: i64,
    #[serde(skip_serializing_if = "is_zero_i64")]
    page_size: i64,
    #[serde(skip_serializing_if = "is_false")]
    has_more: bool,
}

impl From<ListQuotesResponse> for ListQuotesOutput {
    fn from(response: ListQuotesResponse) -> Self {
        Self {
            quotes: response.quotes.into_iter().map(QuoteOutput::from).collect(),
            page: response.page,
            page_size: response.page_size,
            has_more: response.has_more,
        }
    }
}

#[derive(Serialize)]
struct QuoteEnvelopeOutput {
    #[serde(skip_serializing_if = "Option::is_none")]
    quote: Option<QuoteOutput>,
}

impl From<CreateQuoteResponse> for QuoteEnvelopeOutput {
    fn from(response: CreateQuoteResponse) -> Self {
        Self {
            quote: response.quote.map(|quote| QuoteOutput::from(*quote)),
        }
    }
}

impl From<GetQuoteResponse> for QuoteEnvelopeOutput {
    fn from(response: GetQuoteResponse) -> Self {
        Self {
            quote: response.quote.map(|quote| QuoteOutput::from(*quote)),
        }
    }
}

#[derive(Serialize)]
struct MessageOutput {
    #[serde(skip_serializing_if = "String::is_empty")]
    message: String,
}

impl From<UpdateQuoteStatusResponse> for MessageOutput {
    fn from(response: UpdateQuoteStatusResponse) -> Self {
        Self {
            message: response.message,
        }
    }
}

#[derive(Serialize)]
struct ConvertQuoteOutput {
    #[serde(serialize_with = "serialize_i64_string")]
    invoice_id: i64,
    #[serde(skip_serializing_if = "String::is_empty")]
    message: String,
}

impl From<ConvertQuoteResponse> for ConvertQuoteOutput {
    fn from(response: ConvertQuoteResponse) -> Self {
        Self {
            invoice_id: response.invoice_id,
            message: response.message,
        }
    }
}

fn find_field<'a>(object: &'a serde_json::Map<String, Value>, name: &str) -> Option<&'a Value> {
    if let Some(value) = object.get(name) {
        return Some(value);
    }
    object
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .map(|(_, value)| value)
}

fn json_string_field(object: &serde_json::Map<String, Value>, name: &str) -> Result<String, ()> {
    match find_field(object, name) {
        None | Some(Value::Null) => Ok(String::new()),
        Some(Value::String(value)) => Ok(value.clone()),
        Some(_) => Err(()),
    }
}

fn json_i32_field(object: &serde_json::Map<String, Value>, name: &str) -> Result<i32, ()> {
    match find_field(object, name) {
        None | Some(Value::Null) => Ok(0),
        Some(Value::Number(number)) => {
            let value = number.as_i64().ok_or(())?;
            if value < i64::from(i32::MIN) || value > i64::from(i32::MAX) {
                return Err(());
            }
            Ok(value as i32)
        }
        Some(_) => Err(()),
    }
}

fn json_f64_field(object: &serde_json::Map<String, Value>, name: &str) -> Result<f64, ()> {
    match find_field(object, name) {
        None | Some(Value::Null) => Ok(0.0),
        Some(Value::Number(number)) => number.as_f64().ok_or(()),
        Some(_) => Err(()),
    }
}

fn unmarshal_quote_lines(items: &str) -> Vec<ContractQuoteLine> {
    if items.is_empty() {
        return Vec::new();
    }
    let Ok(value) = serde_json::from_str::<Value>(items) else {
        return Vec::new();
    };
    if value.is_null() {
        return Vec::new();
    }
    let Some(array) = value.as_array() else {
        return Vec::new();
    };
    let mut lines = Vec::with_capacity(array.len());
    for item in array {
        if item.is_null() {
            lines.push(ContractQuoteLine::default());
            continue;
        }
        let Some(object) = item.as_object() else {
            return Vec::new();
        };
        let description = match json_string_field(object, "description") {
            Ok(value) => value,
            Err(()) => return Vec::new(),
        };
        let quantity = match json_i32_field(object, "quantity") {
            Ok(value) => value,
            Err(()) => return Vec::new(),
        };
        let unit_price = match json_f64_field(object, "unit_price") {
            Ok(value) => value,
            Err(()) => return Vec::new(),
        };
        let tax_rate = match json_f64_field(object, "tax_rate") {
            Ok(value) => value,
            Err(()) => return Vec::new(),
        };
        let total = match json_f64_field(object, "total") {
            Ok(value) => value,
            Err(()) => return Vec::new(),
        };
        lines.push(ContractQuoteLine {
            description,
            quantity,
            unit_price,
            tax_rate,
            total,
        });
    }
    lines
}

#[derive(Serialize)]
struct StoredQuoteLine<'a> {
    description: &'a str,
    quantity: i32,
    unit_price: f64,
    tax_rate: f64,
    total: f64,
}

fn marshal_quote_lines(lines: &[ContractQuoteLine]) -> Result<String, ()> {
    let stored: Vec<StoredQuoteLine<'_>> = lines
        .iter()
        .map(|line| StoredQuoteLine {
            description: &line.description,
            quantity: line.quantity,
            unit_price: line.unit_price,
            tax_rate: line.tax_rate,
            total: line.total,
        })
        .collect();
    let mut encoded = onion_platform::json::encode_go_json(&stored).map_err(|_| ())?;
    if encoded.ends_with(b"\n") {
        encoded.pop();
    }
    String::from_utf8(encoded).map_err(|_| ())
}

fn quote_payload(quote: DomainQuote) -> ContractQuote {
    let valid_until = quote
        .valid_until
        .map(|date| date.format("%Y-%m-%d").to_string())
        .unwrap_or_else(|| "0001-01-01".to_string());
    ContractQuote {
        id: quote.id,
        owner_id: quote.owner_id,
        customer_name: quote.customer_name,
        customer_email: quote.customer_email,
        status: quote.status,
        lines: unmarshal_quote_lines(&quote.items),
        subtotal: quote.subtotal,
        tax: quote.tax,
        discount: quote.discount,
        total: quote.total,
        valid_until,
        notes: quote.notes,
        created_at: format_time(quote.created_at),
        updated_at: format_time(quote.updated_at),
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

fn parse_path_id(raw: &str) -> Result<i64, Response> {
    raw.parse::<i64>().map_err(|_| {
        onekit_error_response(
            StatusCode::BAD_REQUEST,
            "invalid path parameter id: must be an integer",
        )
    })
}

fn require_quote_permission(
    auth_user: Option<&AuthUser>,
    permission: &str,
) -> Result<(), Response> {
    match auth_user {
        Some(user) if user.has_app_permission(APP_FINANCE, permission) => Ok(()),
        _ => Err(permission_denied()),
    }
}

async fn resolve_business(service: &QuotesService, auth_user: &AuthUser) -> Result<i64, Response> {
    service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
        .map_err(|_| permission_denied())
}

fn validate_create_quote_generated(req: &CreateQuoteRequest) -> Vec<String> {
    let mut violations = Vec::new();
    if req.customer_name.is_empty() {
        violations.push("customer_name is required".to_string());
    }
    if req.lines.is_empty() {
        violations.push("lines must have at least 1 items".to_string());
    }
    if req.subtotal < 0.0 {
        violations.push("subtotal must be greater than or equal to 0".to_string());
    }
    if req.tax < 0.0 {
        violations.push("tax must be greater than or equal to 0".to_string());
    }
    if req.valid_until.is_empty() {
        violations.push("valid_until is required".to_string());
    }
    if req.discount.is_none() {
        violations.push("discount is required".to_string());
    }
    if let Some(discount) = req.discount {
        if discount < 0.0 {
            violations.push("discount must be greater than or equal to 0".to_string());
        }
    }
    if req.total < 0.0 {
        violations.push("total must be greater than or equal to 0".to_string());
    }
    violations
}

fn validate_update_quote_status_generated(req: &UpdateQuoteStatusRequest) -> Vec<String> {
    let mut violations = Vec::new();
    if req.id <= 0 {
        violations.push("id must be greater than 0".to_string());
    }
    if let Some(body) = &req.body {
        let mut body_violations = Vec::new();
        if body.status.is_empty() {
            body_violations.push("status is required");
        }
        if !body_violations.is_empty() {
            violations.push(format!("body: {}", body_violations.join("; ")));
        }
    }
    violations
}

async fn list_quotes(
    State(service): State<Arc<QuotesService>>,
    auth_user: Option<Extension<AuthUser>>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let page = match parse_query_i64(raw_query.as_deref(), "page") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let page_size = match parse_query_i64(raw_query.as_deref(), "page_size") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let auth_user = auth_user.map(|Extension(user)| user);
    if let Err(response) = require_quote_permission(auth_user.as_ref(), "finance:quotes:view") {
        return response;
    }
    let Some(auth_user) = auth_user.as_ref() else {
        return permission_denied();
    };
    let business_id = match resolve_business(&service, auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let page = if page < 1 { 1 } else { page };
    let page_size = if page_size < 1 { 50 } else { page_size };
    let (quotes, has_more) = match service.list(business_id, page, page_size).await {
        Ok(result) => result,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list quotes",
            )
        }
    };
    let response = ListQuotesResponse {
        quotes: quotes.into_iter().map(quote_payload).collect(),
        page,
        page_size,
        has_more,
    };
    json_response(StatusCode::OK, &ListQuotesOutput::from(response))
}

async fn create_quote(
    State(service): State<Arc<QuotesService>>,
    auth_user: Option<Extension<AuthUser>>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: CreateQuoteRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let violations = validate_create_quote_generated(&req);
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    let auth_user = auth_user.map(|Extension(user)| user);
    if let Err(response) = require_quote_permission(auth_user.as_ref(), "finance:quotes:manage") {
        return response;
    }
    let Some(auth_user) = auth_user.as_ref() else {
        return permission_denied();
    };
    let business_id = match resolve_business(&service, auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let status = if req.status.is_empty() {
        "draft".to_string()
    } else {
        req.status.clone()
    };
    let mut input = QuoteInput {
        customer_name: req.customer_name.clone(),
        customer_email: req.customer_email.clone(),
        status,
        items: String::new(),
        subtotal: req.subtotal,
        tax: req.tax,
        discount: req.discount.unwrap_or(0.0),
        total: req.total,
        valid_until: req.valid_until.clone(),
        notes: req.notes.clone(),
    };
    if let Err(error) = validate_quote_input(&input) {
        return onekit_error_response(StatusCode::BAD_REQUEST, &error);
    }
    let items = match marshal_quote_lines(&req.lines) {
        Ok(items) => items,
        Err(()) => return onekit_error_response(StatusCode::BAD_REQUEST, "Invalid quote lines"),
    };
    input.items = items;
    let id = match service.create(business_id, &input).await {
        Ok(id) => id,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to create quote",
            )
        }
    };
    let quote = match service.get_by_id(business_id, id).await {
        Ok(quote) => quote,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Quote created but failed to load",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &QuoteEnvelopeOutput::from(CreateQuoteResponse {
            quote: Some(Box::new(quote_payload(quote))),
        }),
    )
}

async fn get_quote(
    State(service): State<Arc<QuotesService>>,
    auth_user: Option<Extension<AuthUser>>,
    Path(raw_id): Path<String>,
) -> Response {
    let id = match parse_path_id(&raw_id) {
        Ok(id) => id,
        Err(response) => return response,
    };
    if id <= 0 {
        return validation_error_response(vec!["id must be greater than 0".to_string()]);
    }
    let auth_user = auth_user.map(|Extension(user)| user);
    if let Err(response) = require_quote_permission(auth_user.as_ref(), "finance:quotes:view") {
        return response;
    }
    let Some(auth_user) = auth_user.as_ref() else {
        return permission_denied();
    };
    let business_id = match resolve_business(&service, auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    match service.get_by_id(business_id, id).await {
        Ok(quote) => json_response(
            StatusCode::OK,
            &QuoteEnvelopeOutput::from(GetQuoteResponse {
                quote: Some(Box::new(quote_payload(quote))),
            }),
        ),
        Err(_) => onekit_error_response(StatusCode::NOT_FOUND, "Quote not found"),
    }
}

async fn update_quote_status(
    State(service): State<Arc<QuotesService>>,
    auth_user: Option<Extension<AuthUser>>,
    Path(raw_id): Path<String>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let decoded: UpdateQuoteStatusRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let id = match parse_path_id(&raw_id) {
        Ok(id) => id,
        Err(response) => return response,
    };
    let req = UpdateQuoteStatusRequest {
        id,
        body: decoded.body,
    };
    let violations = validate_update_quote_status_generated(&req);
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    let auth_user = auth_user.map(|Extension(user)| user);
    if let Err(response) = require_quote_permission(auth_user.as_ref(), "finance:quotes:manage") {
        return response;
    }
    let Some(auth_user) = auth_user.as_ref() else {
        return permission_denied();
    };
    let business_id = match resolve_business(&service, auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let Some(body) = req.body else {
        return onekit_error_response(StatusCode::BAD_REQUEST, "status is required");
    };
    if body.status.is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "status is required");
    }
    if !is_valid_quote_status(&body.status) {
        return onekit_error_response(StatusCode::BAD_REQUEST, "invalid quote status");
    }
    match service
        .update_status(business_id, req.id, &body.status)
        .await
    {
        Ok(()) => json_response(
            StatusCode::OK,
            &MessageOutput::from(UpdateQuoteStatusResponse {
                message: "Quote status updated successfully".to_string(),
            }),
        ),
        Err(QuoteError::NotFound) => {
            onekit_error_response(StatusCode::NOT_FOUND, "Quote not found")
        }
        Err(_) => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to update quote status",
        ),
    }
}

async fn convert_quote(
    State(service): State<Arc<QuotesService>>,
    auth_user: Option<Extension<AuthUser>>,
    Path(raw_id): Path<String>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let _decoded: ConvertQuoteRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let id = match parse_path_id(&raw_id) {
        Ok(id) => id,
        Err(response) => return response,
    };
    if id <= 0 {
        return validation_error_response(vec!["id must be greater than 0".to_string()]);
    }
    let auth_user = auth_user.map(|Extension(user)| user);
    if let Err(response) = require_quote_permission(auth_user.as_ref(), "finance:quotes:manage") {
        return response;
    }
    let Some(auth_user) = auth_user.as_ref() else {
        return permission_denied();
    };
    let business_id = match resolve_business(&service, auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    match service.convert_to_invoice(business_id, id).await {
        Ok(invoice_id) => json_response(
            StatusCode::OK,
            &ConvertQuoteOutput::from(ConvertQuoteResponse {
                invoice_id,
                message: "Quote converted to invoice successfully".to_string(),
            }),
        ),
        Err(_) => {
            onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to convert quote")
        }
    }
}
