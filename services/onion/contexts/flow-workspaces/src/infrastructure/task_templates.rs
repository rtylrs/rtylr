use super::Store;
use crate::domain::Caller;
use sqlx::Row;
use voxie_contracts::contracts::flow::task::v2::types::TaskTemplate;
impl Store {
    pub async fn task_templates(&self, b: i64, p: i64) -> sqlx::Result<Vec<TaskTemplate>> {
        sqlx::query("SELECT id,task_type,body,DATE_FORMAT(updated_at,'%Y-%m-%dT%H:%i:%sZ') FROM flow_task_templates WHERE business_id=? AND project_id=? ORDER BY task_type")
            .bind(b).bind(p).try_map(|r:sqlx::mysql::MySqlRow|Ok(TaskTemplate{id:r.try_get(0)?,project_id:p,task_type:r.try_get(1)?,body:r.try_get(2)?,updated_at:r.try_get(3)?})).fetch_all(&self.0).await
    }
    pub async fn save_task_template(
        &self,
        c: Caller,
        p: i64,
        kind: &str,
        body: &str,
    ) -> sqlx::Result<Option<TaskTemplate>> {
        if body.trim().is_empty() {
            sqlx::query("DELETE FROM flow_task_templates WHERE business_id=? AND project_id=? AND task_type=?").bind(c.business).bind(p).bind(kind).execute(&self.0).await?;
            return Ok(None);
        }
        sqlx::query("INSERT INTO flow_task_templates(business_id,project_id,task_type,body,updated_by) VALUES(?,?,?,?,?) ON DUPLICATE KEY UPDATE body=IF(business_id=VALUES(business_id),VALUES(body),body),updated_by=IF(business_id=VALUES(business_id),VALUES(updated_by),updated_by)")
            .bind(c.business).bind(p).bind(kind).bind(body).bind(c.user).execute(&self.0).await?;
        Ok(self
            .task_templates(c.business, p)
            .await?
            .into_iter()
            .find(|t| t.task_type == kind))
    }
}
