use std::collections::BTreeMap;
use std::sync::Arc;

use axum::extract::{Path, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::Extension;
use chrono::NaiveDateTime;
use onion_platform::auth::AuthUser;
use onion_platform::http::{
    first_query_value, json_response, json_response_preserving_numbers, onekit_error_response,
};
use serde::de::DeserializeOwned;
use serde::ser::Error as _;
use serde::{Deserialize, Serialize, Serializer};
use serde_json::{Map, Value};

use crate::api::admin::delete_user_message;
use crate::api::common::{
    invalid_json_message, raw_resource_auth, read_request_body, resource_auth, BODY_LIMIT,
};
use crate::application::ConsoleService;
use crate::domain::{
    parse_optional_time, AddonCatalogRow, AddonGrantRow, ConsoleError, GrantRow, ResourceColumnRow,
};

#[derive(Clone, Copy, Default)]
struct MoneyAmount(i64);

impl Serialize for MoneyAmount {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let raw = onion_platform::money::format_cents(self.0);
        let value =
            serde_json::value::RawValue::from_string(raw).map_err(serde::ser::Error::custom)?;
        let raw_ref: &serde_json::value::RawValue = &*value;
        raw_ref.serialize(serializer)
    }
}

fn format_time(value: Option<NaiveDateTime>) -> String {
    value
        .map(|time| time.format("%Y-%m-%dT%H:%M:%SZ").to_string())
        .unwrap_or_default()
}

fn optional_time(value: Option<NaiveDateTime>) -> Option<String> {
    value.map(|time| time.format("%Y-%m-%dT%H:%M:%SZ").to_string())
}

fn decimal_string_to_money(value: Option<String>) -> i64 {
    value
        .and_then(|value| onion_platform::money::from_string(&value))
        .unwrap_or(0)
}

#[derive(Serialize)]
struct ResourceTablePayload {
    name: String,
    comment: String,
}

#[derive(Serialize)]
struct ListResourcesPayload {
    tables: Vec<ResourceTablePayload>,
}

#[derive(Serialize)]
struct ResourceColumnPayload {
    name: String,
    data_type: String,
    is_nullable: bool,
    is_primary: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    default: Option<String>,
    extra: String,
    comment: String,
    writable: bool,
}

fn column_payload(column: &ResourceColumnRow) -> ResourceColumnPayload {
    let extra_lower = column.extra.to_lowercase();
    let writable = !column.is_primary
        && !extra_lower.contains("auto_increment")
        && !extra_lower.contains("generated");
    ResourceColumnPayload {
        name: column.name.clone(),
        data_type: column.data_type.clone(),
        is_nullable: column.is_nullable,
        is_primary: column.is_primary,
        default: column.default.clone(),
        extra: column.extra.clone(),
        comment: column.comment.clone().unwrap_or_default(),
        writable,
    }
}

#[derive(Serialize)]
struct DescribeResourcePayload {
    table: String,
    primary_key: String,
    columns: Vec<ResourceColumnPayload>,
}

#[derive(Serialize)]
struct ListResourceRowsPayload {
    table: String,
    primary_key: String,
    columns: Vec<ResourceColumnPayload>,
    rows: Vec<BTreeMap<String, Option<String>>>,
    total: i64,
    limit: i64,
    offset: i64,
}

#[derive(Serialize)]
struct GetResourceRowPayload {
    table: String,
    primary_key: String,
    columns: Vec<ResourceColumnPayload>,
    row: BTreeMap<String, Option<String>>,
}

#[derive(Serialize)]
struct CreateResourceRowPayload {
    id: i64,
    message: String,
}

#[derive(Serialize)]
struct MutationPayload {
    message: String,
}

#[derive(Serialize)]
struct GrantPayload {
    id: i64,
    user_id: i64,
    user_name: String,
    user_email: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    business_id: Option<i64>,
    business_name: String,
    active_seat_count: i64,
    included_seat_limit: i64,
    plan_id: i64,
    plan_name: String,
    granted_by: i64,
    granter_name: String,
    note: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    expires_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    revoked_at: Option<String>,
    created_at: String,
}

fn grant_payload(row: GrantRow) -> GrantPayload {
    GrantPayload {
        id: row.id,
        user_id: row.owner_id.unwrap_or(0),
        user_name: row.owner_name.unwrap_or_default(),
        user_email: row.owner_email.unwrap_or_default(),
        business_id: row.business_id,
        business_name: row.business_name.unwrap_or_default(),
        active_seat_count: row.active_seat_count,
        included_seat_limit: row.included_seat_limit,
        plan_id: row.plan_id,
        plan_name: row.plan_name,
        granted_by: row.granted_by,
        granter_name: row.granter_name.unwrap_or_default(),
        note: row.note.unwrap_or_default(),
        expires_at: optional_time(row.expires_at),
        revoked_at: optional_time(row.revoked_at),
        created_at: format_time(row.created_at),
    }
}

#[derive(Serialize)]
struct ListGrantsPayload {
    grants: Vec<GrantPayload>,
    total: i64,
}

#[derive(Serialize)]
struct CreateGrantPayload {
    grant: GrantPayload,
    message: String,
}

#[derive(Serialize)]
struct AddonPayload {
    id: String,
    name: String,
    description: String,
    icon: String,
    price: MoneyAmount,
    is_free: bool,
    sort_order: i64,
}

fn addon_payload(row: AddonCatalogRow) -> AddonPayload {
    AddonPayload {
        id: row.id,
        name: row.name,
        description: row.description.unwrap_or_default(),
        icon: row.icon.unwrap_or_default(),
        price: MoneyAmount(decimal_string_to_money(row.price)),
        is_free: row.is_free.unwrap_or(false),
        sort_order: row.sort_order.unwrap_or(0),
    }
}

#[derive(Serialize)]
struct ListAddonsPayload {
    addons: Vec<AddonPayload>,
}

#[derive(Serialize)]
struct AddonGrantPayload {
    id: i64,
    user_id: i64,
    user_name: String,
    user_email: String,
    business_id: i64,
    business_name: String,
    addon_id: String,
    addon_name: String,
    addon_price: MoneyAmount,
    granted_by: i64,
    granter_name: String,
    note: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    expires_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    revoked_at: Option<String>,
    enabled_by_grant: bool,
    created_at: String,
}

fn addon_grant_payload(row: AddonGrantRow) -> AddonGrantPayload {
    AddonGrantPayload {
        id: row.id,
        user_id: row.owner_id.unwrap_or(0),
        user_name: row.owner_name.unwrap_or_default(),
        user_email: row.owner_email.unwrap_or_default(),
        business_id: row.business_id,
        business_name: row.business_name.unwrap_or_default(),
        addon_id: row.addon_id,
        addon_name: row.addon_name,
        addon_price: MoneyAmount(decimal_string_to_money(row.addon_price)),
        granted_by: row.granted_by,
        granter_name: row.granter_name.unwrap_or_default(),
        note: row.note.unwrap_or_default(),
        expires_at: optional_time(row.expires_at),
        revoked_at: optional_time(row.revoked_at),
        enabled_by_grant: row.enabled_by_grant,
        created_at: format_time(row.created_at),
    }
}

#[derive(Serialize)]
struct ListAddonGrantsPayload {
    grants: Vec<AddonGrantPayload>,
    total: i64,
}

#[derive(Serialize)]
struct CreateAddonGrantPayload {
    grant: AddonGrantPayload,
    message: String,
}

fn invalid_request() -> Response {
    onekit_error_response(StatusCode::BAD_REQUEST, "Invalid request")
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

async fn legacy_post_value(request: Request) -> Result<Option<Value>, Response> {
    let (_parts, body) = request.into_parts();
    let bytes = read_request_body(body, BODY_LIMIT).await.map_err(|_| {
        onekit_error_response(StatusCode::PAYLOAD_TOO_LARGE, "request body too large")
    })?;
    if bytes.iter().all(u8::is_ascii_whitespace) {
        return Ok(None);
    }
    let mut deserializer = serde_json::Deserializer::from_slice(&bytes);
    Value::deserialize(&mut deserializer)
        .map(Some)
        .map_err(|error| {
            onekit_error_response(StatusCode::BAD_REQUEST, &invalid_json_message(&error))
        })
}

fn legacy_object(value: Option<Value>) -> Result<Map<String, Value>, Response> {
    match value {
        None | Some(Value::Null) => Ok(Map::new()),
        Some(Value::Object(map)) => Ok(map),
        Some(_) => Err(invalid_request()),
    }
}

async fn legacy_post_object(request: Request) -> Result<Map<String, Value>, Response> {
    let value = legacy_post_value(request).await?;
    legacy_object(value)
}

async fn validate_legacy_delete_body(request: Request) -> Result<(), Response> {
    let (_parts, body) = request.into_parts();
    let bytes = read_request_body(body, BODY_LIMIT).await.map_err(|_| {
        onekit_error_response(StatusCode::PAYLOAD_TOO_LARGE, "Request body too large")
    })?;
    if bytes.iter().all(u8::is_ascii_whitespace) {
        return Ok(());
    }
    let value: Value = serde_json::from_slice(&bytes).map_err(|_| invalid_request())?;
    legacy_object(Some(value))?;
    Ok(())
}

fn find_field<'a>(object: &'a Map<String, Value>, key: &str) -> Option<&'a Value> {
    object.get(key).or_else(|| {
        object
            .iter()
            .find(|(name, _)| name.as_str().eq_ignore_ascii_case(key))
            .map(|(_, value)| value)
    })
}

fn read_i64(object: &Map<String, Value>, key: &str) -> Result<i64, Response> {
    match find_field(object, key) {
        None | Some(Value::Null) => Ok(0),
        Some(Value::Number(number)) => number.as_i64().ok_or_else(invalid_request),
        Some(_) => Err(invalid_request()),
    }
}

fn read_string(object: &Map<String, Value>, key: &str) -> Result<String, Response> {
    match find_field(object, key) {
        None | Some(Value::Null) => Ok(String::new()),
        Some(Value::String(value)) => Ok(value.clone()),
        Some(_) => Err(invalid_request()),
    }
}

fn read_optional_map(
    object: &Map<String, Value>,
    key: &str,
) -> Result<Option<Map<String, Value>>, Response> {
    match find_field(object, key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Object(map)) => Ok(Some(map.clone())),
        Some(_) => Err(invalid_request()),
    }
}

fn parse_go_int(raw: &str) -> Result<i64, String> {
    let invalid = || format!("strconv.ParseInt: parsing \"{raw}\": invalid syntax");
    let out_of_range = || format!("strconv.ParseInt: parsing \"{raw}\": value out of range");
    let (negative, digits) = if let Some(rest) = raw.strip_prefix('-') {
        (true, rest)
    } else if let Some(rest) = raw.strip_prefix('+') {
        (false, rest)
    } else {
        (false, raw)
    };
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(invalid());
    }
    let magnitude = digits.parse::<u64>().map_err(|_| out_of_range())?;
    if negative {
        if magnitude > i64::MAX as u64 + 1 {
            return Err(out_of_range());
        }
        if magnitude == i64::MAX as u64 + 1 {
            return Ok(i64::MIN);
        }
        Ok(-(magnitude as i64))
    } else if magnitude > i64::MAX as u64 {
        Err(out_of_range())
    } else {
        Ok(magnitude as i64)
    }
}

fn legacy_query_i64(query: Option<&str>, key: &str) -> Result<i64, Response> {
    match first_query_value(query, key) {
        None => Ok(0),
        Some(value) => parse_go_int(&value).map_err(|error| {
            onekit_error_response(
                StatusCode::BAD_REQUEST,
                &format!("invalid query parameter \"{key}\": {error}"),
            )
        }),
    }
}

fn positive_query_int(query: Option<&str>, key: &str, fallback: i64) -> i64 {
    match first_query_value(query, key) {
        None => fallback,
        Some(value) => match value.parse::<i64>() {
            Ok(parsed) if parsed >= 0 => parsed,
            _ => fallback,
        },
    }
}

fn validate_path_positive_id(id: &str) -> Result<i64, Response> {
    id.parse::<i64>()
        .ok()
        .filter(|value| *value > 0)
        .ok_or_else(|| onekit_error_response(StatusCode::BAD_REQUEST, "Invalid id"))
}

pub async fn list_resources(
    State(service): State<Arc<ConsoleService>>,
    auth: Option<Extension<AuthUser>>,
) -> Response {
    if let Err(response) = raw_resource_auth(auth) {
        return response;
    }
    let rows = match service.list_resources().await {
        Ok(rows) => rows,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list resources",
            )
        }
    };
    json_response_preserving_numbers(
        StatusCode::OK,
        &ListResourcesPayload {
            tables: rows
                .into_iter()
                .map(|row| ResourceTablePayload {
                    name: row.name,
                    comment: row.comment.unwrap_or_default(),
                })
                .collect(),
        },
    )
}

pub async fn describe_resource(
    State(service): State<Arc<ConsoleService>>,
    Path(table): Path<String>,
    auth: Option<Extension<AuthUser>>,
) -> Response {
    if let Err(response) = raw_resource_auth(auth) {
        return response;
    }
    match service.describe_resource(&table).await {
        Ok((columns, primary_key)) => json_response_preserving_numbers(
            StatusCode::OK,
            &DescribeResourcePayload {
                table,
                primary_key,
                columns: columns.iter().map(column_payload).collect(),
            },
        ),
        Err(_) => onekit_error_response(StatusCode::NOT_FOUND, "Resource not found"),
    }
}

pub async fn list_resource_rows(
    State(service): State<Arc<ConsoleService>>,
    Path(table): Path<String>,
    auth: Option<Extension<AuthUser>>,
    request: Request,
) -> Response {
    if let Err(response) = raw_resource_auth(auth) {
        return response;
    }
    let query = request.uri().query();
    let limit = positive_query_int(query, "limit", 50);
    let offset = positive_query_int(query, "offset", 0);
    let normalized_limit = if limit <= 0 || limit > 200 { 50 } else { limit };
    let normalized_offset = offset.max(0);
    match service.list_resource_rows(&table, limit, offset).await {
        Ok(result) => json_response_preserving_numbers(
            StatusCode::OK,
            &ListResourceRowsPayload {
                table,
                primary_key: result.primary_key,
                columns: result.columns.iter().map(column_payload).collect(),
                rows: result.rows,
                total: result.total,
                limit: normalized_limit,
                offset: normalized_offset,
            },
        ),
        Err(_) => onekit_error_response(StatusCode::NOT_FOUND, "Resource not found"),
    }
}

pub async fn get_resource_row(
    State(service): State<Arc<ConsoleService>>,
    Path((table, id)): Path<(String, String)>,
    auth: Option<Extension<AuthUser>>,
) -> Response {
    if let Err(response) = raw_resource_auth(auth) {
        return response;
    }
    match service.get_resource_row(&table, &id).await {
        Ok((row, columns, primary_key)) => json_response_preserving_numbers(
            StatusCode::OK,
            &GetResourceRowPayload {
                table,
                primary_key,
                columns: columns.iter().map(column_payload).collect(),
                row,
            },
        ),
        Err(_) => onekit_error_response(StatusCode::NOT_FOUND, "Resource row not found"),
    }
}

pub async fn create_resource_row(
    State(service): State<Arc<ConsoleService>>,
    Path(table): Path<String>,
    auth: Option<Extension<AuthUser>>,
    request: Request,
) -> Response {
    let object = match legacy_post_object(request).await {
        Ok(object) => object,
        Err(response) => return response,
    };
    let values = match read_optional_map(&object, "values") {
        Ok(values) => values,
        Err(response) => return response,
    };
    let Some(values) = values else {
        return onekit_error_response(
            StatusCode::BAD_REQUEST,
            "Validation failed for fields: Values (required)",
        );
    };
    if values.is_empty() {
        return onekit_error_response(
            StatusCode::BAD_REQUEST,
            "Validation failed for fields: Values (min)",
        );
    }
    if let Err(response) = resource_auth(auth) {
        return response;
    }
    match service.create_resource_row(&table, &values).await {
        Ok(id) => json_response_preserving_numbers(
            StatusCode::OK,
            &CreateResourceRowPayload {
                id,
                message: "Resource row created".to_string(),
            },
        ),
        Err(error) => onekit_error_response(StatusCode::BAD_REQUEST, &error.to_string()),
    }
}

pub async fn update_resource_row(
    State(service): State<Arc<ConsoleService>>,
    Path((table, id)): Path<(String, String)>,
    auth: Option<Extension<AuthUser>>,
    request: Request,
) -> Response {
    let object = match legacy_post_object(request).await {
        Ok(object) => object,
        Err(response) => return response,
    };
    let values = match read_optional_map(&object, "values") {
        Ok(values) => values,
        Err(response) => return response,
    };
    let Some(values) = values else {
        return onekit_error_response(
            StatusCode::BAD_REQUEST,
            "Validation failed for fields: Values (required)",
        );
    };
    if values.is_empty() {
        return onekit_error_response(
            StatusCode::BAD_REQUEST,
            "Validation failed for fields: Values (min)",
        );
    }
    if let Err(response) = resource_auth(auth) {
        return response;
    }
    match service.update_resource_row(&table, &id, &values).await {
        Ok(()) => json_response_preserving_numbers(
            StatusCode::OK,
            &MutationPayload {
                message: "Resource row updated".to_string(),
            },
        ),
        Err(error) => onekit_error_response(StatusCode::BAD_REQUEST, &error.to_string()),
    }
}

pub async fn delete_resource_row(
    State(service): State<Arc<ConsoleService>>,
    Path((table, id)): Path<(String, String)>,
    auth: Option<Extension<AuthUser>>,
    request: Request,
) -> Response {
    if let Err(response) = validate_legacy_delete_body(request).await {
        return response;
    }
    let id_value = match validate_path_positive_id(&id) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let user = match resource_auth(auth) {
        Ok(user) => user,
        Err(response) => return response,
    };
    if table == "users" {
        return match delete_user_message(&service, user.user_id, id_value).await {
            Ok(message) => {
                json_response_preserving_numbers(StatusCode::OK, &MutationPayload { message })
            }
            Err(response) => response,
        };
    }
    match service.delete_resource_row(&table, &id).await {
        Ok(()) => json_response_preserving_numbers(
            StatusCode::OK,
            &MutationPayload {
                message: "Resource row deleted".to_string(),
            },
        ),
        Err(error) => onekit_error_response(StatusCode::BAD_REQUEST, &error.to_string()),
    }
}

pub async fn ai_cache_analytics(
    State(service): State<Arc<ConsoleService>>,
    auth: Option<Extension<AuthUser>>,
) -> Response {
    if let Err(response) = resource_auth(auth) {
        return response;
    }
    let snapshot = service.ai_cache_analytics().await;
    json_response(StatusCode::OK, &snapshot)
}

pub async fn list_grants(
    State(service): State<Arc<ConsoleService>>,
    auth: Option<Extension<AuthUser>>,
    request: Request,
) -> Response {
    let query = request.uri().query().map(str::to_string);
    let mut limit = match legacy_query_i64(query.as_deref(), "limit") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let offset = match legacy_query_i64(query.as_deref(), "offset") {
        Ok(value) => value,
        Err(response) => return response,
    };
    if limit <= 0 || limit > 200 {
        limit = 50;
    }
    if let Err(response) = resource_auth(auth) {
        return response;
    }
    let (rows, total) = match service.list_grants(limit, offset).await {
        Ok(value) => value,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list grants",
            )
        }
    };
    json_response_preserving_numbers(
        StatusCode::OK,
        &ListGrantsPayload {
            grants: rows.into_iter().map(grant_payload).collect(),
            total,
        },
    )
}

pub async fn create_grant(
    State(service): State<Arc<ConsoleService>>,
    auth: Option<Extension<AuthUser>>,
    request: Request,
) -> Response {
    let object = match legacy_post_object(request).await {
        Ok(object) => object,
        Err(response) => return response,
    };
    let business_id = match read_i64(&object, "business_id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let user_id = match read_i64(&object, "user_id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let plan_id = match read_i64(&object, "plan_id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let note = match read_string(&object, "note") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let expires_at_raw = match read_string(&object, "expires_at") {
        Ok(value) => value,
        Err(response) => return response,
    };
    if (business_id == 0 && user_id == 0) || plan_id == 0 {
        return onekit_error_response(
            StatusCode::BAD_REQUEST,
            "business_id (or user_id) and plan_id are required",
        );
    }
    let expires_at = match parse_optional_time(&expires_at_raw) {
        Ok(value) => value,
        Err(_) => return onekit_error_response(StatusCode::BAD_REQUEST, "Invalid expires_at"),
    };
    let admin = match resource_auth(auth) {
        Ok(admin) => admin,
        Err(response) => return response,
    };
    match service
        .create_grant(
            user_id,
            business_id,
            plan_id,
            admin.user_id,
            &note,
            expires_at,
        )
        .await
    {
        Ok(grant) => json_response_preserving_numbers(
            StatusCode::OK,
            &CreateGrantPayload {
                grant: grant_payload(grant),
                message: "Access grant created".to_string(),
            },
        ),
        Err(ConsoleError::NotOrganizationOwner) => onekit_error_response(
            StatusCode::BAD_REQUEST,
            "Access grants can only be created for organization owners",
        ),
        Err(error) => {
            if let Some(response) = map_billing_business_error(&error) {
                return response;
            }
            onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to create grant")
        }
    }
}

pub async fn revoke_grant(
    State(service): State<Arc<ConsoleService>>,
    Path(id): Path<String>,
    auth: Option<Extension<AuthUser>>,
    request: Request,
) -> Response {
    if let Err(response) = legacy_post_object(request).await {
        return response;
    }
    if let Err(response) = validate_path_positive_id(&id) {
        return response;
    }
    if let Err(response) = resource_auth(auth) {
        return response;
    }
    let id_value = match validate_path_positive_id(&id) {
        Ok(value) => value,
        Err(response) => return response,
    };
    if service.revoke_grant(id_value).await.is_err() {
        return onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to revoke grant");
    }
    json_response_preserving_numbers(
        StatusCode::OK,
        &MutationPayload {
            message: "Grant revoked".to_string(),
        },
    )
}

pub async fn delete_grant(
    State(service): State<Arc<ConsoleService>>,
    Path(id): Path<String>,
    auth: Option<Extension<AuthUser>>,
    request: Request,
) -> Response {
    if let Err(response) = validate_legacy_delete_body(request).await {
        return response;
    }
    if let Err(response) = validate_path_positive_id(&id) {
        return response;
    }
    if let Err(response) = resource_auth(auth) {
        return response;
    }
    let id_value = match validate_path_positive_id(&id) {
        Ok(value) => value,
        Err(response) => return response,
    };
    if service.delete_grant(id_value).await.is_err() {
        return onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to delete grant");
    }
    json_response_preserving_numbers(
        StatusCode::OK,
        &MutationPayload {
            message: "Grant deleted".to_string(),
        },
    )
}

pub async fn list_addons(
    State(service): State<Arc<ConsoleService>>,
    auth: Option<Extension<AuthUser>>,
) -> Response {
    if let Err(response) = resource_auth(auth) {
        return response;
    }
    let rows = match service.list_addons().await {
        Ok(rows) => rows,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list addons",
            )
        }
    };
    json_response_preserving_numbers(
        StatusCode::OK,
        &ListAddonsPayload {
            addons: rows.into_iter().map(addon_payload).collect(),
        },
    )
}

pub async fn list_addon_grants(
    State(service): State<Arc<ConsoleService>>,
    auth: Option<Extension<AuthUser>>,
    request: Request,
) -> Response {
    let query = request.uri().query().map(str::to_string);
    let mut limit = match legacy_query_i64(query.as_deref(), "limit") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let offset = match legacy_query_i64(query.as_deref(), "offset") {
        Ok(value) => value,
        Err(response) => return response,
    };
    if limit <= 0 || limit > 200 {
        limit = 50;
    }
    if let Err(response) = resource_auth(auth) {
        return response;
    }
    let (rows, total) = match service.list_addon_grants(limit, offset).await {
        Ok(value) => value,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list addon grants",
            )
        }
    };
    json_response_preserving_numbers(
        StatusCode::OK,
        &ListAddonGrantsPayload {
            grants: rows.into_iter().map(addon_grant_payload).collect(),
            total,
        },
    )
}

pub async fn create_addon_grant(
    State(service): State<Arc<ConsoleService>>,
    auth: Option<Extension<AuthUser>>,
    request: Request,
) -> Response {
    let object = match legacy_post_object(request).await {
        Ok(object) => object,
        Err(response) => return response,
    };
    let business_id = match read_i64(&object, "business_id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let user_id = match read_i64(&object, "user_id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let addon_id = match read_string(&object, "addon_id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let note = match read_string(&object, "note") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let expires_at_raw = match read_string(&object, "expires_at") {
        Ok(value) => value,
        Err(response) => return response,
    };
    if (business_id == 0 && user_id == 0) || addon_id.is_empty() {
        return onekit_error_response(
            StatusCode::BAD_REQUEST,
            "business_id (or user_id) and addon_id are required",
        );
    }
    let expires_at = match parse_optional_time(&expires_at_raw) {
        Ok(value) => value,
        Err(_) => return onekit_error_response(StatusCode::BAD_REQUEST, "Invalid expires_at"),
    };
    let admin = match resource_auth(auth) {
        Ok(admin) => admin,
        Err(response) => return response,
    };
    match service
        .create_addon_grant(
            user_id,
            business_id,
            &addon_id,
            admin.user_id,
            &note,
            expires_at,
        )
        .await
    {
        Ok(grant) => json_response_preserving_numbers(
            StatusCode::OK,
            &CreateAddonGrantPayload {
                grant: addon_grant_payload(grant),
                message: "Addon grant created".to_string(),
            },
        ),
        Err(ConsoleError::NotOrganizationOwner) => onekit_error_response(
            StatusCode::BAD_REQUEST,
            "Addon grants can only be created for organization owners",
        ),
        Err(ConsoleError::AddonNotFound) => {
            onekit_error_response(StatusCode::BAD_REQUEST, "Addon not found")
        }
        Err(error) => {
            if let Some(response) = map_billing_business_error(&error) {
                return response;
            }
            onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to create addon grant",
            )
        }
    }
}

pub async fn revoke_addon_grant(
    State(service): State<Arc<ConsoleService>>,
    Path(id): Path<String>,
    auth: Option<Extension<AuthUser>>,
    request: Request,
) -> Response {
    if let Err(response) = legacy_post_object(request).await {
        return response;
    }
    if let Err(response) = validate_path_positive_id(&id) {
        return response;
    }
    if let Err(response) = resource_auth(auth) {
        return response;
    }
    let id_value = match validate_path_positive_id(&id) {
        Ok(value) => value,
        Err(response) => return response,
    };
    if service.revoke_addon_grant(id_value).await.is_err() {
        return onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to revoke addon grant",
        );
    }
    json_response_preserving_numbers(
        StatusCode::OK,
        &MutationPayload {
            message: "Addon grant revoked".to_string(),
        },
    )
}

pub async fn delete_addon_grant(
    State(service): State<Arc<ConsoleService>>,
    Path(id): Path<String>,
    auth: Option<Extension<AuthUser>>,
    request: Request,
) -> Response {
    if let Err(response) = validate_legacy_delete_body(request).await {
        return response;
    }
    if let Err(response) = validate_path_positive_id(&id) {
        return response;
    }
    if let Err(response) = resource_auth(auth) {
        return response;
    }
    let id_value = match validate_path_positive_id(&id) {
        Ok(value) => value,
        Err(response) => return response,
    };
    if service.delete_addon_grant(id_value).await.is_err() {
        return onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to delete addon grant",
        );
    }
    json_response_preserving_numbers(
        StatusCode::OK,
        &MutationPayload {
            message: "Addon grant deleted".to_string(),
        },
    )
}
