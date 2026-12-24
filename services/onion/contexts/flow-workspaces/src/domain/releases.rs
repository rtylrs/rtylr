use chrono::NaiveDateTime;
use regex::Regex;
use std::sync::LazyLock;

pub const MAX_RELEASE_VERSION_LENGTH: usize = 100;
/// Matches flow_releases.url.
pub const MAX_RELEASE_URL_LENGTH: usize = 500;

static VERSION: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^v?[0-9]+(\.[0-9]+)*([-+][0-9A-Za-z.-]+)?$").unwrap());
static DATE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[0-9]{4}-[0-9]{2}-[0-9]{2}$").unwrap());

pub fn version_name(raw: &str) -> bool {
    let raw = raw.trim();
    let name = raw.strip_prefix("refs/tags/").unwrap_or(raw);
    VERSION.is_match(name) && !DATE.is_match(name)
}
pub fn release_version_from_deployment(reference: &str, sha: &str, at: NaiveDateTime) -> String {
    let reference = reference.trim();
    let reference = reference.strip_prefix("refs/tags/").unwrap_or(reference);
    if VERSION.is_match(reference) {
        return reference.to_owned();
    }
    if sha.len() >= 7 {
        if let Some(short) = sha.get(..7) {
            return short.to_owned();
        }
        return sha.to_owned();
    }
    at.format("%Y-%m-%d").to_string()
}
pub fn version(raw: &str) -> Option<&str> {
    let v = raw.trim();
    (!v.is_empty() && v.chars().count() <= 100 && !v.chars().any(char::is_control)).then_some(v)
}
pub fn valid_changelog(internal: &str, client: &str, language: &str) -> bool {
    matches!(language, "en" | "ar")
        && internal.chars().count() <= 20000
        && client.chars().count() <= 20000
}
