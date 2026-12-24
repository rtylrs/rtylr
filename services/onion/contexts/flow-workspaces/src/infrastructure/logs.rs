use super::Store;
use crate::domain::Caller;
use sqlx::Row;
use voxie_contracts::contracts::flow::task::v2::types::TimeLog;
impl Store {
    pub async fn task_member(&self, c: Caller, id: i64) -> sqlx::Result<bool> {
        Ok(sqlx::query("SELECT t.id FROM flow_tasks t
            LEFT JOIN flow_projects p ON p.id=t.project_id
            LEFT JOIN flow_workspaces w ON w.id=IF(t.project_id=0,t.workspace_id,p.workspace_id)
            LEFT JOIN flow_project_members pm ON pm.project_id=p.id AND pm.user_id=?
            LEFT JOIN flow_workspace_members wm ON wm.workspace_id=w.id AND wm.user_id=?
            WHERE t.id=? AND t.business_id IN (0,?) AND
            IF(t.project_id=0,IF(t.workspace_id=0,t.owner_id=?,w.owner_id=? OR wm.user_id IS NOT NULL),
               p.owner_id=? OR pm.user_id IS NOT NULL OR wm.user_id IS NOT NULL OR (t.assignee_id=? AND p.system_key=? AND p.business_id=?))")
            .bind(c.user).bind(c.user).bind(id).bind(c.business).bind(c.user).bind(c.user).bind(c.user).bind(c.user).bind(onion_follow_ups::PROJECT_KEY).bind(c.business).fetch_optional(&self.0).await?.is_some()&&self.task_visible(c,id).await)
    }
    pub async fn task_writer(&self, c: Caller, id: i64, admin: bool) -> sqlx::Result<bool> {
        let Some((p,w,owner,b,follow_up))=sqlx::query_as::<_,(i64,i64,i64,i64,bool)>("SELECT t.project_id,t.workspace_id,t.owner_id,CAST(IF(t.business_id=0,COALESCE(w.business_id,0),t.business_id) AS SIGNED),COALESCE(t.assignee_id=? AND p.system_key=? AND p.business_id=?,FALSE) FROM flow_tasks t LEFT JOIN flow_workspaces w ON w.id=t.workspace_id LEFT JOIN flow_projects p ON p.id=t.project_id WHERE t.id=? AND t.business_id IN (0,?)").bind(c.user).bind(onion_follow_ups::PROJECT_KEY).bind(c.business).bind(id).bind(c.business).fetch_optional(&self.0).await? else{return Ok(false)};
        if p != 0 {
            return Ok((follow_up && !admin) || self.project_writer(c, p, admin).await?);
        }
        if b != c.business && !(b == 0 && owner == c.user) {
            return Ok(false);
        }
        if c.admin || w == 0 {
            return Ok(c.admin || owner == c.user);
        }
        Ok(self
            .workspace_role(c.business, c.user, w)
            .await?
            .is_some_and(|r| r == "admin" || (!admin && r == "member")))
    }
    pub async fn time_logs(&self, id: i64) -> sqlx::Result<Vec<TimeLog>> {
        sqlx::query("SELECT id,user_id,duration_minutes,COALESCE(description,''),COALESCE(DATE_FORMAT(logged_at,'%Y-%m-%dT%H:%i:%sZ'),'0001-01-01T00:00:00Z'),COALESCE(DATE_FORMAT(created_at,'%Y-%m-%dT%H:%i:%sZ'),'0001-01-01T00:00:00Z') FROM flow_time_logs WHERE task_id=? ORDER BY logged_at DESC,id DESC LIMIT 500")
            .bind(id).try_map(|r:sqlx::mysql::MySqlRow|Ok(TimeLog{id:r.try_get(0)?,task_id:id,user_id:r.try_get(1)?,actor_name:String::new(),actor_initials:String::new(),duration_minutes:r.try_get::<i32,_>(2)?.into(),description:r.try_get(3)?,logged_at:r.try_get(4)?,created_at:r.try_get(5)?})).fetch_all(&self.0).await
    }
    pub async fn add_log(
        &self,
        c: Caller,
        task: i64,
        minutes: i64,
        text: &str,
    ) -> sqlx::Result<i64> {
        let id=sqlx::query("INSERT INTO flow_time_logs(owner_id,business_id,task_id,user_id,duration_minutes,description) VALUES(?,?,?,?,?,NULLIF(?,''))").bind(c.user).bind(c.business).bind(task).bind(c.user).bind(minutes as i32).bind(text).execute(&self.0).await?.last_insert_id();
        if let Err(e) = self.recalculate(c, task).await {
            eprintln!("Flow time log recalculation failed: {e}")
        }
        Ok(id as i64)
    }
    pub async fn remove_log(&self, c: Caller, id: i64) -> sqlx::Result<bool> {
        let Some(task) = sqlx::query_scalar(
            "SELECT task_id FROM flow_time_logs WHERE id=? AND business_id=? AND user_id=?",
        )
        .bind(id)
        .bind(c.business)
        .bind(c.user)
        .fetch_optional(&self.0)
        .await?
        else {
            return Ok(false);
        };
        if !self.task_writer(c, task, true).await? {
            return Ok(false);
        }
        if sqlx::query(
            "DELETE FROM flow_time_logs WHERE id=? AND user_id=? AND business_id=? AND task_id=?",
        )
        .bind(id)
        .bind(c.user)
        .bind(c.business)
        .bind(task)
        .execute(&self.0)
        .await?
        .rows_affected()
            == 0
        {
            return Ok(false);
        }
        if let Err(e) = self.recalculate(c, task).await {
            eprintln!("Flow time log recalculation failed: {e}")
        }
        Ok(true)
    }
}
