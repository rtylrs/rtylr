use chrono::{Duration, NaiveDateTime, Utc};
use onion_platform::pos_history::{new_key, Line, Who};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TerminalError {
    TerminalNotFound,
    /// Another request moved the terminal after its location was checked.
    TerminalMoved,
    LocationNotFound,
    /// The caller's role does not cover the location.
    NotAllowed,
    /// Team does not assign the caller to the location.
    NotAssigned,
    Validation(String),
    Other(String),
}

impl From<String> for TerminalError {
    fn from(value: String) -> Self {
        Self::Other(value)
    }
}

impl std::fmt::Display for TerminalError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TerminalNotFound => write!(formatter, "terminal not found"),
            Self::TerminalMoved => write!(formatter, "terminal moved, try again"),
            Self::LocationNotFound => write!(formatter, "location not found"),
            Self::NotAllowed => write!(formatter, "not allowed at this location"),
            Self::NotAssigned => write!(formatter, "not assigned to this location"),
            Self::Validation(message) | Self::Other(message) => write!(formatter, "{message}"),
        }
    }
}

impl std::error::Error for TerminalError {}

#[derive(Debug, Clone, Default)]
pub struct Terminal {
    pub id: i64,
    pub business_id: i64,
    pub branch_id: i64,
    pub name: String,
    pub device_id: Option<String>,
    pub is_active: bool,
    pub last_seen_at: Option<NaiveDateTime>,
    pub created_at: Option<NaiveDateTime>,
}

impl Terminal {
    pub fn is_online(&self) -> bool {
        let Some(last_seen_at) = self.last_seen_at else {
            return false;
        };
        Utc::now().naive_utc().signed_duration_since(last_seen_at) <= Duration::minutes(5)
    }
}

#[derive(Debug, Clone, Default)]
pub struct TerminalInput {
    pub business_id: i64,
    /// The account adding the register.
    pub account: i64,
    pub branch_id: i64,
    pub name: String,
    pub device_id: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct TerminalUpdateInput {
    pub id: i64,
    pub business_id: i64,
    /// The account changing the register.
    pub account: i64,
    pub branch_id: i64,
    pub name: String,
    pub device_id: Option<String>,
    pub is_active: bool,
    /// When set, the row is only updated while the terminal is still at this location.
    pub expected_branch_id: Option<i64>,
}

/// The locations whose terminals a caller may see or manage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Branches {
    All,
    Only(Vec<i64>),
}

impl Branches {
    pub fn covers(&self, branch_id: i64) -> bool {
        match self {
            Self::All => true,
            Self::Only(ids) => ids.contains(&branch_id),
        }
    }

    pub fn union(self, other: Self) -> Self {
        match (self, other) {
            (Self::All, _) | (_, Self::All) => Self::All,
            (Self::Only(mut ids), Self::Only(more)) => {
                ids.extend(more);
                ids.sort_unstable();
                ids.dedup();
                Self::Only(ids)
            }
        }
    }

    pub fn intersect(self, other: Self) -> Self {
        match (self, other) {
            (Self::All, other) | (other, Self::All) => other,
            (Self::Only(ids), Self::Only(more)) => {
                Self::Only(ids.into_iter().filter(|id| more.contains(id)).collect())
            }
        }
    }
}

/// Who is asking, as far as terminal locations go.
#[derive(Debug, Clone)]
pub struct Caller {
    pub user_id: i64,
    /// Owners, admins and business wide POS staff managers skip the Team check.
    pub every_location: bool,
    /// Locations the caller's role covers for the action.
    pub role: Branches,
}

/// The role always applies. Team assignment applies unless the caller runs every
/// location; `None` means no assignment in the business yet, which allows every location.
pub fn visible_branches(role: Branches, every_location: bool, team: Option<Vec<i64>>) -> Branches {
    match team {
        Some(ids) if !every_location => role.intersect(Branches::Only(ids)),
        _ => role,
    }
}

/// Where a register is in use, and under what name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub location: i64,
    pub name: String,
    pub active: bool,
}

/// The History lines of a register change. A location gains or loses a register
/// when it is switched on or off, or moved to or from another location. A new
/// name alone is neither.
pub fn register_lines(
    business: i64,
    account: i64,
    terminal: i64,
    before: Option<&Place>,
    after: &Place,
) -> Vec<Line> {
    let line = |action: &'static str, place: &Place| Line {
        business,
        location: place.location,
        terminal: Some(terminal),
        who: Who::account(account),
        action,
        entity_type: "terminal",
        entity: Some(terminal),
        state: serde_json::json!({"register_name": place.name}),
        key: new_key(action),
    };
    let was = before.filter(|place| place.active);
    let is = Some(after).filter(|place| place.active);
    if was.map(|place| place.location) == is.map(|place| place.location) {
        return Vec::new();
    }
    let removed = was.map(|place| line("device.terminal_removed", place));
    let added = is.map(|place| line("device.terminal_added", place));
    removed.into_iter().chain(added).collect()
}

pub fn validate_terminal_input(input: &TerminalInput) -> Result<(), String> {
    if input.business_id == 0 {
        return Err("business id is required".to_string());
    }
    if input.branch_id == 0 {
        return Err("branch id is required".to_string());
    }
    if input.name.is_empty() {
        return Err("terminal name is required".to_string());
    }
    Ok(())
}

pub fn validate_terminal_update_input(input: &TerminalUpdateInput) -> Result<(), String> {
    if input.id == 0 {
        return Err("terminal id is required".to_string());
    }
    if input.business_id == 0 {
        return Err("business id is required".to_string());
    }
    if input.name.is_empty() {
        return Err("terminal name is required".to_string());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::Branches::{All, Only};
    use super::*;

    #[test]
    fn a_location_is_told_when_it_gains_or_loses_a_register() {
        let place = |location, active| Place {
            location,
            name: "Bar".into(),
            active,
        };
        let seen = |before: Option<Place>, after: Place| {
            register_lines(1, 7, 5, before.as_ref(), &after)
                .into_iter()
                .map(|line| (line.action, line.location))
                .collect::<Vec<_>>()
        };
        let (added, removed) = ("device.terminal_added", "device.terminal_removed");
        assert_eq!(seen(None, place(2, true)), [(added, 2)]);
        assert_eq!(seen(Some(place(2, true)), place(2, false)), [(removed, 2)]);
        assert_eq!(seen(Some(place(2, false)), place(2, true)), [(added, 2)]);
        assert_eq!(
            seen(Some(place(2, true)), place(3, true)),
            [(removed, 2), (added, 3)]
        );
        assert_eq!(seen(Some(place(2, true)), place(3, false)), [(removed, 2)]);
        assert!(seen(Some(place(2, true)), place(2, true)).is_empty());
        assert!(seen(Some(place(2, false)), place(3, false)).is_empty());
    }

    #[test]
    fn the_role_and_team_both_limit_the_visible_locations() {
        assert_eq!(visible_branches(All, true, Some(vec![4])), All);
        assert_eq!(visible_branches(All, false, None), All);
        assert_eq!(
            visible_branches(All, false, Some(vec![4, 5])),
            Only(vec![4, 5])
        );
        assert_eq!(visible_branches(Only(vec![4]), false, None), Only(vec![4]));
        assert_eq!(
            visible_branches(Only(vec![4, 6]), false, Some(vec![4, 5])),
            Only(vec![4])
        );
        // Running every location skips Team, never the role.
        assert_eq!(
            visible_branches(Only(vec![6]), true, Some(vec![4])),
            Only(vec![6])
        );
        assert_eq!(visible_branches(Only(vec![]), false, None), Only(vec![]));
        assert_eq!(visible_branches(All, false, Some(vec![])), Only(vec![]));
    }

    #[test]
    fn branches_combine() {
        assert_eq!(
            Only(vec![5, 4]).union(Only(vec![4, 6])),
            Only(vec![4, 5, 6])
        );
        assert_eq!(Only(vec![]).union(All), All);
        assert!(All.covers(9));
        assert!(!Only(vec![]).covers(9));
        assert!(Only(vec![9]).covers(9));
    }
}
