use super::Store;
use crate::domain::Caller;
use sqlx::Row;
use voxie_contracts::contracts::flow::task::v2::types::{Attachment, CreateAttachmentRequest};
impl Store {
    pub async fn add_attachment(&self, c: Caller, f: CreateAttachmentRequest) -> sqlx::Result<i64> {
        Ok(sqlx::query("INSERT INTO flow_task_attachments(task_id,owner_id,business_id,name,url,size,uploaded_by) VALUES(?,?,?,?,?,?,?)")
            .bind(f.task_id).bind(c.user).bind(c.business).bind(f.name).bind(f.url).bind(f.size).bind(c.user).execute(&self.0).await?.last_insert_id() as i64)
    }
    pub async fn attachments(&self, task: i64) -> sqlx::Result<Vec<Attachment>> {
        sqlx::query("SELECT id,name,url,size,uploaded_by,COALESCE(DATE_FORMAT(created_at,'%Y-%m-%dT%H:%i:%sZ'),'0001-01-01T00:00:00Z') FROM flow_task_attachments WHERE task_id=? ORDER BY created_at DESC,id DESC LIMIT 500")
            .bind(task).try_map(|r:sqlx::mysql::MySqlRow|Ok(Attachment{id:r.try_get(0)?,task_id:task,name:r.try_get(1)?,url:r.try_get(2)?,size:r.try_get::<Option<i64>,_>(3)?.unwrap_or_default(),uploaded_by:r.try_get(4)?,created_at:r.try_get(5)?})).fetch_all(&self.0).await
    }
    pub async fn remove_attachment(&self, c: Caller, id: i64) -> sqlx::Result<bool> {
        let Some((task, uploader)) = sqlx::query_as::<_, (i64, i64)>(
            "SELECT task_id,uploaded_by FROM flow_task_attachments WHERE id=? AND business_id=?",
        )
        .bind(id)
        .bind(c.business)
        .fetch_optional(&self.0)
        .await?
        else {
            return Ok(false);
        };
        if !self.task_writer(c, task, c.user != uploader).await? {
            return Ok(false);
        }
        sqlx::query("DELETE FROM flow_task_attachments WHERE id=? AND business_id=? AND task_id=?")
            .bind(id)
            .bind(c.business)
            .bind(task)
            .execute(&self.0)
            .await?;
        Ok(true)
    }
}
