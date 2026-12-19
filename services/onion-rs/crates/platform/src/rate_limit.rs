use crate::{config::env_trimmed, http::raw_json_response};
use axum::{
    extract::{ConnectInfo, Request, State},
    http::{HeaderValue, StatusCode},
    middleware::Next,
    response::Response,
};
use ipnet::IpNet;
use std::{
    collections::{HashMap, VecDeque},
    net::{IpAddr, SocketAddr},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

const CLOUDFLARE: &str = "173.245.48.0/20,103.21.244.0/22,103.22.200.0/22,103.31.4.0/22,
141.101.64.0/18,108.162.192.0/18,190.93.240.0/20,188.114.96.0/20,197.234.240.0/22,
198.41.128.0/17,162.158.0.0/15,104.16.0.0/13,104.24.0.0/14,172.64.0.0/13,
131.0.72.0/22,2400:cb00::/32,2606:4700::/32,2803:f800::/32,2405:b500::/32,
2405:8100::/32,2a06:98c0::/29,2c0f:f248::/32";

struct Windows {
    requests: HashMap<(IpAddr, String), VecDeque<Instant>>,
    swept: Instant,
}
pub struct RouteLimit {
    trusted: Vec<IpNet>,
    limit: usize,
    window: Duration,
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
        let raw = env_trimmed("TRUSTED_PROXY_CIDRS");
        let ranges = if raw.is_empty() {
            CLOUDFLARE
        } else {
            raw.as_str()
        };
        Self {
            trusted: ranges
                .split(',')
                .filter_map(|cidr| cidr.trim().parse().ok())
                .collect(),
            limit,
            window,
            windows: Mutex::new(Windows {
                requests: HashMap::new(),
                swept: Instant::now(),
            }),
        }
    }
    fn allow(&self, peer: IpAddr, request: &Request) -> bool {
        let client = if self.trusted.iter().any(|net| net.contains(&peer)) {
            request
                .headers()
                .get("cf-connecting-ip")
                .and_then(|v| v.to_str().ok()?.trim().parse().ok())
                .unwrap_or(peer)
        } else {
            peer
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
        let times = windows
            .requests
            .entry((client, request.uri().path().to_owned()))
            .or_default();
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
}

pub async fn enforce(
    State(limit): State<Arc<RouteLimit>>,
    request: Request,
    next: Next,
) -> Response {
    let peer = request
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|connect| connect.0.ip())
        .unwrap_or(IpAddr::V4(std::net::Ipv4Addr::UNSPECIFIED));
    if limit.allow(peer, &request) {
        return next.run(request).await;
    }
    let mut response = raw_json_response(
        StatusCode::TOO_MANY_REQUESTS,
        r#"{"error":"Rate limit exceeded","message":"Too many attempts, please try again shortly","retry_after":60}"#,
    );
    response
        .headers_mut()
        .insert("retry-after", HeaderValue::from_static("60"));
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;

    #[test]
    fn only_a_trusted_peer_can_supply_distinct_client_addresses() {
        let mut limit = RouteLimit::new(1, Duration::from_secs(60));
        limit.trusted = vec!["192.0.2.0/24".parse().unwrap()];
        let request = |client: &str| {
            axum::http::Request::builder()
                .uri("/pager/v1/public/venues/demo")
                .header("cf-connecting-ip", client)
                .body(Body::empty())
                .unwrap()
        };
        let direct = "198.51.100.1".parse().unwrap();
        let proxy = "192.0.2.1".parse().unwrap();
        let a = request("203.0.113.1");
        let b = request("203.0.113.2");
        assert!(limit.allow(direct, &a));
        assert!(!limit.allow(direct, &b));
        assert!(limit.allow(proxy, &a));
        assert!(limit.allow(proxy, &b));
        assert!(!limit.allow(proxy, &a));
    }
}
