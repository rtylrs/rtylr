use axum::http::StatusCode;
use axum::response::Response;
use axum::Extension;
use onion_platform::auth::AuthUser;
use onion_platform::http::{first_query_value, onekit_error_response};
use serde::de::DeserializeOwned;
use serde_json::Value;

pub const PERMISSION_DENIED: &str = "You don't have permission to access this resource";
pub const CONSOLE_ADMIN_REQUIRED: &str = "Console admin access required";
pub const BODY_LIMIT: usize = 4 << 20;

pub fn admin_auth(auth: Option<Extension<AuthUser>>) -> Result<AuthUser, Response> {
    let Some(Extension(user)) = auth else {
        return Err(onekit_error_response(
            StatusCode::UNAUTHORIZED,
            "Unauthorized",
        ));
    };
    if !user.is_console_admin {
        return Err(onekit_error_response(
            StatusCode::FORBIDDEN,
            PERMISSION_DENIED,
        ));
    }
    Ok(user)
}

pub fn resource_auth(auth: Option<Extension<AuthUser>>) -> Result<AuthUser, Response> {
    let Some(Extension(user)) = auth else {
        return Err(onekit_error_response(
            StatusCode::UNAUTHORIZED,
            "Unauthorized",
        ));
    };
    if !user.is_console_admin {
        return Err(onekit_error_response(
            StatusCode::FORBIDDEN,
            CONSOLE_ADMIN_REQUIRED,
        ));
    }
    Ok(user)
}

pub fn raw_resource_auth(auth: Option<Extension<AuthUser>>) -> Result<AuthUser, Response> {
    let Some(Extension(user)) = auth else {
        return Err(onekit_error_response(
            StatusCode::FORBIDDEN,
            CONSOLE_ADMIN_REQUIRED,
        ));
    };
    if !user.is_console_admin {
        return Err(onekit_error_response(
            StatusCode::FORBIDDEN,
            CONSOLE_ADMIN_REQUIRED,
        ));
    }
    Ok(user)
}

pub fn parse_path_i64(value: &str, name: &str) -> Result<i64, Response> {
    value.parse::<i64>().map_err(|_| {
        onekit_error_response(
            StatusCode::BAD_REQUEST,
            &format!("invalid path parameter {name}: must be an integer"),
        )
    })
}

pub fn admin_query_i32(query: Option<&str>, key: &str) -> Result<i32, Response> {
    match first_query_value(query, key) {
        None => Ok(0),
        Some(value) => value.parse::<i32>().map_err(|_| {
            onekit_error_response(
                StatusCode::BAD_REQUEST,
                &format!("invalid query parameter {key}: must be a 32-bit integer"),
            )
        }),
    }
}

pub fn admin_query_i64(query: Option<&str>, key: &str) -> Result<i64, Response> {
    match first_query_value(query, key) {
        None => Ok(0),
        Some(value) => value.parse::<i64>().map_err(|_| {
            onekit_error_response(
                StatusCode::BAD_REQUEST,
                &format!("invalid query parameter {key}: must be an integer"),
            )
        }),
    }
}

pub fn admin_query_optional_i64(query: Option<&str>, key: &str) -> Result<Option<i64>, Response> {
    match first_query_value(query, key) {
        None => Ok(None),
        Some(value) => value.parse::<i64>().map(Some).map_err(|_| {
            onekit_error_response(
                StatusCode::BAD_REQUEST,
                &format!("invalid query parameter {key}: must be an integer"),
            )
        }),
    }
}

pub fn admin_query_string(query: Option<&str>, key: &str) -> String {
    first_query_value(query, key).unwrap_or_default()
}

#[derive(Clone, Copy)]
pub enum FieldKind {
    I64,
    I32,
    Bool,
    Str,
    OptI64,
    OptI32,
    OptBool,
    OptStr,
}

fn value_kind(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

fn integer_problem(value: &Value, key: &str, bits: i32) -> Result<(), String> {
    let Value::Number(number) = value else {
        return Err(format!(
            "{key}: expected integer, got {}",
            value_kind(value)
        ));
    };
    let raw = number.to_string();
    if raw.contains('.') || raw.contains('e') || raw.contains('E') {
        return Err(format!("{key}: {raw} is not an integer"));
    }
    if bits == 32 {
        match number.as_i64() {
            Some(value) if (i32::MIN as i64..=i32::MAX as i64).contains(&value) => Ok(()),
            Some(_) => Err(format!("{key}: {raw} is out of range for int32")),
            None => Err(format!("{key}: {raw} is out of range for int32")),
        }
    } else {
        match number.as_i64() {
            Some(_) => Ok(()),
            None => Err(format!("{key}: {raw} is out of range for int64")),
        }
    }
}

fn validate_field(key: &str, value: &Value, kind: FieldKind) -> Result<(), String> {
    match kind {
        FieldKind::I64 => integer_problem(value, key, 64),
        FieldKind::I32 => integer_problem(value, key, 32),
        FieldKind::Bool => {
            if value.is_boolean() {
                Ok(())
            } else {
                Err(format!(
                    "{key}: expected boolean, got {}",
                    value_kind(value)
                ))
            }
        }
        FieldKind::Str => {
            if value.is_string() {
                Ok(())
            } else {
                Err(format!("{key}: expected string, got {}", value_kind(value)))
            }
        }
        FieldKind::OptI64 => {
            if value.is_null() {
                Ok(())
            } else {
                integer_problem(value, key, 64)
            }
        }
        FieldKind::OptI32 => {
            if value.is_null() {
                Ok(())
            } else {
                integer_problem(value, key, 32)
            }
        }
        FieldKind::OptBool => {
            if value.is_null() || value.is_boolean() {
                Ok(())
            } else {
                Err(format!(
                    "{key}: expected boolean, got {}",
                    value_kind(value)
                ))
            }
        }
        FieldKind::OptStr => {
            if value.is_null() || value.is_string() {
                Ok(())
            } else {
                Err(format!("{key}: expected string, got {}", value_kind(value)))
            }
        }
    }
}

pub fn invalid_json_message(error: &serde_json::Error) -> String {
    let message = error.to_string();
    if message.contains("EOF while parsing") || message.contains("end of input") {
        "invalid JSON: unexpected end of JSON input".to_string()
    } else if message.starts_with("trailing characters") {
        "invalid JSON: invalid character after top-level value".to_string()
    } else {
        format!("invalid JSON: {message}")
    }
}

pub fn decode_admin_request<T: DeserializeOwned + Default>(
    bytes: &[u8],
    schema: &[(&str, FieldKind)],
) -> Result<T, String> {
    if bytes.iter().all(u8::is_ascii_whitespace) {
        return Ok(T::default());
    }
    let value: Value =
        serde_json::from_slice(bytes).map_err(|error| invalid_json_message(&error))?;
    let object = match value {
        Value::Null => return Ok(T::default()),
        Value::Object(object) => object,
        other => return Err(format!("expected object, got {}", value_kind(&other))),
    };
    let mut normalized = serde_json::Map::new();
    for (key, item) in object {
        let Some((canonical, kind)) = schema.iter().find(|(name, _)| *name == key).or_else(|| {
            schema
                .iter()
                .find(|(name, _)| name.eq_ignore_ascii_case(&key))
        }) else {
            continue;
        };
        if item.is_null() {
            continue;
        }
        validate_field(canonical, &item, *kind)?;
        normalized.insert((*canonical).to_string(), item);
    }
    serde_json::from_value(Value::Object(normalized))
        .map_err(|error| format!("invalid request body: {error}"))
}

pub async fn read_request_body(body: axum::body::Body, limit: usize) -> Result<Vec<u8>, ()> {
    axum::body::to_bytes(body, limit)
        .await
        .map(|bytes| bytes.to_vec())
        .map_err(|_| ())
}
