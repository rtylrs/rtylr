use crate::access_policy::route_pattern_matches_path;
use crate::http::raw_json_response;
use crate::trusted_proxy;
use axum::{
    extract::{ConnectInfo, Request, State},
    http::{HeaderValue, StatusCode},
    middleware::Next,
    response::Response,
};
use ipnet::IpNet;
use std::{
    collections::{HashMap, VecDeque},
    net::{IpAddr, Ipv4Addr, SocketAddr},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

pub const ROUTE_RATE_LIMIT_META_KEY: &str = "rate_limit";

const PER_ROUTE_LIMIT_BODY: &str = r#"{"error":"Rate limit exceeded","message":"Too many attempts, please try again shortly","retry_after":60}"#;
const GLOBAL_LIMIT_BODY: &str = r#"{"error":"Rate limit exceeded","message":"Too many requests, please try again later","retry_after":60}"#;

struct Windows {
    requests: HashMap<(IpAddr, String), VecDeque<Instant>>,
    swept: Instant,
}

pub struct RouteLimit {
    /// Test/composition override for trusted proxy networks. Production leaves
    /// this unset so TRUSTED_PROXY_CIDRS is read like Go's config helper.
    trusted: Option<Vec<IpNet>>,
    limit: usize,
    window: Duration,
    global: bool,
    per_path: bool,
    windows: Mutex<Windows>,
}

fn trusted_proxy_ranges() -> Vec<IpNet> {
    let raw = env_trimmed("TRUSTED_PROXY_CIDRS");
    let ranges = if raw.is_empty() {
        CLOUDFLARE
    } else {
        raw.as_str()
    };
    ranges
        .split(',')
        .filter_map(|cidr| cidr.trim().parse().ok())
        .collect()
}

/// Resolves the client address using the same trusted-proxy boundary as the
/// route limiter and Go device extraction.
pub fn resolve_client_ip(peer: Option<IpAddr>, headers: &axum::http::HeaderMap) -> Option<IpAddr> {
    let peer = peer?;
    if trusted_proxy_ranges().iter().any(|net| net.contains(&peer)) {
        if let Some(ip) = headers
            .get("cf-connecting-ip")
            .and_then(|value| value.to_str().ok())
            .map(str::trim)
            .and_then(|value| value.parse::<IpAddr>().ok())
        {
            return Some(ip);
        }
    }
    Some(peer)
}

impl RouteLimit {
    pub fn new(limit: usize, window: Duration) -> Self {
        Self {
            trusted: None,
            limit,
            window,
            global: false,
            per_path: true,
            windows: Mutex::new(Windows {
                requests: HashMap::new(),
                swept: Instant::now(),
            }),
        }
    }

    /// Global per-IP guardrail: one bucket per client across every path and
    /// Go's global rate-limit response message.
    pub fn global(limit: usize, window: Duration) -> Self {
        Self {
            per_path: false,
            global: true,
            ..Self::new(limit, window)
        }
    }

    fn client_ip(&self, peer: IpAddr, request: &Request) -> IpAddr {
        if let Some(trusted) = &self.trusted {
            if trusted.iter().any(|network| network.contains(&peer)) {
                return trusted_proxy::header_trimmed(request.headers(), "cf-connecting-ip")
                    .and_then(|value| value.parse().ok())
                    .unwrap_or(peer);
            }
            return peer;
        }
        trusted_proxy::client_ip(peer, request.headers())
    }

    pub fn allow(&self, peer: IpAddr, request: &Request) -> bool {
        let client = self.client_ip(peer, request);
        let key = if self.per_path {
            request.uri().path().to_owned()
        } else {
            String::new()
        };
        let mut windows = self.windows.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        if now.duration_since(windows.swept) >= self.window {
            windows.requests.retain(|_, times| {
                times
                    .back()
                    .is_some_and(|t| now.duration_since(*t) < self.window)
            });
            windows.swept = now;
        }
        let times = windows.requests.entry((client, key)).or_default();
        while times
            .front()
            .is_some_and(|t| now.duration_since(*t) >= self.window)
        {
            times.pop_front();
        }
        if times.len() >= self.limit {
            return false;
        }
        times.push_back(now);
        true
    }

    fn exceeded_response(&self) -> Response {
        rate_limit_response(self.global)
    }
}

pub fn rate_limit_response(global: bool) -> Response {
    let body = if global {
        GLOBAL_LIMIT_BODY
    } else {
        PER_ROUTE_LIMIT_BODY
    };
    let mut response = raw_json_response(StatusCode::TOO_MANY_REQUESTS, body);
    response
        .headers_mut()
        .insert("retry-after", HeaderValue::from_static("60"));
    response
}

fn peer_ip(request: &Request) -> IpAddr {
    if let Some(ConnectInfo(address)) = request.extensions().get::<ConnectInfo<SocketAddr>>() {
        return address.ip();
    }
    IpAddr::V4(Ipv4Addr::UNSPECIFIED)
}

pub async fn enforce(
    State(limit): State<Arc<RouteLimit>>,
    request: Request,
    next: Next,
) -> Response {
    if limit.allow(peer_ip(&request), &request) {
        return next.run(request).await;
    }
    limit.exceeded_response()
}

pub fn parse_route_rate_limit(spec: &str) -> Result<(usize, Duration), String> {
    let (count, unit) = spec
        .trim()
        .split_once('/')
        .ok_or_else(|| format!("rate limit {spec:?}: want <count>/<s|m|h>"))?;
    let limit: i64 = count
        .parse()
        .ok()
        .filter(|limit| *limit > 0)
        .ok_or_else(|| format!("rate limit {spec:?}: count must be a positive integer"))?;
    let window = match unit {
        "s" => Duration::from_secs(1),
        "m" => Duration::from_secs(60),
        "h" => Duration::from_secs(3600),
        _ => return Err(format!("rate limit {spec:?}: unit must be s, m or h")),
    };
    Ok((limit as usize, window))
}

/// Mirrors Go RouteRateLimitMiddleware: routes declared with
/// @meta("rate_limit", "<count>/<s|m|h>") are enforced per concrete path and
/// client; malformed budgets fail closed with a 500.
pub struct MetaRateLimitTable {
    routes: Vec<MetaRouteLimit>,
}

struct MetaRouteLimit {
    route: String,
    limiter: Result<Arc<RouteLimit>, ()>,
}

impl MetaRateLimitTable {
    pub fn new<I, R, S>(routes: I) -> Self
    where
        I: IntoIterator<Item = (R, S)>,
        R: Into<String>,
        S: Into<String>,
    {
        Self {
            routes: routes
                .into_iter()
                .map(|(route, spec)| {
                    let route = route.into();
                    let spec = spec.into();
                    let limiter = parse_route_rate_limit(&spec)
                        .map(|(limit, window)| Arc::new(RouteLimit::new(limit, window)))
                        .map_err(|_| ());
                    MetaRouteLimit { route, limiter }
                })
                .collect(),
        }
    }

    fn matching(&self, path: &str) -> Option<&MetaRouteLimit> {
        self.routes.iter().find(|entry| {
            if entry.route.contains('{') {
                route_pattern_matches_path(&entry.route, path)
            } else {
                entry.route == path
            }
        })
    }

    /// Returns Err(()) for a malformed matching budget, None when no route
    /// matches, and Some(allowed) when enforced.
    pub fn check(&self, request: &Request) -> Result<Option<bool>, ()> {
        let Some(entry) = self.matching(request.uri().path()) else {
            return Ok(None);
        };
        let limiter = entry.limiter.as_ref().map_err(|_| ())?;
        Ok(Some(limiter.allow(peer_ip(request), request)))
    }
}

pub async fn meta_rate_limit_middleware(
    State(table): State<Arc<MetaRateLimitTable>>,
    request: Request,
    next: Next,
) -> Response {
    match table.check(&request) {
        Ok(Some(true)) | Ok(None) => next.run(request).await,
        Ok(Some(false)) => rate_limit_response(false),
        Err(()) => {
            let mut response =
                Response::new(axum::body::Body::from("route rate limit misconfigured\n"));
            *response.status_mut() = StatusCode::INTERNAL_SERVER_ERROR;
            response.headers_mut().insert(
                "content-type",
                HeaderValue::from_static("text/plain; charset=utf-8"),
            );
            response.headers_mut().insert(
                "x-content-type-options",
                HeaderValue::from_static("nosniff"),
            );
            response
        }
    }
}

/// Exact Go authRouteLimiters table including the pattern routes.
pub const AUTH_ROUTE_LIMITS: &[(&str, &str)] = &[
    ("/common/auth/v1/login", "5/m"),
    ("/common/auth/v1/register", "3/m"),
    ("/common/auth/v1/register/google", "3/m"),
    ("/common/auth/v1/refresh", "30/m"),
    ("/common/auth/v1/revoke", "30/m"),
    ("/common/auth/v1/password-reset/request", "5/m"),
    ("/common/auth/v1/password-reset/confirm", "5/m"),
    ("/common/auth/v1/invite/accept", "5/m"),
    ("/hr/employees/invite/accept", "5/m"),
    ("/hr/employees/invite/verify", "5/m"),
    ("/common/oauth/v1/token", "30/m"),
    ("/common/oauth/v1/revoke", "30/m"),
    ("/oauth/authorize", "30/m"),
    ("/hub/user/v1/users/password", "5/m"),
    ("/common/auth/v1/verify-email", "3/m"),
    ("/pos/user/v1/users/verify-pin", "5/m"),
    ("/pos/manager/v1/verify", "5/m"),
    ("/hub/security/v1/mfa/verify", "10/m"),
    ("/hub/security/v1/mfa/recovery", "10/m"),
    ("/common/auth/v1/email-exists", "20/m"),
    ("/recruit/public/resume-upload-url", "10/m"),
    ("/recruit/public/resume-upload", "10/m"),
    ("/pos/orders/v1/orders/public", "10/m"),
    ("/pos/orders/v1/orders/{order_id}/public-status", "60/m"),
    ("/pos/menu-item/v1/menu-items/public", "60/m"),
    ("/hub/business/v1/public/by-slug/{slug}", "60/m"),
    ("/hub/menu/v1/public/resolve-host", "60/m"),
    ("/hub/menu/v1/public/bundle", "60/m"),
    ("/hub/menu/v1/public/guest", "10/m"),
    ("/hub/menu/v1/public/table-actions", "15/m"),
    ("/hub/menu/v1/public/events", "120/m"),
    ("/hub/menu/v1/public/stamps", "30/m"),
];

pub struct AuthRouteLimitTable {
    exact: HashMap<&'static str, Arc<RouteLimit>>,
    patterns: Vec<(&'static str, Arc<RouteLimit>)>,
}

impl Default for AuthRouteLimitTable {
    fn default() -> Self {
        Self::new()
    }
}

impl AuthRouteLimitTable {
    pub fn new() -> Self {
        let mut exact = HashMap::new();
        let mut patterns = Vec::new();
        for (route, spec) in AUTH_ROUTE_LIMITS {
            let Ok((limit, window)) = parse_route_rate_limit(spec) else {
                continue;
            };
            let limiter = Arc::new(RouteLimit::new(limit, window));
            if route.contains('{') {
                patterns.push((*route, limiter));
            } else {
                exact.insert(*route, limiter);
            }
        }
        Self { exact, patterns }
    }

    fn limiter(&self, path: &str) -> Option<&Arc<RouteLimit>> {
        if let Some(limiter) = self.exact.get(path) {
            return Some(limiter);
        }
        self.patterns
            .iter()
            .find_map(|(route, limiter)| route_pattern_matches_path(route, path).then_some(limiter))
    }

    /// None when the path has no auth-route budget; Some(allowed) otherwise.
    pub fn check(&self, request: &Request) -> Option<bool> {
        let limiter = self.limiter(request.uri().path())?;
        Some(limiter.allow(peer_ip(request), request))
    }
}

pub async fn auth_route_rate_limit_middleware(
    State(table): State<Arc<AuthRouteLimitTable>>,
    request: Request,
    next: Next,
) -> Response {
    match table.check(&request) {
        Some(false) => rate_limit_response(false),
        _ => next.run(request).await,
    }
}

/// Pager and websitelead contract routes declare @meta("rate_limit", ...) in
/// voxie/api. Kept in one table so both contract surfaces use Go's budgets.
pub const CONTRACT_META_RATE_LIMITS: &[(&str, &str)] = &[
    ("/pager/v1/public/venues/{slug}", "60/m"),
    ("/pager/v1/public/venues/{slug}/scan", "60/m"),
    ("/pager/v1/public/venues/{slug}/join", "60/m"),
    ("/pager/v1/public/tickets/{public_token}", "120/m"),
    (
        "/pager/v1/public/tickets/{public_token}/acknowledge",
        "30/m",
    ),
    ("/pager/v1/public/tickets/{public_token}/push", "30/m"),
    ("/pager/v1/public/push-key", "60/m"),
    ("/quote", "10/m"),
    ("/contact", "10/m"),
    ("/newsletter", "10/m"),
    ("/analytics/event", "60/m"),
];

pub fn contract_meta_rate_limits() -> MetaRateLimitTable {
    MetaRateLimitTable::new(
        CONTRACT_META_RATE_LIMITS
            .iter()
            .map(|(route, spec)| (*route, *spec)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_request(path: &str, peer: &str, cf: Option<&str>) -> Request {
        let mut request = axum::http::Request::builder()
            .uri(path)
            .body(axum::body::Body::empty())
            .unwrap();
        request.extensions_mut().insert(ConnectInfo(
            format!("{peer}:12345").parse::<SocketAddr>().unwrap(),
        ));
        if let Some(cf) = cf {
            request
                .headers_mut()
                .insert("cf-connecting-ip", HeaderValue::from_str(cf).unwrap());
        }
        request
    }

    #[test]
    fn only_a_trusted_peer_can_supply_distinct_client_addresses() {
        let mut limit = RouteLimit::new(1, Duration::from_secs(60));
        limit.trusted = Some(vec!["192.0.2.0/24".parse().unwrap()]);
        let request = |client: &str| {
            axum::http::Request::builder()
                .uri("/pager/v1/public/venues/demo")
                .header("cf-connecting-ip", client)
                .body(axum::body::Body::empty())
                .unwrap()
        };
        let direct: IpAddr = "198.51.100.1".parse().unwrap();
        let proxy: IpAddr = "192.0.2.1".parse().unwrap();
        let a = request("203.0.113.1");
        let b = request("203.0.113.2");
        assert!(limit.allow(direct, &a));
        assert!(!limit.allow(direct, &b));
        assert!(limit.allow(proxy, &a));
        assert!(limit.allow(proxy, &b));
        assert!(!limit.allow(proxy, &a));
    }

    #[test]
    fn parses_route_rate_limit_specs() {
        for (spec, want_limit, want_secs) in [("10/m", 10, 60), (" 60/s ", 60, 1), ("5/h", 5, 3600)]
        {
            let (limit, window) = parse_route_rate_limit(spec).unwrap();
            assert_eq!(
                (limit, window),
                (want_limit, Duration::from_secs(want_secs))
            );
        }
        for bad in ["", "10", "0/m", "-1/m", "ten/m", "10/d"] {
            assert!(parse_route_rate_limit(bad).is_err(), "{bad}");
        }
    }

    #[tokio::test]
    async fn global_and_per_route_429_bodies_match_go() {
        let per_route = rate_limit_response(false);
        assert_eq!(per_route.status(), StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(
            per_route.headers().get("retry-after").unwrap(),
            &HeaderValue::from_static("60")
        );
        let body = axum::body::to_bytes(per_route.into_body(), 4096)
            .await
            .unwrap();
        assert_eq!(body.as_ref(), PER_ROUTE_LIMIT_BODY.as_bytes());

        let global = rate_limit_response(true);
        let body = axum::body::to_bytes(global.into_body(), 4096)
            .await
            .unwrap();
        assert_eq!(body.as_ref(), GLOBAL_LIMIT_BODY.as_bytes());
    }

    #[test]
    fn global_limiter_uses_one_bucket_across_paths() {
        let limit = RouteLimit::global(2, Duration::from_secs(60));
        let peer: IpAddr = "198.51.100.1".parse().unwrap();
        assert!(limit.allow(peer, &test_request("/a", "198.51.100.1", None)));
        assert!(limit.allow(peer, &test_request("/b", "198.51.100.1", None)));
        assert!(!limit.allow(peer, &test_request("/c", "198.51.100.1", None)));
        assert!(limit.allow(
            "198.51.100.2".parse().unwrap(),
            &test_request("/c", "198.51.100.2", None)
        ));
    }

    #[test]
    fn auth_route_table_matches_go_budgets_and_patterns() {
        let table = AuthRouteLimitTable::new();
        let login = |client: &str| test_request("/common/auth/v1/login", client, None);
        for _ in 0..5 {
            assert_eq!(table.check(&login("198.18.0.1")), Some(true));
        }
        assert_eq!(table.check(&login("198.18.0.1")), Some(false));
        assert_eq!(table.check(&login("198.18.0.2")), Some(true));

        let status_a = |client: &str, order: i32| {
            test_request(
                &format!("/pos/orders/v1/orders/{order}/public-status"),
                client,
                None,
            )
        };
        for _ in 0..60 {
            assert_eq!(table.check(&status_a("198.18.0.3", 7)), Some(true));
        }
        assert_eq!(table.check(&status_a("198.18.0.3", 7)), Some(false));
        assert_eq!(table.check(&status_a("198.18.0.3", 8)), Some(true));

        assert_eq!(
            table.check(&test_request("/not-listed", "198.18.0.4", None)),
            None
        );
        for _ in 0..3 {
            assert_eq!(
                table.check(&test_request(
                    "/common/auth/v1/register",
                    "198.18.0.5",
                    None
                )),
                Some(true)
            );
        }
        assert_eq!(
            table.check(&test_request(
                "/common/auth/v1/register",
                "198.18.0.5",
                None
            )),
            Some(false)
        );
    }

    #[test]
    fn direct_peer_cannot_rotate_cf_header_for_auth_route_limit() {
        let _guard = crate::TEST_ENV_MUTEX.lock().unwrap();
        std::env::remove_var(trusted_proxy::TRUSTED_PROXY_CIDRS_ENV);
        let table = AuthRouteLimitTable::new();
        for i in 0..5 {
            let cf = format!("198.51.100.{i}");
            assert_eq!(
                table.check(&test_request(
                    "/common/auth/v1/login",
                    "198.18.9.9",
                    Some(&cf)
                )),
                Some(true)
            );
        }
        assert_eq!(
            table.check(&test_request(
                "/common/auth/v1/login",
                "198.18.9.9",
                Some("198.51.100.200")
            )),
            Some(false)
        );
    }

    #[test]
    fn meta_table_enforces_budgets_and_fails_closed_on_bad_spec() {
        let table = MetaRateLimitTable::new([("/quote", "10/m"), ("/bad", "oops")]);
        let quote = |client: &str| test_request("/quote", client, None);
        for _ in 0..10 {
            assert_eq!(table.check(&quote("198.18.1.1")), Ok(Some(true)));
        }
        assert_eq!(table.check(&quote("198.18.1.1")), Ok(Some(false)));
        assert_eq!(table.check(&quote("198.18.1.2")), Ok(Some(true)));
        assert_eq!(
            table.check(&test_request("/bad", "198.18.1.2", None)),
            Err(())
        );
        assert_eq!(
            table.check(&test_request("/other", "198.18.1.2", None)),
            Ok(None)
        );
    }

    #[test]
    fn contract_meta_table_contains_pager_and_websitelead_routes() {
        let table = contract_meta_rate_limits();
        assert!(table.matching("/pager/v1/public/tickets/token").is_some());
        assert!(table
            .matching("/pager/v1/public/venues/demo/scan")
            .is_some());
        assert!(table.matching("/quote").is_some());
        assert!(table.matching("/analytics/event").is_some());
        assert!(!ROUTE_RATE_LIMIT_META_KEY.is_empty());
    }
}
