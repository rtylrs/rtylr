#[derive(Debug)]
pub enum Error {
    Denied,
    NotConfigured,
    NotConnected,
    InvalidState,
    InstallationNotFound,
    InstallationStale,
    InstallationClaimed,
    AlreadyConnected,
    RepositoryNotAllowed,
    TooManyRepositories,
    LinkNotConfigured,
    AuthorizationFailed,
    AccountLinkedElsewhere,
    Unavailable,
    NotLinked,
    Storage,
}

impl From<sqlx::Error> for Error {
    fn from(e: sqlx::Error) -> Self {
        eprintln!("Flow GitHub storage error: {e}");
        Self::Storage
    }
}

pub const MAX_PROJECT_REPOSITORIES: usize = 100;
pub const PREVIEWS_FLAG: &str = "app.flow.previews";
pub const RELEASES_FLAG: &str = "app.flow.releases";
pub const STATUS_ACTIVE: &str = "active";
pub const STATUS_SUSPENDED: &str = "suspended";
pub const STATUS_REMOVED: &str = "removed";
pub const STATUS_UNKNOWN: &str = "unknown";

pub struct Installation {
    pub business_id: i64,
    pub installation_id: i64,
    pub account_login: String,
    pub account_type: String,
    pub installed_by: i64,
    pub suspended: bool,
    pub last_webhook_at: Option<String>,
    pub last_webhook_event: String,
    pub created_at: String,
}

pub struct ProjectRepository {
    pub repository_id: i64,
    pub full_name: String,
    pub private: bool,
    pub created_at: String,
}

pub struct UserLink {
    pub business_id: i64,
    pub user_id: i64,
    pub github_user_id: i64,
    pub login: String,
    pub avatar_url: String,
    pub created_at: String,
}

pub struct Connection {
    pub configured: bool,
    pub connected: bool,
    pub account_login: String,
    pub account_type: String,
    pub status: String,
    pub connected_at: String,
    pub last_webhook_at: String,
    pub last_webhook_event: String,
    pub linking_enabled: bool,
}

pub struct Check {
    pub name: String,
    pub status: String,
    pub conclusion: String,
    pub details_url: String,
    pub updated_at: String,
}

pub struct Preview {
    pub environment: String,
    pub url: String,
    pub log_url: String,
    pub state: String,
    pub source: String,
    pub updated_at: String,
}

pub struct TaskPullRequest {
    pub url: String,
    pub reference: String,
    pub title: String,
    pub state: String,
    pub known: bool,
    pub checks_state: String,
    pub checks: Vec<Check>,
    pub previews: Vec<Preview>,
}

pub fn checks_state(checks: &[Check]) -> &'static str {
    if checks.is_empty() {
        return "none";
    }
    let mut running = false;
    for check in checks {
        if check.status == "completed"
            && matches!(
                check.conclusion.as_str(),
                "failure" | "cancelled" | "timed_out" | "action_required" | "startup_failure"
            )
        {
            return "failing";
        }
        if check.status != "completed" {
            running = true;
        }
    }
    if running {
        "running"
    } else {
        "passing"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(status: &str, conclusion: &str) -> Check {
        Check {
            name: "ci".into(),
            status: status.into(),
            conclusion: conclusion.into(),
            details_url: String::new(),
            updated_at: String::new(),
        }
    }

    #[test]
    fn checks_roll_up_worst_state_first() {
        assert_eq!(checks_state(&[]), "none");
        assert_eq!(checks_state(&[check("queued", "")]), "running");
        assert_eq!(checks_state(&[check("completed", "success")]), "passing");
        assert_eq!(checks_state(&[check("completed", "skipped")]), "passing");
        assert_eq!(
            checks_state(&[check("completed", "success"), check("completed", "failure")]),
            "failing"
        );
        assert_eq!(
            checks_state(&[check("in_progress", ""), check("completed", "cancelled")]),
            "failing"
        );
    }
}
