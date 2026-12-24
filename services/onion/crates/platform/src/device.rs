use std::net::{IpAddr, SocketAddr};
use std::sync::LazyLock;

use axum::extract::{ConnectInfo, Request};
use axum::http::{Extensions, HeaderMap};
use axum::middleware::Next;
use axum::response::Response;
use regex::Regex;

use crate::auth::{AuthUser, Device};
use crate::trusted_proxy;

pub const CLIENT_PLATFORM_HEADER: &str = "client_platform";
pub const LANGUAGE_HEADER: &str = "language";
pub const DEVICE_UNIQUE_IDENTIFIER_HEADER: &str = "device_unique_identifier";
pub const CLIENT_VERSION_HEADER: &str = "client_version";
pub const TV_OS_VERSION_HEADER: &str = "tv_os_version";
pub const TV_DEVICE_MODEL_HEADER: &str = "tv_device_model";
pub const FASTLY_PROXY_ENABLED_HEADER: &str = "Fastly-Proxy-Enabled";
pub const FASTLY_BROWSER_HEADER: &str = "Fastly-Browser";

pub const PLATFORM_IOS: &str = "ios";
pub const PLATFORM_ANDROID: &str = "android";
pub const PLATFORM_WEB: &str = "web";
pub const PLATFORM_DESKTOP_APP: &str = "desktop_app";
pub const PLATFORM_IPAD: &str = "ipad";
pub const PLATFORM_ANDROID_TV: &str = "android_tv";
pub const PLATFORM_APPLE_TV: &str = "apple_tv";
pub const PLATFORM_SAMSUNG_TV: &str = "samsung_tv";
pub const PLATFORM_LG_TV: &str = "lg_tv";
pub const PLATFORM_AMAZON_FIRE_TV: &str = "amazon_fire_tv";
pub const PLATFORM_AMAZON_FIRE_TV_STICK: &str = "amazon_fire_tv_stick";
pub const PLATFORM_SMART_TV: &str = "smart_tv";
pub const PLATFORM_APPLE_WATCH: &str = "apple_watch";
pub const PLATFORM_ANDROID_WEAR_OS: &str = "android_wear_os";
pub const PLATFORM_ANDROID_HARMONY_OS: &str = "android_harmony_os";
pub const PLATFORM_ANDROID_AUTOMOTIVE_OS: &str = "android_automotive_os";
pub const PLATFORM_SONOS: &str = "sonos";
pub const PLATFORM_GOOGLE_BOT: &str = "google_bot";
pub const PLATFORM_TWITTER_BOT: &str = "twitter_bot";
pub const PLATFORM_PHP_API: &str = "php_api";
pub const PLATFORM_DASHBOARD: &str = "dashboard";
pub const PLATFORM_WATSON: &str = "watson";
pub const PLATFORM_OCTOPUS: &str = "octopus";
pub const PLATFORM_GO_KOUSSA: &str = "go_koussa";
pub const PLATFORM_SVIX_WEBHOOKS: &str = "svix_webhooks";
pub const PLATFORM_ALEXA: &str = "alexa";
pub const PLATFORM_NOT_AVAILABLE: &str = "not_available";

const IOS_USER_AGENT_PATTERNS: &[&str] = &["cfnetwork"];
const IPAD_USER_AGENT_PATTERNS: &[&str] = &["ipad"];
const APPLE_TV_USER_AGENT_PATTERNS: &[&str] = &["appletv", "tvos"];
const ANDROID_USER_AGENT_PATTERNS: &[&str] = &["okhttp", "anghami android", "dalvik"];
const WEB_USER_AGENT_PATTERNS: &[&str] = &["applewebkit", "mozilla", "chrome", "opera"];
const GOOGLE_BOT_USER_AGENT_PATTERNS: &[&str] = &["googlebot"];
const TWITTER_BOT_USER_AGENT_PATTERNS: &[&str] = &["twitterbot"];
const PHP_API_USER_AGENT_PATTERNS: &[&str] = &["anghami api", "php"];
const GO_CLIENT_USER_AGENT_PATTERNS: &[&str] = &[PLATFORM_GO_KOUSSA];
const SVIX_WEBHOOKS_USER_AGENT_PATTERNS: &[&str] = &["svix-webhooks"];
const OCTOPUS_USER_AGENT_PATTERNS: &[&str] = &["python-urllib", "octopus"];
const ANDROID_TV_USER_AGENT_PATTERNS: &[&str] = &["android tv"];
const SAMSUNG_TV_USER_AGENT_PATTERNS: &[&str] = &["tizen"];
const LG_TV_USER_AGENT_PATTERNS: &[&str] = &["web0s"];
const DESKTOP_APP_USER_AGENT_PATTERNS: &[&str] = &["electron"];
const SMART_TV_USER_AGENT_PATTERNS: &[&str] = &["smart"];
const AMAZON_FIRE_TV_USER_AGENT_PATTERNS: &[&str] = &["aftb", "afts"];
const AMAZON_FIRE_TV_STICK_USER_AGENT_PATTERNS: &[&str] = &["aftm", "aftt"];
const APPLE_WATCH_USER_AGENT_PATTERNS: &[&str] = &["anghami apple watch"];
const SONOS_USER_AGENT_PATTERNS: &[&str] = &["sonos"];
const ANDROID_WEAR_OS_USER_AGENT_PATTERNS: &[&str] = &["androidwearos"];
const ANDROID_HARMONY_WEAR_OS_USER_AGENT_PATTERNS: &[&str] = &["harmonywearos"];
const ANDROID_AUTOMOTIVE_OS_USER_AGENT_PATTERNS: &[&str] = &["automotiveos"];
const DASHBOARD_USER_AGENT_PATTERNS: &[&str] = &["dashboard"];
const WATSON_USER_AGENT_PATTERNS: &[&str] = &["watson"];

static DESKTOP_APP_VERSION_REGEX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"anghami/([0-9.]+).*electron").expect("desktop app version regex")
});

fn header_str<'a>(headers: &'a HeaderMap, name: &str) -> &'a str {
    headers
        .get(name)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
}

pub fn extract_ip(remote_addr: &str, headers: &HeaderMap) -> String {
    if trusted_proxy::is_trusted_proxy_remote_addr(remote_addr) {
        if let Some(value) = trusted_proxy::header_trimmed(headers, "cf-connecting-ip") {
            if value.parse::<IpAddr>().is_ok() {
                return value.to_string();
            }
        }
    }
    trusted_proxy::remote_host(remote_addr)
}

/// Mirrors legacy extractCountry: only a trusted proxy may supply CF-IPCountry,
/// and XX / T1 are "unknown" rather than countries.
pub fn extract_country(remote_addr: &str, headers: &HeaderMap) -> String {
    if !trusted_proxy::is_trusted_proxy_remote_addr(remote_addr) {
        return String::new();
    }
    let country = trusted_proxy::header_trimmed(headers, "cf-ipcountry")
        .unwrap_or("")
        .to_uppercase();
    if country.len() != 2 || country == "XX" || country == "T1" {
        return String::new();
    }
    if !country.bytes().all(|byte| byte.is_ascii_uppercase()) {
        return String::new();
    }
    country
}

pub fn extract_language(headers: &HeaderMap) -> String {
    let accept_language = header_str(headers, "accept-language");
    if accept_language.is_empty() {
        return "en".to_string();
    }
    accept_language
        .split(',')
        .next()
        .unwrap_or("")
        .trim()
        .split('-')
        .next()
        .unwrap_or("")
        .to_lowercase()
}

pub fn extract_device_info(user_agent: &str) -> String {
    if user_agent.is_empty() {
        return "unknown".to_string();
    }
    let user_agent = user_agent.to_lowercase();
    if user_agent.contains("mobile")
        || user_agent.contains("android")
        || user_agent.contains("iphone")
    {
        "mobile".to_string()
    } else if user_agent.contains("tablet") || user_agent.contains("ipad") {
        "tablet".to_string()
    } else if user_agent.contains("bot") || user_agent.contains("crawler") {
        "bot".to_string()
    } else {
        "desktop".to_string()
    }
}

fn contains_one_of(text: &str, patterns: &[&str]) -> bool {
    patterns.iter().any(|pattern| text.contains(pattern))
}

pub fn detect_platform(user_agent: &str, device_info: &str) -> String {
    let user_agent = user_agent.to_lowercase();
    if user_agent.contains(PLATFORM_ALEXA) {
        return PLATFORM_ALEXA.to_string();
    }
    let platform = detect_apple_platforms(&user_agent, device_info);
    if platform != PLATFORM_NOT_AVAILABLE {
        return platform.to_string();
    }
    let platform = detect_android_platforms(&user_agent, device_info);
    if platform != PLATFORM_NOT_AVAILABLE {
        return platform.to_string();
    }
    let platform = detect_tv_platforms(&user_agent);
    if platform != PLATFORM_NOT_AVAILABLE {
        return platform.to_string();
    }
    let platform = detect_web_platforms(&user_agent, device_info);
    if platform != PLATFORM_NOT_AVAILABLE {
        return platform.to_string();
    }
    detect_other_platforms(&user_agent).to_string()
}

fn detect_apple_platforms(user_agent: &str, device_info: &str) -> &'static str {
    if contains_one_of(user_agent, APPLE_TV_USER_AGENT_PATTERNS) {
        return PLATFORM_APPLE_TV;
    }
    if contains_one_of(user_agent, APPLE_WATCH_USER_AGENT_PATTERNS) {
        return PLATFORM_APPLE_WATCH;
    }
    if (device_info.starts_with('i') && !user_agent.contains(PLATFORM_ALEXA))
        || contains_one_of(user_agent, IOS_USER_AGENT_PATTERNS)
    {
        if contains_one_of(user_agent, IPAD_USER_AGENT_PATTERNS) {
            return PLATFORM_IPAD;
        }
        return PLATFORM_IOS;
    }
    PLATFORM_NOT_AVAILABLE
}

fn detect_android_platforms(user_agent: &str, device_info: &str) -> &'static str {
    if contains_one_of(user_agent, ANDROID_TV_USER_AGENT_PATTERNS) {
        return PLATFORM_ANDROID_TV;
    }
    if contains_one_of(user_agent, ANDROID_WEAR_OS_USER_AGENT_PATTERNS) {
        return PLATFORM_ANDROID_WEAR_OS;
    }
    if contains_one_of(user_agent, ANDROID_HARMONY_WEAR_OS_USER_AGENT_PATTERNS) {
        return PLATFORM_ANDROID_HARMONY_OS;
    }
    if contains_one_of(user_agent, ANDROID_AUTOMOTIVE_OS_USER_AGENT_PATTERNS) {
        return PLATFORM_ANDROID_AUTOMOTIVE_OS;
    }
    if (device_info.starts_with('a') && !user_agent.contains(PLATFORM_ALEXA))
        || contains_one_of(user_agent, ANDROID_USER_AGENT_PATTERNS)
    {
        return PLATFORM_ANDROID;
    }
    PLATFORM_NOT_AVAILABLE
}

fn detect_tv_platforms(user_agent: &str) -> &'static str {
    if contains_one_of(user_agent, SAMSUNG_TV_USER_AGENT_PATTERNS) {
        return PLATFORM_SAMSUNG_TV;
    }
    if contains_one_of(user_agent, LG_TV_USER_AGENT_PATTERNS) {
        return PLATFORM_LG_TV;
    }
    if contains_one_of(user_agent, AMAZON_FIRE_TV_USER_AGENT_PATTERNS) {
        return PLATFORM_AMAZON_FIRE_TV;
    }
    if contains_one_of(user_agent, AMAZON_FIRE_TV_STICK_USER_AGENT_PATTERNS) {
        return PLATFORM_AMAZON_FIRE_TV_STICK;
    }
    PLATFORM_NOT_AVAILABLE
}

fn detect_web_platforms(user_agent: &str, device_info: &str) -> &'static str {
    if (device_info.starts_with('w') && !user_agent.contains(PLATFORM_ALEXA))
        || contains_one_of(user_agent, WEB_USER_AGENT_PATTERNS)
    {
        if contains_one_of(user_agent, SMART_TV_USER_AGENT_PATTERNS) {
            return PLATFORM_SMART_TV;
        }
        return PLATFORM_WEB;
    }
    PLATFORM_NOT_AVAILABLE
}

fn detect_other_platforms(user_agent: &str) -> &'static str {
    let checks: &[(&[&str], &str)] = &[
        (DESKTOP_APP_USER_AGENT_PATTERNS, PLATFORM_DESKTOP_APP),
        (PHP_API_USER_AGENT_PATTERNS, PLATFORM_PHP_API),
        (DASHBOARD_USER_AGENT_PATTERNS, PLATFORM_DASHBOARD),
        (WATSON_USER_AGENT_PATTERNS, PLATFORM_WATSON),
        (GOOGLE_BOT_USER_AGENT_PATTERNS, PLATFORM_GOOGLE_BOT),
        (TWITTER_BOT_USER_AGENT_PATTERNS, PLATFORM_TWITTER_BOT),
        (SONOS_USER_AGENT_PATTERNS, PLATFORM_SONOS),
        (OCTOPUS_USER_AGENT_PATTERNS, PLATFORM_OCTOPUS),
        (GO_CLIENT_USER_AGENT_PATTERNS, PLATFORM_GO_KOUSSA),
        (SVIX_WEBHOOKS_USER_AGENT_PATTERNS, PLATFORM_SVIX_WEBHOOKS),
    ];
    for (patterns, platform) in checks {
        if contains_one_of(user_agent, patterns) {
            return platform;
        }
    }
    PLATFORM_NOT_AVAILABLE
}

pub fn detect_platform_version(
    user_agent: &str,
    device_info: &str,
    is_desktop_app: bool,
) -> String {
    if is_desktop_app {
        let lower = user_agent.to_lowercase();
        if let Some(captures) = DESKTOP_APP_VERSION_REGEX.captures(&lower) {
            if let Some(version) = captures.get(1) {
                return version.as_str().to_string();
            }
        }
    }
    if device_info.len() > 1 {
        return device_info
            .get(1..)
            .map(str::to_string)
            .unwrap_or_else(|| "N/A".to_string());
    }
    "N/A".to_string()
}

/// Extracts the full Device context from request metadata and, when present,
/// the AuthUser extension set by authentication middleware.
pub fn extract_device(
    remote_addr: &str,
    headers: &HeaderMap,
    auth_user: Option<&AuthUser>,
) -> Device {
    let user_agent = header_str(headers, "user-agent").to_string();
    let mut device = Device {
        ip: extract_ip(remote_addr, headers),
        country: extract_country(remote_addr, headers),
        user_agent: user_agent.clone(),
        language: extract_language(headers),
        device_info: extract_device_info(&user_agent),
        ..Default::default()
    };
    populate_advanced_device_info(headers, &mut device);

    if let Some(user) = auth_user {
        device.user = Some(user.clone());
        device.is_anonymous = false;
    } else {
        device.user = None;
        device.is_anonymous = true;
    }
    device
}

fn populate_advanced_device_info(headers: &HeaderMap, device: &mut Device) {
    if let Some(platform) = nonempty_header(headers, CLIENT_PLATFORM_HEADER) {
        device.platform = platform.to_string();
    }
    if device.platform.is_empty() {
        device.platform = detect_platform(&device.user_agent, &device.device_info);
    }
    if let Some(language) = nonempty_header(headers, LANGUAGE_HEADER) {
        device.language = language.to_string();
    }
    if let Some(identifier) = nonempty_header(headers, DEVICE_UNIQUE_IDENTIFIER_HEADER) {
        device.device_unique_identifier = identifier.to_string();
    }
    if let Some(version) = nonempty_header(headers, CLIENT_VERSION_HEADER) {
        device.platform_version = version.to_string();
    }
    if device.platform_version.is_empty() {
        device.platform_version = detect_platform_version(
            &device.user_agent,
            &device.device_info,
            device.platform == PLATFORM_DESKTOP_APP,
        );
    }
    if let Some(user_agent) = nonempty_header(headers, "user-agent") {
        device.user_agent = user_agent.to_string();
    }
    if nonempty_header(headers, FASTLY_PROXY_ENABLED_HEADER) == Some("1") {
        device.has_proxy_enabled = true;
    }
    if let Some(version) = nonempty_header(headers, TV_OS_VERSION_HEADER) {
        device.tv_os_version = version.to_string();
    }
    if let Some(model) = nonempty_header(headers, TV_DEVICE_MODEL_HEADER) {
        device.tv_device_model = model.to_string();
    }
    if let Some(browser) = nonempty_header(headers, FASTLY_BROWSER_HEADER) {
        device.browser = browser.to_lowercase();
    }
}

fn nonempty_header<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    let value = headers.get(name)?.to_str().ok()?;
    if value.is_empty() {
        None
    } else {
        Some(value)
    }
}

pub fn anonymous_device() -> Device {
    Device {
        is_anonymous: true,
        language: "en".to_string(),
        ..Default::default()
    }
}

/// Mirrors legacy DeviceCtx fallback: a stored Device extension wins, otherwise an
/// AuthUser extension becomes an authenticated Device, otherwise anonymous.
pub fn device_from_extensions(extensions: &Extensions) -> Device {
    if let Some(device) = extensions.get::<Device>() {
        return device.clone();
    }
    if let Some(user) = extensions.get::<AuthUser>() {
        return Device {
            user: Some(user.clone()),
            language: "en".to_string(),
            is_anonymous: false,
            ip: user.ip.clone(),
            ..Default::default()
        };
    }
    anonymous_device()
}

pub fn is_authenticated_device(extensions: &Extensions) -> bool {
    let device = device_from_extensions(extensions);
    !device.is_anonymous && device.user.is_some()
}

pub fn user_from_device(extensions: &Extensions) -> Option<AuthUser> {
    let device = device_from_extensions(extensions);
    if device.is_anonymous {
        None
    } else {
        device.user
    }
}

pub fn language_from_device(extensions: &Extensions) -> String {
    device_from_extensions(extensions).language
}

pub fn is_desktop_app(device: &Device) -> bool {
    device.platform == PLATFORM_DESKTOP_APP
}

impl Device {
    pub fn is_desktop_app(&self) -> bool {
        is_desktop_app(self)
    }
}

fn request_remote_addr(request: &Request) -> String {
    request
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|ConnectInfo(address)| address.to_string())
        .unwrap_or_default()
}

pub async fn device_middleware(mut request: Request, next: Next) -> Response {
    let remote_addr = request_remote_addr(&request);
    let auth_user = request.extensions().get::<AuthUser>().cloned();
    let device = extract_device(&remote_addr, request.headers(), auth_user.as_ref());
    request.extensions_mut().insert(device);
    next.run(request).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::TEST_ENV_MUTEX;
    use axum::http::HeaderValue;

    fn make_headers(values: &[(&str, &str)]) -> HeaderMap {
        let mut headers = HeaderMap::new();
        for (name, value) in values {
            headers.insert(
                axum::http::HeaderName::from_bytes(name.as_bytes()).unwrap(),
                HeaderValue::from_str(value).unwrap(),
            );
        }
        headers
    }

    #[test]
    fn extract_ip_only_trusts_configured_proxy_header() {
        let _guard = TEST_ENV_MUTEX.lock().unwrap();
        std::env::set_var("TRUSTED_PROXY_CIDRS", "203.0.113.0/24");
        let headers = make_headers(&[("cf-connecting-ip", "8.8.8.8")]);
        assert_eq!(extract_ip("198.51.100.10:1234", &headers), "198.51.100.10");
        assert_eq!(extract_ip("203.0.113.10:1234", &headers), "8.8.8.8");
        std::env::remove_var("TRUSTED_PROXY_CIDRS");
    }

    #[test]
    fn extracts_country_only_from_trusted_proxy() {
        let _guard = TEST_ENV_MUTEX.lock().unwrap();
        std::env::set_var("TRUSTED_PROXY_CIDRS", "203.0.113.0/24");
        let headers = make_headers(&[("cf-ipcountry", "ca")]);
        assert_eq!(extract_country("203.0.113.10:443", &headers), "CA");
        assert_eq!(extract_country("198.51.100.10:443", &headers), "");
        for value in ["XX", "T1", "", "CAN", "C1", " "] {
            let headers = make_headers(&[("cf-ipcountry", value)]);
            assert_eq!(extract_country("203.0.113.10:443", &headers), "");
        }
        std::env::remove_var("TRUSTED_PROXY_CIDRS");
    }

    #[test]
    fn extracts_language_primary_subtag() {
        for (header, want) in [
            ("", "en"),
            ("en", "en"),
            ("en-US,en;q=0.9", "en"),
            ("fr-FR,fr;q=0.9", "fr"),
            ("de-DE", "de"),
            ("AR-LB", "ar"),
            ("  en-GB  ,en", "en"),
        ] {
            let mut map = HeaderMap::new();
            if !header.is_empty() {
                map.insert("accept-language", HeaderValue::from_str(header).unwrap());
            }
            assert_eq!(extract_language(&map), want, "header {header:?}");
        }
    }

    #[test]
    fn extracts_device_info_from_user_agent() {
        for (ua, want) in [
            ("", "unknown"),
            ("Mozilla/5.0 (Macintosh; Intel Mac OS X)", "desktop"),
            (
                "Mozilla/5.0 (iPhone; CPU iPhone OS 17 like Mac OS X) AppleWebKit/605",
                "mobile",
            ),
            (
                "Mozilla/5.0 (iPad; CPU OS 17_0 like Mac OS X) AppleWebKit/605",
                "tablet",
            ),
            (
                "Mozilla/5.0 (Linux; Android 14; Pixel) AppleWebKit/537",
                "mobile",
            ),
            ("Googlebot/2.1 (+http://www.google.com/bot.html)", "bot"),
        ] {
            assert_eq!(extract_device_info(ua), want, "ua {ua:?}");
        }
    }

    #[test]
    fn detects_platforms_and_versions() {
        assert_eq!(
            detect_platform("Mozilla/5.0 (Macintosh) AppleWebKit/605", "desktop"),
            PLATFORM_WEB
        );
        assert_eq!(
            detect_platform("Some android tv client", "mobile"),
            PLATFORM_ANDROID_TV
        );
        assert_eq!(
            detect_platform("Mozilla/5.0 (iPad; CPU OS 17_0)", "ipad"),
            PLATFORM_IPAD
        );
        assert_eq!(
            detect_platform("anghami/1.2.3 electron", "desktop"),
            PLATFORM_DESKTOP_APP
        );
        assert_eq!(
            detect_platform_version("anghami/1.2.3 electron", "desktop", true),
            "1.2.3"
        );
        assert_eq!(detect_platform_version("ua", "mobile", false), "obile");
        assert_eq!(detect_platform_version("ua", "x", false), "N/A");
    }

    #[test]
    fn extracts_all_device_headers_and_auth_user() {
        let map = make_headers(&[
            ("user-agent", "Mozilla/5.0 AppleWebKit/605"),
            ("client_platform", "ios"),
            ("language", "fr"),
            ("device_unique_identifier", "device-123"),
            ("client_version", "9.1"),
            ("tv_os_version", "tv17"),
            ("tv_device_model", "model-x"),
            ("fastly-proxy-enabled", "1"),
            ("fastly-browser", "Safari"),
        ]);
        let user = AuthUser {
            user_id: 7,
            business_id: 3,
            ip: "4.5.6.7".into(),
            ..Default::default()
        };
        let device = extract_device("198.51.100.2:9000", &map, Some(&user));
        assert_eq!(device.ip, "198.51.100.2");
        assert_eq!(device.user_agent, "Mozilla/5.0 AppleWebKit/605");
        assert_eq!(device.device_info, "desktop");
        assert_eq!(device.platform, "ios");
        assert_eq!(device.language, "fr");
        assert_eq!(device.device_unique_identifier, "device-123");
        assert_eq!(device.platform_version, "9.1");
        assert_eq!(device.tv_os_version, "tv17");
        assert_eq!(device.tv_device_model, "model-x");
        assert!(device.has_proxy_enabled);
        assert_eq!(device.browser, "safari");
        assert!(!device.is_anonymous);
        assert_eq!(device.user.unwrap().user_id, 7);
    }

    #[test]
    fn device_extension_falls_back_to_auth_user_then_anonymous() {
        let extensions = Extensions::new();
        let anonymous = device_from_extensions(&extensions);
        assert!(anonymous.is_anonymous);
        assert_eq!(anonymous.language, "en");
        assert!(user_from_device(&extensions).is_none());

        let mut extensions = Extensions::new();
        extensions.insert(AuthUser {
            user_id: 7,
            business_id: 3,
            ip: "4.5.6.7".into(),
            ..Default::default()
        });
        let device = device_from_extensions(&extensions);
        assert!(!device.is_anonymous);
        assert_eq!(device.user.unwrap().user_id, 7);
        assert_eq!(device.ip, "4.5.6.7");
        assert_eq!(device.language, "en");
        assert!(is_authenticated_device(&extensions));
        assert_eq!(language_from_device(&extensions), "en");
    }
}
