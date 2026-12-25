//! Rules for a person's in-app guide preferences.

use std::collections::BTreeSet;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

pub const MAX_TOPIC_ID_LEN: usize = 120;
pub const MAX_DISMISSED: usize = 5000;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Guide {
    pub enabled: bool,
    pub dismissed: Vec<String>,
    pub intro_seen: bool,
}

impl Default for Guide {
    fn default() -> Self {
        Self {
            enabled: true,
            dismissed: Vec::new(),
            intro_seen: false,
        }
    }
}

/// One update from a client. Changes are merged rather than replacing the
/// stored value, so two devices do not undo each other.
#[derive(Clone, Debug, Default)]
pub struct GuideChange {
    pub enabled: Option<bool>,
    pub dismiss: Vec<String>,
    pub restore: Vec<String>,
    pub restore_all: bool,
    pub intro_seen: Option<bool>,
}

/// Why a change was not saved.
#[derive(Debug, PartialEq)]
pub enum GuideError {
    /// The rules refuse the change; the message is safe to show the caller.
    Rejected(String),
    /// The stored value could not be read or written.
    Storage(String),
}

#[async_trait]
pub trait GuideStore: Send + Sync {
    async fn guide(&self, user_id: i64) -> Result<Guide, String>;

    /// Merges the change into the stored value and returns the result.
    async fn change_guide(&self, user_id: i64, change: GuideChange) -> Result<Guide, GuideError>;
}

pub fn valid_topic_id(id: &str) -> bool {
    let valid_word = |word: &str| {
        !word.is_empty()
            && word
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
    };
    id.len() <= MAX_TOPIC_ID_LEN
        && id.contains('.')
        && id
            .split('.')
            .all(|segment| segment.split('-').all(valid_word))
}

pub fn apply(current: Guide, change: GuideChange) -> Result<Guide, String> {
    let mut dismissed: BTreeSet<String> = if change.restore_all {
        BTreeSet::new()
    } else {
        current.dismissed.into_iter().collect()
    };
    for id in &change.restore {
        dismissed.remove(id);
    }
    for id in change.dismiss {
        if !valid_topic_id(&id) {
            let echoed: String = id.chars().take(MAX_TOPIC_ID_LEN).collect();
            return Err(format!("invalid guide topic id: {echoed}"));
        }
        dismissed.insert(id);
    }
    if dismissed.len() > MAX_DISMISSED {
        return Err(format!(
            "at most {MAX_DISMISSED} guide topics can be dismissed"
        ));
    }
    Ok(Guide {
        enabled: change.enabled.unwrap_or(current.enabled),
        dismissed: dismissed.into_iter().collect(),
        intro_seen: change.intro_seen.unwrap_or(current.intro_seen),
    })
}

/// Reads the stored value; nothing stored means the person has the defaults.
pub fn decode(raw: Option<&str>) -> Result<Guide, String> {
    match raw {
        None | Some("" | "null") => Ok(Guide::default()),
        Some(raw) => serde_json::from_str(raw).map_err(|error| error.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    fn dismiss(values: &[&str]) -> GuideChange {
        GuideChange {
            dismiss: ids(values),
            ..GuideChange::default()
        }
    }

    fn dismissed(values: &[&str]) -> Guide {
        Guide {
            dismissed: ids(values),
            ..Guide::default()
        }
    }

    #[test]
    fn default_is_on_with_nothing_dismissed() {
        assert_eq!(
            Guide::default(),
            Guide {
                enabled: true,
                dismissed: vec![],
                intro_seen: false,
            }
        );
    }

    #[test]
    fn decode_none_and_null_give_default() {
        for raw in [None, Some("null"), Some("")] {
            assert_eq!(decode(raw), Ok(Guide::default()), "{raw:?}");
        }
    }

    #[test]
    fn decode_fills_missing_fields() {
        assert_eq!(
            decode(Some(r#"{"enabled":false}"#)),
            Ok(Guide {
                enabled: false,
                dismissed: vec![],
                intro_seen: false,
            })
        );
    }

    #[test]
    fn dismiss_adds_sorted_without_duplicates() {
        let next = apply(Guide::default(), dismiss(&["hub.b", "hub.a", "hub.a"])).unwrap();
        assert_eq!(next.dismissed, ids(&["hub.a", "hub.b"]));
    }

    #[test]
    fn two_devices_dismissing_different_topics_keep_both() {
        let first = apply(Guide::default(), dismiss(&["hub.a"])).unwrap();
        let second = apply(first, dismiss(&["hub.b"])).unwrap();
        assert_eq!(second.dismissed, ids(&["hub.a", "hub.b"]));
    }

    #[test]
    fn restore_removes_and_ignores_unknown() {
        let change = GuideChange {
            restore: ids(&["hub.a", "hub.unknown"]),
            ..GuideChange::default()
        };
        let next = apply(dismissed(&["hub.a", "hub.b"]), change).unwrap();
        assert_eq!(next.dismissed, ids(&["hub.b"]));
    }

    #[test]
    fn restore_all_then_dismiss_in_one_change() {
        let change = GuideChange {
            restore_all: true,
            dismiss: ids(&["hub.c"]),
            ..GuideChange::default()
        };
        let next = apply(dismissed(&["hub.a"]), change).unwrap();
        assert_eq!(next.dismissed, ids(&["hub.c"]));
    }

    #[test]
    fn invalid_id_is_rejected() {
        let too_long = format!("hub.{}", "a".repeat(MAX_TOPIC_ID_LEN - 3));
        assert_eq!(too_long.len(), 121);
        for id in ["Hub.A", "hub", "hub..a", "hub.a_b", too_long.as_str()] {
            let error = apply(Guide::default(), dismiss(&[id])).unwrap_err();
            let echoed = &id[..id.len().min(MAX_TOPIC_ID_LEN)];
            assert!(error.contains(echoed), "{error}");
        }
        assert!(valid_topic_id("hub.account.full-name"));
        assert!(valid_topic_id(&too_long[..MAX_TOPIC_ID_LEN]));
        for id in ["hub.-a", "hub.a-", "hub.a--b", ".hub.a", "hub.a."] {
            assert!(!valid_topic_id(id), "{id}");
        }
    }

    #[test]
    fn rejected_id_is_echoed_only_up_to_the_length_limit() {
        let huge = "\u{e9}".repeat(10_000);
        let error = apply(Guide::default(), dismiss(&[&huge])).unwrap_err();
        assert_eq!(
            error,
            format!(
                "invalid guide topic id: {}",
                "\u{e9}".repeat(MAX_TOPIC_ID_LEN)
            )
        );
    }

    #[test]
    fn over_limit_is_rejected() {
        let distinct = |count: usize| GuideChange {
            dismiss: (0..count).map(|index| format!("hub.t{index}")).collect(),
            ..GuideChange::default()
        };
        assert!(apply(Guide::default(), distinct(MAX_DISMISSED)).is_ok());
        assert!(apply(Guide::default(), distinct(MAX_DISMISSED + 1)).is_err());
    }

    #[test]
    fn enabled_and_intro_seen_only_change_when_sent() {
        let current = Guide {
            enabled: false,
            dismissed: vec![],
            intro_seen: true,
        };
        assert_eq!(
            apply(current.clone(), GuideChange::default()),
            Ok(current.clone())
        );
        let change = GuideChange {
            enabled: Some(true),
            intro_seen: Some(false),
            ..GuideChange::default()
        };
        assert_eq!(apply(current, change), Ok(Guide::default()));
    }

    #[test]
    fn decode_rejects_malformed_json() {
        assert!(decode(Some("{")).is_err());
    }

    #[test]
    fn decode_of_an_empty_object_is_enabled() {
        assert_eq!(decode(Some("{}")).map(|guide| guide.enabled), Ok(true));
    }
}
