use std::sync::Arc;

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::Router;
use onion_platform::database::Database;
use onion_platform::http::json_response;
use subtle::ConstantTimeEq;

pub fn port_from_env(default_port: &str) -> String {
    if let Ok(port) = std::env::var("PROBE_PORT") {
        if !port.is_empty() {
            return port;
        }
    }
    if std::env::var("KUBERNETES_SERVICE_HOST")
        .map(|value| !value.is_empty())
        .unwrap_or(false)
    {
        return default_port.to_string();
    }
    String::new()
}

#[derive(Clone)]
struct ProbeState {
    database: Database,
    stop_token: String,
}

pub async fn start(
    database: Database,
    stop: Arc<tokio::sync::Notify>,
) -> Result<Option<tokio::task::JoinHandle<()>>, String> {
    let port = port_from_env("8888");
    if port.is_empty() {
        return Ok(None);
    }

    let state = ProbeState {
        database,
        stop_token: std::env::var("PROBE_STOP_TOKEN")
            .unwrap_or_default()
            .trim()
            .to_string(),
    };

    let router = Router::new()
        .route("/health", get(health))
        .route("/ready", get(ready))
        .route("/stop", post(stop_handler))
        .with_state((state, stop));

    let address = format!("0.0.0.0:{port}");
    let listener = tokio::net::TcpListener::bind(&address)
        .await
        .map_err(|error| format!("failed to bind probe server {address}: {error}"))?;

    let handle = tokio::spawn(async move {
        let _ = axum::serve(listener, router).await;
    });
    Ok(Some(handle))
}

async fn health() -> Response {
    json_response(
        StatusCode::OK,
        &serde_json::json!({ "status": "ok", "service": "worker" }),
    )
}

async fn ready(State((state, _)): State<(ProbeState, Arc<tokio::sync::Notify>)>) -> Response {
    if state.database.ping().await {
        json_response(StatusCode::OK, &serde_json::json!({ "status": "ready" }))
    } else {
        json_response(
            StatusCode::SERVICE_UNAVAILABLE,
            &serde_json::json!({ "status": "unready" }),
        )
    }
}

async fn stop_handler(
    State((state, stop)): State<(ProbeState, Arc<tokio::sync::Notify>)>,
    headers: HeaderMap,
) -> Response {
    let expected = state.stop_token.trim();
    if expected.is_empty() {
        return StatusCode::NOT_FOUND.into_response();
    }
    let Some(provided) = headers
        .get("x-probe-token")
        .and_then(|value| value.to_str().ok())
    else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let provided = provided.trim();
    if provided.is_empty() || !bool::from(provided.as_bytes().ct_eq(expected.as_bytes())) {
        return StatusCode::NOT_FOUND.into_response();
    }

    stop.notify_one();
    json_response(StatusCode::OK, &serde_json::json!({ "status": "stopping" }))
}
