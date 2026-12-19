use std::sync::OnceLock;

use regex::Regex;

use crate::config;

fn production_patterns() -> &'static Vec<Regex> {
    static PATTERNS: OnceLock<Vec<Regex>> = OnceLock::new();
    PATTERNS.get_or_init(|| {
        [
            r"^https://voxire\.com$",
            r"^https://[a-z0-9-]+\.voxire\.com$",
            r"^https://voxelect\.com$",
            r"^https://[a-z0-9-]+\.voxelect\.com$",
            r"^https://[a-z0-9-]+\.voxire\.tech$",
            r"^https://rtylr\.com$",
            r"^https://[a-z0-9-]+\.rtylr\.com$",
            r"^https://voxhires\.com$",
            r"^https://[a-z0-9-]+\.voxhires\.com$",
        ]
        .iter()
        .map(|pattern| Regex::new(pattern).expect("valid origin regex"))
        .collect()
    })
}

fn development_patterns() -> &'static Vec<Regex> {
    static PATTERNS: OnceLock<Vec<Regex>> = OnceLock::new();
    PATTERNS.get_or_init(|| {
        [
            r"^http://localhost(:\d+)?$",
            r"^http://127\.0\.0\.1(:\d+)?$",
        ]
        .iter()
        .map(|pattern| Regex::new(pattern).expect("valid origin regex"))
        .collect()
    })
}

pub fn is_allowed(origin: &str) -> bool {
    if production_patterns()
        .iter()
        .any(|pattern| pattern.is_match(origin))
    {
        return true;
    }
    !config::is_production()
        && development_patterns()
            .iter()
            .any(|pattern| pattern.is_match(origin))
}
