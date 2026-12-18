use super::Store;
use crate::domain::Caller;
use sqlx::Row;
use voxie_contracts::contracts::flow::task::v2::types::TaskComment;
impl Store {
    pub async fn change_comment(
        &self,
        c: Caller,
        id: i64,
        content: Option<&str>,
    ) -> sqlx::Result<bool> {
        let Some(task) =
            sqlx::query_scalar("SELECT task_id FROM flow_task_comments WHERE id=? AND user_id=?")
                .bind(id)
                .bind(c.user)
                .fetch_optional(&self.0)
                .await?
        else {
            return Ok(false);
        };
        if !self.task_writer(c, task, content.is_none()).await? {
            return Ok(false);
        }
        let query=match content{
            Some(text)=>sqlx::query("UPDATE flow_task_comments SET content=?,is_edited=TRUE WHERE (NOT COALESCE(is_edited,FALSE) OR BINARY content<>BINARY ?) AND id=? AND user_id=? AND task_id=?").bind(text).bind(text),
            None=>sqlx::query("DELETE FROM flow_task_comments WHERE id=? AND user_id=? AND task_id=?")
        };
        Ok(query
            .bind(id)
            .bind(c.user)
            .bind(task)
            .execute(&self.0)
            .await?
            .rows_affected()
            > 0)
    }
    pub async fn comment(&self, c: Caller, id: i64) -> sqlx::Result<TaskComment> {
        sqlx::query("SELECT a.task_id,a.content,a.is_edited,
          COALESCE(DATE_FORMAT(a.created_at,'%Y-%m-%dT%H:%i:%sZ'),'0001-01-01T00:00:00Z'),
          COALESCE(DATE_FORMAT(a.updated_at,'%Y-%m-%dT%H:%i:%sZ'),'0001-01-01T00:00:00Z')
          FROM flow_task_comments a JOIN flow_tasks t ON t.id=a.task_id WHERE a.id=? AND a.user_id=? AND t.business_id IN (0,?)")
          .bind(id).bind(c.user).bind(c.business).try_map(|r:sqlx::mysql::MySqlRow|Ok(TaskComment{id,task_id:r.try_get(0)?,user_id:c.user,content:r.try_get(1)?,is_edited:r.try_get::<Option<bool>,_>(2)?.unwrap_or(false),created_at:r.try_get(3)?,updated_at:r.try_get(4)?,..Default::default()})).fetch_one(&self.0).await
    }
}
