/// The largest settings one view may keep, in bytes. A full board is a few hundred.
pub const MAX_BYTES: usize = 8 << 10;

/// The views a person can set up. The name is part of the stored key.
pub fn known(view: &str) -> bool {
    matches!(view, "board" | "list-columns" | "list-groups")
}

/// Settings are opaque to the server beyond being a JSON object of a sane size.
pub fn check(settings: &str) -> Result<(), &'static str> {
    if settings.len() > MAX_BYTES {
        return Err("settings must be at most 8192 bytes");
    }
    match serde_json::from_str::<serde_json::Value>(settings) {
        Ok(serde_json::Value::Object(_)) => Ok(()),
        _ => Err("settings must be a JSON object"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_object_within_the_limit_is_kept() {
        assert!(check(r#"{"groupBy":"none"}"#).is_ok());
        for bad in ["", "null", "[]", "3", "{nope"] {
            assert_eq!(check(bad), Err("settings must be a JSON object"), "{bad}");
        }
        let sized = |bytes: usize| format!(r#"{{"a":"{}"}}"#, "x".repeat(bytes - 8));
        assert!(check(&sized(MAX_BYTES)).is_ok());
        assert_eq!(
            check(&sized(MAX_BYTES + 1)),
            Err("settings must be at most 8192 bytes")
        );
    }

    #[test]
    fn only_the_three_views_exist() {
        assert!(known("board") && known("list-columns") && known("list-groups"));
        assert!(!known("") && !known("Board") && !known("timeline"));
    }
}
