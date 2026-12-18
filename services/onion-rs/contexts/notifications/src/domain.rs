use chrono::TimeDelta;

pub const UNSUBSCRIBE_LINK_LIFETIME: TimeDelta = TimeDelta::days(90);

pub fn supported_language(value: &str) -> bool {
    matches!(value, "en" | "ar" | "fr")
}

pub enum ProfileError {
    UnknownLanguage,
    Storage,
}
