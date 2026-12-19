use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::LazyLock;
use std::time::{Duration, Instant};

use axum::extract::{Request, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use subtle::ConstantTimeEq;

use crate::config;

#[derive(Debug, Clone, Copy)]
pub struct MetricsSnapshot {
    pub requests: u64,
    pub errors: u64,
    pub latency_micros: u64,
}

pub struct Metrics {
    requests: AtomicU64,
    errors: AtomicU64,
    latency_micros: AtomicU64,
    start: Instant,
}

impl Default for Metrics {
    fn default() -> Self {
        Self::new()
    }
}

impl Metrics {
    pub fn new() -> Self {
        Self {
            requests: AtomicU64::new(0),
            errors: AtomicU64::new(0),
            latency_micros: AtomicU64::new(0),
            start: Instant::now(),
        }
    }

    pub fn record_request(&self, status: u16, latency: Duration) {
        self.requests.fetch_add(1, Ordering::Relaxed);
        if status >= 500 {
            self.errors.fetch_add(1, Ordering::Relaxed);
        }
        self.latency_micros
            .fetch_add(latency.as_micros() as u64, Ordering::Relaxed);
    }

    pub fn record_recovered_panic(&self, elapsed: Duration) {
        self.errors.fetch_add(1, Ordering::Relaxed);
        self.latency_micros
            .fetch_add(elapsed.as_micros() as u64, Ordering::Relaxed);
    }

    pub fn snapshot(&self) -> MetricsSnapshot {
        MetricsSnapshot {
            requests: self.requests.load(Ordering::Relaxed),
            errors: self.errors.load(Ordering::Relaxed),
            latency_micros: self.latency_micros.load(Ordering::Relaxed),
        }
    }

    pub fn render_prometheus(&self) -> String {
        self.render_prometheus_with(
            self.snapshot(),
            self.start.elapsed().as_secs_f64(),
            process_thread_count(),
            process_rss_bytes(),
        )
    }

    pub fn render_prometheus_with(
        &self,
        snapshot: MetricsSnapshot,
        uptime_seconds: f64,
        goroutines: u64,
        memory_alloc_bytes: u64,
    ) -> String {
        let average_latency_ms = if snapshot.requests > 0 {
            snapshot.latency_micros as f64 / 1000.0 / snapshot.requests as f64
        } else {
            0.0
        };
        format!(
            "# HELP rtylr_http_requests_total Total HTTP requests served (excluding /metrics).\n\
             # TYPE rtylr_http_requests_total counter\n\
             rtylr_http_requests_total {}\n\
             # HELP rtylr_http_errors_total HTTP 5xx responses.\n\
             # TYPE rtylr_http_errors_total counter\n\
             rtylr_http_errors_total {}\n\
             # HELP rtylr_http_latency_avg_ms Average request latency in ms across the process lifetime.\n\
             # TYPE rtylr_http_latency_avg_ms gauge\n\
             rtylr_http_latency_avg_ms {:.3}\n\
             # HELP rtylr_process_uptime_seconds Seconds since the process started.\n\
             # TYPE rtylr_process_uptime_seconds gauge\n\
             rtylr_process_uptime_seconds {:.1}\n\
             # HELP rtylr_goroutines Current number of goroutines.\n\
             # TYPE rtylr_goroutines gauge\n\
             rtylr_goroutines {}\n\
             # HELP rtylr_memory_alloc_bytes Bytes allocated and still in use.\n\
             # TYPE rtylr_memory_alloc_bytes gauge\n\
             rtylr_memory_alloc_bytes {}\n",
            snapshot.requests,
            snapshot.errors,
            average_latency_ms,
            uptime_seconds,
            goroutines,
            memory_alloc_bytes,
        )
    }
}

static GLOBAL_METRICS: LazyLock<Metrics> = LazyLock::new(Metrics::new);

pub fn global() -> &'static Metrics {
    &GLOBAL_METRICS
}

pub fn record_recovered_panic(started: Instant) {
    GLOBAL_METRICS.record_recovered_panic(started.elapsed());
}

pub async fn metrics_middleware(request: Request, next: Next) -> Response {
    if request.uri().path() == "/metrics" {
        return next.run(request).await;
    }
    GLOBAL_METRICS.requests.fetch_add(1, Ordering::Relaxed);
    let started = Instant::now();
    let response = next.run(request).await;
    let elapsed = started.elapsed();
    if response.status().as_u16() >= 500 {
        GLOBAL_METRICS.errors.fetch_add(1, Ordering::Relaxed);
    }
    GLOBAL_METRICS
        .latency_micros
        .fetch_add(elapsed.as_micros() as u64, Ordering::Relaxed);
    response
}

#[derive(Clone)]
pub struct MetricsAuth {
    pub user: String,
    pub pass: String,
}

impl MetricsAuth {
    pub fn new(user: impl Into<String>, pass: impl Into<String>) -> Self {
        Self {
            user: user.into(),
            pass: pass.into(),
        }
    }

    pub fn from_env_or_config() -> Self {
        let (user, pass) = match config::global() {
            Some(config) => (config.metrics_user.clone(), config.metrics_pass.clone()),
            None => (
                std::env::var("METRICS_USER").unwrap_or_default(),
                std::env::var("METRICS_PASS").unwrap_or_default(),
            ),
        };
        Self::new(user, pass)
    }

    pub fn enabled(&self) -> bool {
        !self.user.is_empty() && !self.pass.is_empty()
    }
}

fn text_error(status: StatusCode, message: &str) -> Response {
    let mut response = Response::new(axum::body::Body::from(format!("{message}\n")));
    *response.status_mut() = status;
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/plain; charset=utf-8"),
    );
    response.headers_mut().insert(
        "x-content-type-options",
        HeaderValue::from_static("nosniff"),
    );
    response
}

fn basic_auth_matches(
    headers: &axum::http::HeaderMap,
    expected_user: &str,
    expected_pass: &str,
) -> bool {
    let Some(value) = headers
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
    else {
        return false;
    };
    let Some(prefix) = value.get(..6) else {
        return false;
    };
    if !prefix.eq_ignore_ascii_case("basic ") {
        return false;
    }
    let encoded = value[6..].trim();
    let Ok(decoded) = BASE64.decode(encoded) else {
        return false;
    };
    let Ok(decoded) = String::from_utf8(decoded) else {
        return false;
    };
    let Some((user, pass)) = decoded.split_once(':') else {
        return false;
    };
    bool::from(user.as_bytes().ct_eq(expected_user.as_bytes()))
        && bool::from(pass.as_bytes().ct_eq(expected_pass.as_bytes()))
}

pub async fn metrics_handler(State(auth): State<MetricsAuth>, request: Request) -> Response {
    if !auth.enabled() {
        return text_error(StatusCode::NOT_FOUND, "404 page not found");
    }
    if !basic_auth_matches(request.headers(), &auth.user, &auth.pass) {
        let mut response = text_error(StatusCode::UNAUTHORIZED, "Unauthorized");
        response.headers_mut().insert(
            header::WWW_AUTHENTICATE,
            HeaderValue::from_static("Basic realm=\"metrics\""),
        );
        return response;
    }
    let mut response = GLOBAL_METRICS.render_prometheus().into_response();
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/plain; version=0.0.4; charset=utf-8"),
    );
    response
}

fn process_status_value(key: &str) -> Option<u64> {
    let contents = std::fs::read_to_string("/proc/self/status").ok()?;
    for line in contents.lines() {
        if let Some(rest) = line.strip_prefix(key) {
            return rest
                .split_whitespace()
                .next()
                .and_then(|value| value.parse().ok());
        }
    }
    None
}

fn process_thread_count() -> u64 {
    process_status_value("Threads:").unwrap_or(1)
}

fn process_rss_bytes() -> u64 {
    process_status_value("VmRSS:")
        .map(|kb| kb * 1024)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::Request as HttpRequest;
    use axum::Router;
    use tower::ServiceExt;

    #[test]
    fn renders_prometheus_text_matching_go_metric_names() {
        let metrics = Metrics::new();
        metrics.record_request(200, Duration::from_millis(10));
        metrics.record_request(500, Duration::from_millis(20));
        let snapshot = metrics.snapshot();
        assert_eq!((snapshot.requests, snapshot.errors), (2, 1));
        let text = metrics.render_prometheus_with(snapshot, 65.24, 4, 128);
        assert!(text.contains(
            "# HELP rtylr_http_requests_total Total HTTP requests served (excluding /metrics).\n"
        ));
        assert!(text.contains("rtylr_http_requests_total 2\n"));
        assert!(text.contains("rtylr_http_errors_total 1\n"));
        assert!(text.contains("rtylr_http_latency_avg_ms 15.000\n"));
        assert!(text.contains("rtylr_process_uptime_seconds 65.2\n"));
        assert!(text.contains("rtylr_goroutines 4\n"));
        assert!(text.contains("rtylr_memory_alloc_bytes 128\n"));
        assert_eq!(
            metrics
                .render_prometheus_with(
                    MetricsSnapshot {
                        requests: 0,
                        errors: 0,
                        latency_micros: 0
                    },
                    0.0,
                    1,
                    0
                )
                .matches("rtylr_http_latency_avg_ms 0.000\n")
                .count(),
            1
        );
    }

    #[tokio::test]
    async fn handler_enforces_opt_in_and_basic_auth() {
        let disabled = Router::new()
            .route("/metrics", axum::routing::get(metrics_handler))
            .with_state(MetricsAuth::new("", ""));
        let response = disabled
            .oneshot(
                HttpRequest::builder()
                    .uri("/metrics")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND);

        let enabled = Router::new()
            .route("/metrics", axum::routing::get(metrics_handler))
            .with_state(MetricsAuth::new("scraper", "secret"));
        let response = enabled
            .clone()
            .oneshot(
                HttpRequest::builder()
                    .uri("/metrics")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        assert_eq!(
            response.headers().get(header::WWW_AUTHENTICATE).unwrap(),
            &HeaderValue::from_static("Basic realm=\"metrics\"")
        );

        let auth = format!("Basic {}", BASE64.encode("scraper:secret"));
        let response = enabled
            .oneshot(
                HttpRequest::builder()
                    .uri("/metrics")
                    .header(header::AUTHORIZATION, auth)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            response.headers().get(header::CONTENT_TYPE).unwrap(),
            &HeaderValue::from_static("text/plain; version=0.0.4; charset=utf-8")
        );
        let body = axum::body::to_bytes(response.into_body(), 1 << 20)
            .await
            .unwrap();
        let text = String::from_utf8(body.to_vec()).unwrap();
        assert!(text.contains("rtylr_http_requests_total "));
        assert!(text.contains("rtylr_http_latency_avg_ms "));
    }
}
