use super::Store;
use crate::domain::{statuses::TaskNotice, Caller};
use sqlx::{types::Json, Row};
use voxie_contracts::contracts::flow::task::v2::types::TaskActivity;
impl Store {
    pub async fn task_history(&self, b: i64, id: i64) -> sqlx::Result<Vec<TaskActivity>> {
        sqlx::query("SELECT a.id,a.user_id,a.action,COALESCE(a.old_value,''),COALESCE(a.new_value,''),COALESCE(DATE_FORMAT(a.created_at,'%Y-%m-%dT%H:%i:%sZ'),'0001-01-01T00:00:00Z')
        FROM flow_task_activity a JOIN flow_tasks t ON t.id=a.task_id WHERE a.task_id=? AND t.business_id IN (0,?) ORDER BY a.created_at DESC,a.id DESC LIMIT 100")
            .bind(id).bind(b).try_map(|r:sqlx::mysql::MySqlRow|Ok(TaskActivity{id:r.try_get(0)?,task_id:id,user_id:r.try_get(1)?,action:r.try_get(2)?,old_value:r.try_get(3)?,new_value:r.try_get(4)?,created_at:r.try_get(5)?,..Default::default()})).fetch_all(&self.0).await
    }
    pub async fn task_notice(&self, b: i64, id: i64) -> sqlx::Result<TaskNotice> {
        sqlx::query("SELECT t.id,t.project_id,COALESCE(t.assignee_id,0),t.reporter_id,t.title,COALESCE(p.name,''),COALESCE(p.color,'') FROM flow_tasks t LEFT JOIN flow_projects p ON p.id=t.project_id AND p.business_id=t.business_id WHERE t.business_id=? AND t.id=?")
            .bind(b).bind(id).try_map(|r:sqlx::mysql::MySqlRow|Ok(TaskNotice{id:r.try_get(0)?,project:r.try_get(1)?,assignee:r.try_get(2)?,reporter:r.try_get(3)?,title:r.try_get(4)?,context:r.try_get(5)?,color:r.try_get(6)?})).fetch_one(&self.0).await
    }
    pub async fn unblocked_ids(&self, b: i64, blockers: Vec<i64>) -> sqlx::Result<Vec<i64>> {
        sqlx::query_scalar("SELECT DISTINCT t.id FROM flow_task_dependencies d
            JOIN flow_tasks t ON t.id=d.task_id AND t.business_id=d.business_id
            LEFT JOIN flow_statuses s ON s.id=t.status_id
            WHERE d.business_id=? AND d.link_type='blocks' AND d.depends_on_task_id IN (SELECT id FROM JSON_TABLE(?,'$[*]' COLUMNS(id BIGINT PATH '$')) j)
            AND COALESCE(s.bucket,t.status,'todo') NOT IN ('done','cancelled')
            AND NOT EXISTS(SELECT 1 FROM flow_task_dependencies x JOIN flow_tasks other ON other.id=x.depends_on_task_id AND other.business_id=x.business_id
            LEFT JOIN flow_statuses os ON os.id=other.status_id WHERE x.task_id=t.id AND x.business_id=t.business_id AND x.link_type='blocks' AND COALESCE(os.bucket,other.status,'todo') NOT IN ('done','cancelled')) ORDER BY t.id")
            .bind(b).bind(Json(blockers)).fetch_all(&self.0).await
    }
    pub async fn group_members(
        &self,
        b: i64,
    ) -> sqlx::Result<std::collections::BTreeMap<String, Vec<i64>>> {
        let rows=sqlx::query_as::<_,(String,i64)>("SELECT g.name,m.user_id FROM user_groups g JOIN user_group_members m ON m.group_id=g.id AND m.business_id=g.business_id WHERE g.business_id=? ORDER BY g.id,m.user_id LIMIT 20000").bind(b).fetch_all(&self.0).await?;
        let mut groups = std::collections::BTreeMap::<String, Vec<i64>>::new();
        for (name, id) in rows {
            if !name.trim().is_empty() {
                groups.entry(name.trim().into()).or_default().push(id)
            }
        }
        Ok(groups)
    }
    pub async fn follow_task(&self, c: Caller, id: i64, following: bool) -> sqlx::Result<()> {
        sqlx::query("INSERT INTO hub_notification_follows(business_id,app,subject_type,subject_id,user_id,following,reason) VALUES(?,'flow','task',?,?,?,'manual') ON DUPLICATE KEY UPDATE following=VALUES(following),reason='manual'")
            .bind(c.business).bind(id).bind(c.user).bind(following).execute(&self.0).await?;
        Ok(())
    }
    pub async fn task_followers(
        &self,
        b: i64,
        t: &TaskNotice,
        delivery: bool,
    ) -> sqlx::Result<Vec<i64>> {
        sqlx::query_scalar("WITH follows AS (SELECT user_id,following FROM hub_notification_follows WHERE business_id=? AND app='flow' AND subject_type='task' AND subject_id=? ORDER BY user_id LIMIT 2000),
            levels AS (SELECT user_id,level FROM hub_notification_levels WHERE business_id=? AND app='flow' AND scope_type='project' AND scope_id=? ORDER BY user_id LIMIT 5000),
            candidates AS (SELECT CAST(? AS SIGNED) user_id UNION SELECT CAST(? AS SIGNED) UNION SELECT user_id FROM follows WHERE following UNION SELECT user_id FROM levels WHERE level='all')
            SELECT c.user_id FROM candidates c LEFT JOIN follows f ON f.user_id=c.user_id LEFT JOIN levels l ON l.user_id=c.user_id WHERE c.user_id>0 AND COALESCE(f.following,TRUE) AND (NOT ? OR COALESCE(l.level,'') NOT IN ('mute','mentions')) ORDER BY c.user_id")
            .bind(b).bind(t.id).bind(b).bind(t.project).bind(t.assignee).bind(t.reporter).bind(delivery).fetch_all(&self.0).await
    }
    pub async fn visible_tasks(
        &self,
        c: Caller,
        ids: &[i64],
    ) -> sqlx::Result<std::collections::HashSet<i64>> {
        let mut db = self.0.acquire().await?;
        super::days::visible_tasks(&mut db, c, ids).await
    }
    pub async fn task_visible(&self, c: Caller, id: i64) -> bool {
        let Ok(mut db) = self.0.acquire().await else {
            return false;
        };
        super::days::readable(&mut db, c, 0, Some(id))
            .await
            .unwrap_or(false)
    }
}
