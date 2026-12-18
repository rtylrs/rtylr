//! The one boundary for HR/Recruit endpoints that have no generated contract
//! (the web's `createRestRouteClient('hr')` paths). Each area keeps its
//! wrappers in its own submodule and parses responses here, never in views.
//! Wire keys are snake_case, as the web's interceptor sends them.

pub mod leave;
pub mod lifecycle;
pub mod overview;
pub mod payroll;
pub mod people;
pub mod performance;
pub mod recruit;
pub mod shifts;
pub mod time;

use rtylr_api::{ApiError, Body, Client, Method};
use serde_json::Value;

pub type Query = Vec<(&'static str, String)>;

pub fn get(c: &Client, path: &str, query: &[(&'static str, String)]) -> Result<Value, ApiError> {
    c.send_json(Method::Get, path, query, Body::None)
}

pub fn post(c: &Client, path: &str, body: Value) -> Result<Value, ApiError> {
    c.send_json(Method::Post, path, &[], Body::Json(body))
}

pub fn put(c: &Client, path: &str, body: Value) -> Result<Value, ApiError> {
    c.send_json(Method::Put, path, &[], Body::Json(body))
}

pub fn patch(c: &Client, path: &str, body: Value) -> Result<Value, ApiError> {
    c.send_json(Method::Patch, path, &[], Body::Json(body))
}

pub fn delete(c: &Client, path: &str, body: Option<Value>) -> Result<Value, ApiError> {
    c.send_json(
        Method::Delete,
        path,
        &[],
        body.map(Body::Json).unwrap_or(Body::None),
    )
}

/// Parses a compat response into a typed value at the boundary.
pub fn parse<T: serde::de::DeserializeOwned>(path: &str, v: Value) -> Result<T, ApiError> {
    serde_json::from_value(v).map_err(|e| ApiError::Decode(format!("{path}: {e}")))
}
