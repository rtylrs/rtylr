use std::sync::Arc;

use axum::extract::{Path, RawQuery, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::http::{
    json_response, onekit_error_response, parse_query_i64, validation_error_response,
};
use serde::Serialize;
use voxie_contracts::contracts::finance::bill::v1::types::{
    Bill as ContractBill, CreateBillRequest, CreateBillResponse, DeleteBillResponse,
    GetBillResponse, ListBillsResponse, UpdateBillBody, UpdateBillRequest, UpdateBillResponse,
};

use crate::application::BillsService;
use crate::domain::{
    from_float64, validate_bill_create_input, validate_bill_input, Bill as DomainBill, BillError,
    BillInput,
};

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";

pub fn router(service: Arc<BillsService>) -> Router {
    Router::new()
        .route("/finance/bill/v1/bills", get(list_bills).post(create_bill))
        .route(
            "/finance/bill/v1/bills/{id}",
            axum::routing::put(update_bill)
                .get(get_bill)
                .delete(delete_bill),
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

fn serialize_option_i64_string<S: serde::Serializer>(
    value: &Option<i64>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    match value {
        Some(value) => serializer.serialize_str(&value.to_string()),
        None => serializer.serialize_none(),
    }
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
struct BillOutput {
    #[serde(serialize_with = "serialize_i64_string")]
    id: i64,
    #[serde(serialize_with = "serialize_i64_string")]
    owner_id: i64,
    #[serde(
        skip_serializing_if = "Option::is_none",
        serialize_with = "serialize_option_i64_string"
    )]
    supplier_id: Option<i64>,
    #[serde(skip_serializing_if = "String::is_empty")]
    supplier_name: String,
    #[serde(
        skip_serializing_if = "Option::is_none",
        serialize_with = "serialize_option_i64_string"
    )]
    purchase_order_id: Option<i64>,
    #[serde(skip_serializing_if = "is_zero_f64")]
    amount: f64,
    #[serde(skip_serializing_if = "String::is_empty")]
    currency: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    due_date: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    status: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    description: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    created_at: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    updated_at: String,
}

impl From<ContractBill> for BillOutput {
    fn from(bill: ContractBill) -> Self {
        Self {
            id: bill.id,
            owner_id: bill.owner_id,
            supplier_id: bill.supplier_id,
            supplier_name: bill.supplier_name,
            purchase_order_id: bill.purchase_order_id,
            amount: bill.amount,
            currency: bill.currency,
            due_date: bill.due_date,
            status: bill.status,
            description: bill.description,
            created_at: bill.created_at,
            updated_at: bill.updated_at,
        }
    }
}

#[derive(Serialize)]
struct ListBillsOutput {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    bills: Vec<BillOutput>,
    #[serde(skip_serializing_if = "is_zero_i64")]
    page: i64,
    #[serde(skip_serializing_if = "is_zero_i64")]
    page_size: i64,
    #[serde(skip_serializing_if = "is_false")]
    has_more: bool,
}

impl From<ListBillsResponse> for ListBillsOutput {
    fn from(response: ListBillsResponse) -> Self {
        Self {
            bills: response.bills.into_iter().map(BillOutput::from).collect(),
            page: response.page,
            page_size: response.page_size,
            has_more: response.has_more,
        }
    }
}

#[derive(Serialize)]
struct CreateBillOutput {
    #[serde(serialize_with = "serialize_i64_string")]
    id: i64,
    #[serde(skip_serializing_if = "String::is_empty")]
    message: String,
}

impl From<CreateBillResponse> for CreateBillOutput {
    fn from(response: CreateBillResponse) -> Self {
        Self {
            id: response.id,
            message: response.message,
        }
    }
}

#[derive(Serialize)]
struct GetBillOutput {
    #[serde(skip_serializing_if = "Option::is_none")]
    bill: Option<BillOutput>,
}

impl From<GetBillResponse> for GetBillOutput {
    fn from(response: GetBillResponse) -> Self {
        Self {
            bill: response.bill.map(|bill| BillOutput::from(*bill)),
        }
    }
}

#[derive(Serialize)]
struct MessageOutput {
    #[serde(skip_serializing_if = "String::is_empty")]
    message: String,
}

impl From<UpdateBillResponse> for MessageOutput {
    fn from(response: UpdateBillResponse) -> Self {
        Self {
            message: response.message,
        }
    }
}

impl From<DeleteBillResponse> for MessageOutput {
    fn from(response: DeleteBillResponse) -> Self {
        Self {
            message: response.message,
        }
    }
}

fn bill_payload(bill: DomainBill) -> ContractBill {
    let supplier_id = if bill.supplier_id != 0 {
        Some(bill.supplier_id)
    } else {
        None
    };
    ContractBill {
        id: bill.id,
        owner_id: bill.owner_id,
        supplier_id,
        supplier_name: bill.supplier_name,
        purchase_order_id: bill.purchase_order_id,
        amount: bill.amount_cents as f64 / 100.0,
        currency: bill.currency,
        due_date: bill.due_date.format("%Y-%m-%d").to_string(),
        status: bill.status,
        description: bill.description,
        created_at: format_time(bill.created_at),
        updated_at: format_time(bill.updated_at),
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

fn decode_optional_body<T: serde::de::DeserializeOwned>(
    bytes: &[u8],
) -> Result<Option<T>, Response> {
    if is_empty_json(bytes) {
        return Ok(None);
    }
    serde_json::from_slice::<Option<T>>(bytes)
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

fn authenticated(auth_user: Option<Extension<AuthUser>>) -> Result<AuthUser, Response> {
    match auth_user {
        Some(Extension(user)) => Ok(user),
        None => Err(onekit_error_response(
            StatusCode::UNAUTHORIZED,
            "unauthorized",
        )),
    }
}

async fn resolve_business(service: &BillsService, auth_user: &AuthUser) -> Result<i64, Response> {
    service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
        .map_err(|_| permission_denied())
}

fn validate_create_bill_generated(req: &CreateBillRequest) -> Vec<String> {
    let mut violations = Vec::new();
    if req.supplier_name.is_empty() {
        violations.push("supplier_name is required".to_string());
    }
    if req.amount < 0.0 {
        violations.push("amount must be greater than or equal to 0".to_string());
    }
    if req.currency.is_empty() {
        violations.push("currency is required".to_string());
    }
    if req.due_date.is_empty() {
        violations.push("due_date is required".to_string());
    }
    if req.status.is_empty() {
        violations.push("status is required".to_string());
    }
    if req.description.is_empty() {
        violations.push("description is required".to_string());
    }
    violations
}

fn validate_update_bill_generated(req: &UpdateBillRequest) -> Vec<String> {
    let mut violations = Vec::new();
    if req.id <= 0 {
        violations.push("id must be greater than 0".to_string());
    }
    if let Some(body) = &req.body {
        let mut body_violations = Vec::new();
        if body.amount < 0.0 {
            body_violations.push("amount must be greater than or equal to 0");
        }
        if body.currency.is_empty() {
            body_violations.push("currency is required");
        }
        if body.due_date.is_empty() {
            body_violations.push("due_date is required");
        }
        if body.status.is_empty() {
            body_violations.push("status is required");
        }
        if body.description.is_empty() {
            body_violations.push("description is required");
        }
        if !body_violations.is_empty() {
            violations.push(format!("body: {}", body_violations.join("; ")));
        }
    }
    violations
}

fn merge_bill_update_input(
    current: &DomainBill,
    body: &UpdateBillBody,
) -> Result<BillInput, String> {
    let mut input = BillInput {
        payment: match (&body.payment_method, &body.paid_on) {
            (None, None) => None,
            (Some(method), Some(date))
                if body.status == "paid"
                    && matches!(
                        method.as_str(),
                        "cash" | "card" | "bank_transfer" | "whish" | "omt" | "other"
                    ) =>
            {
                let day = crate::domain::parse_date_strict(date)
                    .filter(|day| day.to_string() == *date && date.as_str() >= "1000-01-01")
                    .ok_or("Invalid payment date")?;
                Some((method.clone(), day))
            }
            _ => return Err("A bill payment requires a method, date and paid status".into()),
        },
        supplier_id: current.supplier_id,
        supplier_name: current.supplier_name.clone(),
        purchase_order_id: current.purchase_order_id,
        amount_cents: current.amount_cents,
        currency: current.currency.clone(),
        due_date: current.due_date.format("%Y-%m-%d").to_string(),
        status: current.status.clone(),
        description: current.description.clone(),
    };
    if let Some(supplier_id) = body.supplier_id {
        input.supplier_id = supplier_id;
    }
    if !body.supplier_name.is_empty() {
        input.supplier_name = body.supplier_name.clone();
    }
    if let Some(purchase_order_id) = body.purchase_order_id {
        input.purchase_order_id = Some(purchase_order_id);
    }
    if body.amount != 0.0 {
        let amount = from_float64(body.amount)
            .ok_or_else(|| "amount must be a valid monetary value".to_string())?;
        input.amount_cents = amount;
    }
    if !body.currency.is_empty() {
        input.currency = body.currency.clone();
    }
    if !body.due_date.is_empty() {
        input.due_date = body.due_date.clone();
    }
    if !body.status.is_empty() {
        input.status = body.status.clone();
    }
    if !body.description.is_empty() {
        input.description = body.description.clone();
    }
    Ok(input)
}

async fn list_bills(
    State(service): State<Arc<BillsService>>,
    auth_user: Option<Extension<AuthUser>>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let supplier_id = match parse_query_i64(raw_query.as_deref(), "supplier_id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let purchase_order_id = match parse_query_i64(raw_query.as_deref(), "purchase_order_id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let page = match parse_query_i64(raw_query.as_deref(), "page") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let page_size = match parse_query_i64(raw_query.as_deref(), "page_size") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let auth_user = match authenticated(auth_user) {
        Ok(user) => user,
        Err(response) => return response,
    };
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let supplier_filter = if supplier_id > 0 {
        Some(supplier_id)
    } else {
        None
    };
    let purchase_order_filter = if purchase_order_id > 0 {
        Some(purchase_order_id)
    } else {
        None
    };
    let result = if supplier_filter.is_some() || purchase_order_filter.is_some() {
        service
            .list_filtered_page(
                business_id,
                supplier_filter,
                purchase_order_filter,
                page,
                page_size,
            )
            .await
    } else {
        service.list_page(business_id, page, page_size).await
    };
    let page = match result {
        Ok(page) => page,
        Err(_) => {
            return onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to list bills")
        }
    };
    let response = ListBillsResponse {
        bills: page.bills.into_iter().map(bill_payload).collect(),
        page: page.page,
        page_size: page.page_size,
        has_more: page.has_more,
    };
    json_response(StatusCode::OK, &ListBillsOutput::from(response))
}

async fn create_bill(
    State(service): State<Arc<BillsService>>,
    auth_user: Option<Extension<AuthUser>>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: CreateBillRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let violations = validate_create_bill_generated(&req);
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    let auth_user = match authenticated(auth_user) {
        Ok(user) => user,
        Err(response) => return response,
    };
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let amount_cents = match from_float64(req.amount) {
        Some(amount) => amount,
        None => {
            return onekit_error_response(
                StatusCode::BAD_REQUEST,
                "amount must be a valid monetary value",
            )
        }
    };
    let input = BillInput {
        payment: None,
        supplier_id: req.supplier_id.unwrap_or(0),
        supplier_name: req.supplier_name,
        purchase_order_id: req.purchase_order_id,
        amount_cents,
        currency: req.currency,
        due_date: req.due_date,
        status: req.status,
        description: req.description,
    };
    if let Err(error) = validate_bill_create_input(&input) {
        return onekit_error_response(StatusCode::BAD_REQUEST, &error);
    }
    match service.create(business_id, &input).await {
        Ok(id) => json_response(
            StatusCode::OK,
            &CreateBillOutput::from(CreateBillResponse {
                id,
                message: "Bill created successfully".to_string(),
            }),
        ),
        Err(BillError::ReferenceNotFound) => onekit_error_response(
            StatusCode::BAD_REQUEST,
            "Supplier or purchase order is not available in this business",
        ),
        Err(_) => onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to create bill"),
    }
}

async fn update_bill(
    State(service): State<Arc<BillsService>>,
    auth_user: Option<Extension<AuthUser>>,
    Path(raw_id): Path<String>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let body: Option<Box<UpdateBillBody>> = match decode_optional_body(&bytes) {
        Ok(value) => value.map(Box::new),
        Err(response) => return response,
    };
    let id = match parse_path_id(&raw_id) {
        Ok(id) => id,
        Err(response) => return response,
    };
    let req = UpdateBillRequest { id, body };
    let violations = validate_update_bill_generated(&req);
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    let auth_user = match authenticated(auth_user) {
        Ok(user) => user,
        Err(response) => return response,
    };
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let Some(body) = req.body else {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Bill body is required");
    };
    let current = match service.get_bill(business_id, req.id).await {
        Ok(bill) => bill,
        Err(BillError::NotFound) => {
            return onekit_error_response(StatusCode::NOT_FOUND, "Bill not found")
        }
        Err(_) => {
            return onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to load bill")
        }
    };
    let input = match merge_bill_update_input(&current, &body) {
        Ok(input) => input,
        Err(message) => return onekit_error_response(StatusCode::BAD_REQUEST, &message),
    };
    if let Err(error) = validate_bill_input(&input) {
        return onekit_error_response(StatusCode::BAD_REQUEST, &error);
    }
    match service.update(business_id, req.id, &input).await {
        Ok(()) => json_response(
            StatusCode::OK,
            &MessageOutput::from(UpdateBillResponse {
                message: "Bill updated successfully".to_string(),
            }),
        ),
        Err(BillError::NotFound) => onekit_error_response(StatusCode::NOT_FOUND, "Bill not found"),
        Err(BillError::FuturePaymentDate) => onekit_error_response(
            StatusCode::BAD_REQUEST,
            "Payment date must not be in the future",
        ),
        Err(BillError::InvalidStatusTransition) | Err(BillError::PaidBillImmutable) => {
            onekit_error_response(
                StatusCode::CONFLICT,
                "Paid bills cannot be changed and bill status transitions are one-way",
            )
        }
        Err(BillError::ReferenceNotFound) => onekit_error_response(
            StatusCode::BAD_REQUEST,
            "Purchase order is not available in this business",
        ),
        Err(BillError::FromTill) => onekit_error_response(
            StatusCode::CONFLICT,
            "This bill came from the till and is already in the journal, so its amount, currency and supplier cannot change",
        ),
        Err(BillError::BelowPaid) => onekit_error_response(
            StatusCode::CONFLICT,
            "The amount cannot be less than what is already paid",
        ),
        Err(_) => onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to update bill"),
    }
}

async fn get_bill(
    State(service): State<Arc<BillsService>>,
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
    let auth_user = match authenticated(auth_user) {
        Ok(user) => user,
        Err(response) => return response,
    };
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    match service.get_bill(business_id, id).await {
        Ok(bill) => json_response(
            StatusCode::OK,
            &GetBillOutput::from(GetBillResponse {
                bill: Some(Box::new(bill_payload(bill))),
            }),
        ),
        Err(BillError::NotFound) => onekit_error_response(StatusCode::NOT_FOUND, "Bill not found"),
        Err(_) => onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to get bill"),
    }
}

async fn delete_bill(
    State(service): State<Arc<BillsService>>,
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
    let auth_user = match authenticated(auth_user) {
        Ok(user) => user,
        Err(response) => return response,
    };
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    match service.delete_bill(business_id, id).await {
        Ok(()) => json_response(
            StatusCode::OK,
            &MessageOutput::from(DeleteBillResponse {
                message: "Bill deleted successfully".to_string(),
            }),
        ),
        Err(BillError::NotFound) => onekit_error_response(StatusCode::NOT_FOUND, "Bill not found"),
        Err(BillError::PaidBillImmutable) => {
            onekit_error_response(StatusCode::CONFLICT, "Paid bills cannot be deleted")
        }
        Err(BillError::FromTill) => onekit_error_response(
            StatusCode::CONFLICT,
            "This bill came from the till and is already in the journal, so it cannot be deleted",
        ),
        Err(BillError::PartPaid) => onekit_error_response(
            StatusCode::CONFLICT,
            "Part of this bill is paid, so it cannot be deleted",
        ),
        Err(_) => onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to delete bill"),
    }
}
