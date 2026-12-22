use chrono::{DateTime, TimeDelta, Utc};
pub mod delivery;
pub struct Resolution<'a> {
    pub business: i64,
    pub app: &'a str,
    pub subject_type: &'a str,
    pub id: i64,
    pub user: Option<i64>,
    pub event: Option<&'a str>,
}
/// Several subjects of one kind to resolve, each for everyone or for one user.
/// `event` limits the ones given for a single user.
pub struct Resolutions<'a> {
    pub business: i64,
    pub app: &'a str,
    pub subject_type: &'a str,
    pub subjects: &'a [(i64, Option<i64>)],
    pub event: &'a str,
}
pub mod email;
#[derive(Clone, Default)]
pub struct Event {
    pub business: i64,
    pub app: String,
    pub event: String,
    pub actor: i64,
    pub subject_type: String,
    pub subject_id: i64,
    pub subject_title: String,
    pub title: String,
    pub body: String,
    pub link: String,
    pub context: String,
    pub color: String,
    pub needs_action: bool,
    pub dedupe: String,
}
pub mod preferences;
pub mod schedule;
pub struct Filter {
    pub app: String,
    pub kind: String,
    pub unread: bool,
    pub done: bool,
    pub needs_you: bool,
    pub limit: i32,
}
impl Filter {
    pub fn valid(&self) -> bool {
        self.app.len() <= 32
            && !(self.done && self.needs_you)
            && matches!(
                self.kind.as_str(),
                "" | "assigned" | "mentioned" | "commented" | "status_changed" | "due_soon"
            )
    }
}
pub fn keywords(raw: Vec<String>) -> Result<Vec<String>, &'static str> {
    let mut seen = std::collections::HashSet::new();
    let mut clean = Vec::new();
    for value in raw {
        let word = value.split_whitespace().collect::<Vec<_>>().join(" ");
        if !(2..=60).contains(&word.chars().count()) {
            return Err("each keyword must be 2 to 60 characters");
        }
        if seen.insert(word.to_lowercase()) {
            clean.push(word)
        }
    }
    if clean.len() > 20 {
        return Err("at most 20 keywords");
    }
    clean.sort();
    Ok(clean)
}
pub fn important(user: i64, mut ids: Vec<i64>) -> Result<Vec<i64>, &'static str> {
    if ids.iter().any(|id| *id <= 0 || *id == user) {
        return Err("choose other people in this workspace");
    }
    ids.sort_unstable();
    ids.dedup();
    if ids.len() > 20 {
        return Err("at most 20 important people");
    }
    Ok(ids)
}
#[cfg(test)]
mod targeting_tests {
    use super::*;
    #[test]
    fn normalization_precedes_limits_and_preserves_first_spelling() {
        assert_eq!(
            keywords(vec![" École \n A ".into(), "école a".into(), "سلام".into()]).unwrap(),
            ["École A", "سلام"]
        );
        assert!(keywords(vec![" ش ".into()]).is_err());
        assert_eq!(important(9, vec![3, 2, 3]).unwrap(), [2, 3]);
        assert!(important(9, vec![9]).is_err());
        assert!(important(30, (1..=21).collect()).is_err());
    }
}

#[derive(Clone, Copy)]
pub struct Recipient {
    pub business: i64,
    pub user: i64,
}

pub enum Change {
    Read(i64),
    ReadAll,
    ReadAllForApp(&'static str),
    Done(i64),
    Snooze(i64, Option<DateTime<Utc>>),
    Bulk(BulkAction, Vec<i64>),
    Pause {
        until: Option<DateTime<Utc>>,
        release: DateTime<Utc>,
    },
}

pub enum BulkAction {
    Read,
    Unread,
    Done,
    Snooze(DateTime<Utc>),
}

#[derive(Debug, PartialEq)]
pub enum InboxError {
    Invalid(&'static str),
    NotFound,
    Storage,
}

fn valid_deadline(until: DateTime<Utc>, now: DateTime<Utc>) -> bool {
    until > now && until - now <= TimeDelta::days(30)
}

const BAD_SNOOZE: InboxError =
    InboxError::Invalid("notifications: invalid preference: snooze must end within 30 days");

impl Change {
    pub fn pause(until: Option<DateTime<Utc>>, now: DateTime<Utc>) -> Result<Self, InboxError> {
        if until.is_some_and(|end| !valid_deadline(end, now)) {
            return Err(InboxError::Invalid(
                "notifications: invalid preference: a pause must end within 30 days",
            ));
        }
        Ok(Self::Pause {
            until,
            release: until.unwrap_or(now),
        })
    }
    pub fn snooze(
        id: i64,
        until: Option<DateTime<Utc>>,
        now: DateTime<Utc>,
    ) -> Result<Self, InboxError> {
        if until.is_some_and(|end| !valid_deadline(end, now)) {
            return Err(BAD_SNOOZE);
        }
        Ok(Self::Snooze(id, until))
    }
    pub fn bulk(
        action: &str,
        mut ids: Vec<i64>,
        until: Option<DateTime<Utc>>,
        now: DateTime<Utc>,
    ) -> Result<Self, InboxError> {
        let action = match action {
            "read" => BulkAction::Read,
            "unread" => BulkAction::Unread,
            "done" => BulkAction::Done,
            "snooze" => BulkAction::Snooze(
                until
                    .filter(|end| valid_deadline(*end, now))
                    .ok_or(BAD_SNOOZE)?,
            ),
            _ => {
                return Err(InboxError::Invalid(
                    "notifications: invalid preference: unknown action",
                ))
            }
        };
        if !(1..=200).contains(&ids.len()) {
            return Err(InboxError::Invalid(
                "notifications: invalid preference: choose between 1 and 200 notifications",
            ));
        }
        if ids.iter().any(|id| *id <= 0) {
            return Err(InboxError::Invalid(
                "notifications: invalid preference: invalid notification id",
            ));
        }
        let mut seen = std::collections::HashSet::new();
        ids.retain(|id| seen.insert(*id));
        Ok(Self::Bulk(action, ids))
    }
}

pub const UNSUBSCRIBE_LINK_LIFETIME: TimeDelta = TimeDelta::days(90);

pub fn supported_language(value: &str) -> bool {
    matches!(value, "en" | "ar" | "fr")
}

pub enum ProfileError {
    UnknownLanguage,
    Storage,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snooze_allows_thirty_days_but_not_an_expired_deadline() {
        let now = DateTime::UNIX_EPOCH;
        let last = now + TimeDelta::days(30);
        assert!(Change::snooze(1, Some(last), now).is_ok());
        assert!(Change::snooze(1, Some(now), now).is_err());
        assert!(Change::snooze(1, Some(last + TimeDelta::milliseconds(1)), now).is_err());
        assert!(Change::snooze(1, None, now).is_ok());
        assert!(Change::bulk("snooze", vec![1], None, now).is_err());
    }

    #[test]
    fn bulk_validates_before_deduplication() {
        let now = DateTime::UNIX_EPOCH;
        assert!(Change::bulk("done", vec![1; 201], None, now).is_err());
        assert!(Change::bulk("done", vec![1, 0], None, now).is_err());
        let Ok(Change::Bulk(BulkAction::Done, ids)) =
            Change::bulk("done", vec![5, 1, 5], None, now)
        else {
            panic!("valid batch rejected")
        };
        assert_eq!(ids, [5, 1]);
    }

    #[test]
    fn ending_a_pause_releases_held_messages_at_the_request_time() {
        let now = DateTime::UNIX_EPOCH;
        assert!(
            matches!(Change::pause(None,now),Ok(Change::Pause{until:None,release}) if release==now)
        );
        assert!(Change::pause(Some(now), now).is_err());
    }
}
