use super::Store;
use crate::domain::{links::label, Caller};
use sqlx::Row;
use voxie_contracts::contracts::flow::task::v2::types::TaskLink;
impl Store {
    pub async fn links(
        &self,
        b: i64,
        task: Option<i64>,
        id: Option<i64>,
        url: Option<&str>,
    ) -> sqlx::Result<Vec<TaskLink>> {
        sqlx::query("SELECT id,task_id,url,kind,title,ref,state,added_by,DATE_FORMAT(created_at,'%Y-%m-%dT%H:%i:%sZ') FROM flow_task_links WHERE business_id=? AND (? IS NULL OR task_id=?) AND (? IS NULL OR id=?) AND (? IS NULL OR url=?) ORDER BY created_at DESC,id DESC LIMIT 200")
            .bind(b).bind(task).bind(task).bind(id).bind(id).bind(url).bind(url).try_map(|r:sqlx::mysql::MySqlRow|Ok(TaskLink{id:r.try_get(0)?,task_id:r.try_get(1)?,url:r.try_get(2)?,kind:r.try_get(3)?,title:r.try_get(4)?,r#ref:r.try_get(5)?,state:r.try_get(6)?,added_by:r.try_get(7)?,created_at:r.try_get(8)?})).fetch_all(&self.0).await
    }
    pub async fn add_link(&self, c: Caller, l: TaskLink) -> sqlx::Result<Option<TaskLink>> {
        let res=sqlx::query("INSERT INTO flow_task_links(task_id,business_id,url,kind,title,ref,state,added_by) SELECT id,business_id,?,?,?,?,?,? FROM flow_tasks WHERE id=? AND business_id=?")
            .bind(&l.url).bind(&l.kind).bind(&l.title).bind(&l.r#ref).bind(&l.state).bind(c.user).bind(l.task_id).bind(c.business).execute(&self.0).await?;
        if res.rows_affected() == 0 {
            return Ok(None);
        }
        self.link_history(c, &l, true).await;
        Ok(self
            .links(c.business, None, Some(res.last_insert_id() as i64), None)
            .await?
            .pop())
    }
    pub async fn delete_link(&self, c: Caller, l: &TaskLink) -> sqlx::Result<()> {
        sqlx::query("DELETE FROM flow_task_links WHERE id=? AND business_id=?")
            .bind(l.id)
            .bind(c.business)
            .execute(&self.0)
            .await?;
        self.link_history(c, l, false).await;
        Ok(())
    }
    async fn link_history(&self, c: Caller, l: &TaskLink, added: bool) {
        let (action, from, to) = if added {
            ("link_added", "", label(l))
        } else {
            ("link_removed", label(l), "")
        };
        if let Err(e)=sqlx::query("INSERT INTO flow_task_activity(task_id,user_id,action,old_value,new_value) VALUES(?,?,?,NULLIF(?,''),NULLIF(?,''))").bind(l.task_id).bind(c.user).bind(action).bind(from).bind(to).execute(&self.0).await{eprintln!("Flow link activity failed: {e}")}
    }
}
