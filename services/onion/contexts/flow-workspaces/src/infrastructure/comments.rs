use super::Store;
use crate::domain::Caller;
use sqlx::Row;
use voxie_contracts::contracts::flow::task::v2::types::TaskComment;
impl Store {
    pub async fn task_comments(&self, b: i64, id: i64) -> sqlx::Result<Vec<TaskComment>> {
        sqlx::query("SELECT a.id,a.user_id,a.content,a.is_edited,
          COALESCE(DATE_FORMAT(a.created_at,'%Y-%m-%dT%H:%i:%sZ'),'0001-01-01T00:00:00Z'),
          COALESCE(DATE_FORMAT(a.updated_at,'%Y-%m-%dT%H:%i:%sZ'),'0001-01-01T00:00:00Z')
          FROM flow_task_comments a JOIN flow_tasks t ON t.id=a.task_id WHERE a.task_id=? AND t.business_id=? ORDER BY a.created_at,a.id LIMIT 500")
          .bind(id).bind(b).try_map(|r:sqlx::mysql::MySqlRow|Ok(TaskComment{id:r.try_get(0)?,task_id:id,user_id:r.try_get(1)?,content:r.try_get(2)?,is_edited:r.try_get::<Option<bool>,_>(3)?.unwrap_or(false),created_at:r.try_get(4)?,updated_at:r.try_get(5)?,..Default::default()})).fetch_all(&self.0).await
    }
    pub async fn add_comment(&self, c: Caller, task: i64, text: &str) -> sqlx::Result<i64> {
        let id =
            sqlx::query("INSERT INTO flow_task_comments(task_id,user_id,content) VALUES(?,?,?)")
                .bind(task)
                .bind(c.user)
                .bind(text)
                .execute(&self.0)
                .await?
                .last_insert_id();
        if let Err(e)=sqlx::query("INSERT INTO flow_task_activity(task_id,user_id,action,new_value) VALUES(?,?,'comment_added',?)").bind(task).bind(c.user).bind(text).execute(&self.0).await{eprintln!("Flow comment history failed: {e}")}
        Ok(id as i64)
    }
    pub async fn mentioned_users(&self, b: i64, names: &[String]) -> sqlx::Result<Vec<i64>> {
        if names.is_empty() {
            return Ok(vec![]);
        }
        let mut q = sqlx::QueryBuilder::new("SELECT u.id FROM users u JOIN businesses b ON b.id=");
        q.push_bind(b)
            .push(" AND b.is_active WHERE u.username IN (");
        let mut list = q.separated(",");
        for name in names {
            list.push_bind(name);
        }
        q.push(") AND (b.owner_id=u.id OR EXISTS(SELECT 1 FROM authorization_business_members m WHERE m.business_id=b.id AND m.user_id=u.id AND m.status='active'))");
        q.build_query_scalar().fetch_all(&self.0).await
    }
    pub async fn project_names(&self, b: i64, p: i64) -> sqlx::Result<Vec<(i64, String)>> {
        sqlx::query_as("SELECT m.user_id,COALESCE(u.full_name,'') FROM flow_project_members m JOIN flow_projects p ON p.id=m.project_id LEFT JOIN users u ON u.id=m.user_id WHERE p.id=? AND p.business_id=? ORDER BY m.joined_at LIMIT 500").bind(p).bind(b).fetch_all(&self.0).await
    }
    pub async fn keyword_watchers(&self, b: i64) -> sqlx::Result<Vec<(i64, String)>> {
        sqlx::query_as("SELECT user_id,keyword FROM hub_notification_keywords WHERE business_id=? ORDER BY user_id,keyword LIMIT 20000").bind(b).fetch_all(&self.0).await
    }
    pub async fn muted_members(&self, b: i64, p: i64) -> sqlx::Result<Vec<i64>> {
        sqlx::query_scalar("SELECT user_id FROM hub_notification_levels WHERE business_id=? AND app='flow' AND scope_type='project' AND scope_id=? AND level='mute' ORDER BY user_id LIMIT 5000").bind(b).bind(p).fetch_all(&self.0).await
    }
    pub async fn auto_follow(&self, b: i64, task: i64, users: &[i64], reason: &str) {
        let follows: Vec<_> = users.iter().map(|user| (task, *user)).collect();
        self.follow(b, &follows, reason).await
    }
    /// Makes each user follow the task beside them, unless they already chose.
    pub async fn follow(&self, b: i64, follows: &[(i64, i64)], reason: &str) {
        // MySQL takes 65,535 values in one statement.
        for follows in follows.chunks(10_000) {
            let mut q = sqlx::QueryBuilder::new("INSERT INTO hub_notification_follows(business_id,app,subject_type,subject_id,user_id,following,reason) ");
            q.push_values(follows, |mut row, (task, user)| {
                row.push_bind(b)
                    .push("'flow','task'")
                    .push_bind(task)
                    .push_bind(user)
                    .push("TRUE")
                    .push_bind(reason);
            });
            q.push(" ON DUPLICATE KEY UPDATE user_id=hub_notification_follows.user_id");
            if let Err(e) = q.build().execute(&self.0).await {
                eprintln!("Flow follow failed: {e}")
            }
        }
    }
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
