#[derive(Debug, Clone, Default)]
pub struct UserSettings {
    pub user_id: i64,
    pub task_assigned: bool,
    pub task_comments: bool,
    pub mentions: bool,
    pub status_changes: bool,
    pub weekly_digest: bool,
    pub email_notifications: bool,
    pub sidebar_preferences_json: String,
}

impl UserSettings {
    pub fn defaults_for(user_id: i64) -> Self {
        Self {
            user_id,
            task_assigned: true,
            task_comments: true,
            mentions: true,
            status_changes: false,
            weekly_digest: true,
            email_notifications: false,
            sidebar_preferences_json: String::new(),
        }
    }
}
