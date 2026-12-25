use onion_platform::auth::{has_scoped_app_permission, AuthUser};
use onion_platform::authorization::{APP_FINANCE, APP_POS};

use super::SettingsError;

pub const MAX_REVIEWERS: usize = 20;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reviewer {
    pub user_id: i64,
    pub name: String,
}

/// Whether someone may review what happened at `location`, or at any location
/// when none is given. Finance approval is not limited to locations.
pub fn can_review(user: &AuthUser, location: Option<i64>) -> bool {
    const CASH: &str = "pos:cash:approve";
    user.is_business_admin()
        || user.has_app_permission(APP_FINANCE, "finance:expenses:approve")
        || match location {
            Some(id) => {
                has_scoped_app_permission(user, APP_POS, CASH, "pos_location", &id.to_string())
            }
            None => user.has_app_permission(APP_POS, CASH),
        }
}

/// The ids once each, when every one is an approver and there are not too many.
pub fn clean_reviewers(
    mut ids: Vec<i64>,
    approvers: &[Reviewer],
) -> Result<Vec<i64>, SettingsError> {
    ids.sort_unstable();
    ids.dedup();
    let known = |id: &i64| approvers.iter().any(|person| person.user_id == *id);
    if ids.len() > MAX_REVIEWERS || !ids.iter().all(known) {
        return Err(SettingsError::InvalidReviewers);
    }
    Ok(ids)
}
