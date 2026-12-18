use regex::Regex;
use std::sync::LazyLock;
pub fn version_name(raw: &str) -> bool {
    static VERSION: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^v?[0-9]+(\.[0-9]+)*([-+][0-9A-Za-z.-]+)?$").unwrap());
    static DATE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^[0-9]{4}-[0-9]{2}-[0-9]{2}$").unwrap());
    let raw = raw.trim();
    let name = raw.strip_prefix("refs/tags/").unwrap_or(raw);
    VERSION.is_match(name) && !DATE.is_match(name)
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
