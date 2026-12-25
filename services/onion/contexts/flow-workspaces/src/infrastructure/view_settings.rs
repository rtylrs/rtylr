use super::Store;
use crate::domain::Caller;

impl Store {
    pub async fn view_settings(
        &self,
        c: Caller,
        project: i64,
        view: &str,
    ) -> sqlx::Result<Option<String>> {
        sqlx::query_scalar(
            "SELECT settings_json FROM flow_project_view_settings
             WHERE user_id=? AND business_id=? AND project_id=? AND view=?",
        )
        .bind(c.user)
        .bind(c.business)
        .bind(project)
        .bind(view)
        .fetch_optional(&self.0)
        .await
    }
    pub async fn save_view_settings(
        &self,
        c: Caller,
        project: i64,
        view: &str,
        settings: &str,
    ) -> sqlx::Result<()> {
        sqlx::query(
            "INSERT INTO flow_project_view_settings(user_id,business_id,project_id,view,settings_json)
             VALUES(?,?,?,?,?) ON DUPLICATE KEY UPDATE settings_json=VALUES(settings_json)",
        )
        .bind(c.user)
        .bind(c.business)
        .bind(project)
        .bind(view)
        .bind(settings)
        .execute(&self.0)
        .await?;
        Ok(())
    }
}
