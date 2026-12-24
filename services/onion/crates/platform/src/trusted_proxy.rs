use std::net::IpAddr;

use axum::http::HeaderMap;
use ipnet::IpNet;

pub const TRUSTED_PROXY_CIDRS_ENV: &str = "TRUSTED_PROXY_CIDRS";

const DEFAULT_TRUSTED_PROXY_CIDRS: &[&str] = &[
    "173.245.48.0/20",
    "103.21.244.0/22",
    "103.22.200.0/22",
    "103.31.4.0/22",
    "141.101.64.0/18",
    "108.162.192.0/18",
    "190.93.240.0/20",
    "188.114.96.0/20",
    "197.234.240.0/22",
    "198.41.128.0/17",
    "162.158.0.0/15",
    "104.16.0.0/13",
    "104.24.0.0/14",
    "172.64.0.0/13",
    "131.0.72.0/22",
    "2400:cb00::/32",
    "2606:4700::/32",
    "2803:f800::/32",
    "2405:b500::/32",
    "2405:8100::/32",
    "2a06:98c0::/29",
    "2c0f:f248::/32",
];

/// Returns the configured proxy networks. Mirrors legacy GetTrustedProxyCIDRs:
/// an empty setting uses Cloudflare's published networks, "none" disables
/// header trust, and invalid entries are ignored rather than widening trust.
pub fn trusted_proxy_cidrs() -> Vec<IpNet> {
    let raw = std::env::var(TRUSTED_PROXY_CIDRS_ENV)
        .unwrap_or_default()
        .trim()
        .to_string();
    if raw.eq_ignore_ascii_case("none") {
        return Vec::new();
    }
    if raw.is_empty() {
        return DEFAULT_TRUSTED_PROXY_CIDRS
            .iter()
            .filter_map(|cidr| cidr.parse().ok())
            .collect();
    }
    raw.split(',')
        .filter_map(|entry| entry.trim().parse().ok())
        .collect()
}

pub fn is_trusted_proxy_ip(ip: IpAddr) -> bool {
    trusted_proxy_cidrs()
        .iter()
        .any(|network| network.contains(&ip))
}

/// Splits an HTTP RemoteAddr host the way the legacy net.SplitHostPort did for
/// IPv4, bracketed IPv6 and bare-host inputs.
pub fn remote_host(remote_addr: &str) -> String {
    let value = remote_addr.trim();
    if let Some(rest) = value.strip_prefix('[') {
        if let Some(end) = rest.find(']') {
            let after = &rest[end + 1..];
            if after.is_empty() || after.starts_with(':') {
                return rest[..end].to_string();
            }
        }
    }
    if value.matches(':').count() == 1 {
        if let Some((host, port)) = value.rsplit_once(':') {
            if !port.is_empty() && port.bytes().all(|byte| byte.is_ascii_digit()) {
                return host.to_string();
            }
        }
    }
    value
        .trim_matches(|character| character == '[' || character == ']')
        .to_string()
}

pub fn parse_remote_ip(remote_addr: &str) -> Option<IpAddr> {
    remote_host(remote_addr).parse().ok()
}

pub fn is_trusted_proxy_remote_addr(remote_addr: &str) -> bool {
    parse_remote_ip(remote_addr).is_some_and(is_trusted_proxy_ip)
}

pub fn header_trimmed<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers
        .get(name)
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
}

/// Mirrors legacy getClientKey: CF-Connecting-IP is honored only when the socket
/// peer belongs to a configured trusted proxy network.
pub fn client_ip(peer: IpAddr, headers: &HeaderMap) -> IpAddr {
    if is_trusted_proxy_ip(peer) {
        if let Some(value) = header_trimmed(headers, "cf-connecting-ip") {
            if let Ok(ip) = value.parse::<IpAddr>() {
                return ip;
            }
        }
    }
    peer
}

pub fn client_ip_from_remote_addr(remote_addr: &str, headers: &HeaderMap) -> String {
    let host = remote_host(remote_addr);
    let peer = host.parse::<IpAddr>().ok();
    match peer {
        Some(peer) if is_trusted_proxy_ip(peer) => {
            if let Some(value) = header_trimmed(headers, "cf-connecting-ip") {
                if value.parse::<IpAddr>().is_ok() {
                    return value.to_string();
                }
            }
            host
        }
        _ => host,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cloudflare_peer_is_trusted_by_default() {
        let _guard = crate::TEST_ENV_MUTEX.lock().unwrap();
        std::env::remove_var(TRUSTED_PROXY_CIDRS_ENV);
        assert!(is_trusted_proxy_ip("173.245.48.1".parse().unwrap()));
        assert!(!is_trusted_proxy_ip("198.51.100.1".parse().unwrap()));
    }

    #[test]
    fn parses_remote_hosts_like_split_host_port() {
        assert_eq!(remote_host("198.51.100.4:1234"), "198.51.100.4");
        assert_eq!(remote_host("[2001:db8::1]:443"), "2001:db8::1");
        assert_eq!(remote_host("2001:db8::1"), "2001:db8::1");
        assert_eq!(remote_host("[2001:db8::1]"), "2001:db8::1");
    }
}
