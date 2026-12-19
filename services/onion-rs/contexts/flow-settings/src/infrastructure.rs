use async_trait::async_trait;
use sqlx::mysql::MySqlPool;
use sqlx::Row;

use crate::application::SettingsRepository;
use crate::domain::UserSettings;

#[derive(Clone)]
pub struct SqlxSettingsRepository {
    pool: MySqlPool,
}

impl SqlxSettingsRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl SettingsRepository for SqlxSettingsRepository {
    async fn get_user_settings(&self, user_id: i64) -> Result<UserSettings, String> {
        let mut settings = UserSettings::defaults_for(user_id);
        let row = sqlx::query(
            "SELECT task_assigned, task_comments, mentions, status_changes, weekly_digest, \
                    email_notifications, sidebar_preferences_json \
             FROM flow_user_settings WHERE user_id = ?",
        )
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        let Some(row) = row else {
            return Ok(settings);
        };
        settings.task_assigned = row
            .try_get::<Option<bool>, _>(0)
            .map_err(|e| e.to_string())?
            .unwrap_or(false);
        settings.task_comments = row
            .try_get::<Option<bool>, _>(1)
            .map_err(|e| e.to_string())?
            .unwrap_or(false);
        settings.mentions = row
            .try_get::<Option<bool>, _>(2)
            .map_err(|e| e.to_string())?
            .unwrap_or(false);
        settings.status_changes = row
            .try_get::<Option<bool>, _>(3)
            .map_err(|e| e.to_string())?
            .unwrap_or(false);
        settings.weekly_digest = row
            .try_get::<Option<bool>, _>(4)
            .map_err(|e| e.to_string())?
            .unwrap_or(false);
        settings.email_notifications = row
            .try_get::<Option<bool>, _>(5)
            .map_err(|e| e.to_string())?
            .unwrap_or(false);
        settings.sidebar_preferences_json = row
            .try_get::<Option<String>, _>(6)
            .map_err(|e| e.to_string())?
            .unwrap_or_default();
        Ok(settings)
    }

    async fn upsert_user_settings(&self, settings: &UserSettings) -> Result<(), String> {
        let sidebar = if settings.sidebar_preferences_json.is_empty() {
            None
        } else {
            Some(settings.sidebar_preferences_json.as_str())
        };
        sqlx::query(
            "INSERT INTO flow_user_settings \
               (user_id, task_assigned, task_comments, mentions, status_changes, weekly_digest, \
                email_notifications, sidebar_preferences_json) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?) \
             ON DUPLICATE KEY UPDATE \
               task_assigned = VALUES(task_assigned), \
               task_comments = VALUES(task_comments), \
               mentions = VALUES(mentions), \
               status_changes = VALUES(status_changes), \
               weekly_digest = VALUES(weekly_digest), \
               email_notifications = VALUES(email_notifications), \
               sidebar_preferences_json = VALUES(sidebar_preferences_json)",
        )
        .bind(settings.user_id)
        .bind(settings.task_assigned)
        .bind(settings.task_comments)
        .bind(settings.mentions)
        .bind(settings.status_changes)
        .bind(settings.weekly_digest)
        .bind(settings.email_notifications)
        .bind(sidebar)
        .execute(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(())
    }
}
