use super::{list, project_admin, Caller, Error, Status, Store};
use crate::domain::statuses::shown;
use onion_platform::database::begin_read_committed;
use sqlx::Row;
fn closed(bucket: &str) -> bool {
    matches!(bucket, "done" | "cancelled")
}
impl Store {
    pub async fn delete_status(
        &self,
        c: Caller,
        id: i64,
        target: i64,
    ) -> Result<(Status, u64, Vec<i64>), Error> {
        self.remove_status(c, id, target, None).await
    }
    pub async fn delete_column(&self, c: Caller, id: i64) -> Result<i64, Error> {
        let p = self.column_project(c, id).await?;
        self.remove_status(c, id, 0, Some(p)).await?;
        Ok(p)
    }
    async fn remove_status(
        &self,
        c: Caller,
        id: i64,
        target: i64,
        column_project: Option<i64>,
    ) -> Result<(Status, u64, Vec<i64>), Error> {
        let b = c.business;
        let mut tx = begin_read_committed(&self.0).await?;
        let project =
            sqlx::query_scalar("SELECT project_id FROM flow_statuses WHERE business_id=? AND id=?")
                .bind(b)
                .bind(id)
                .fetch_optional(&mut *tx)
                .await?
                .ok_or(Error::Missing)?;
        if let Some(p) = column_project {
            if p != project {
                return Err(Error::Denied);
            }
        } else {
            project_admin(&mut tx, c, project).await?;
        }
        let mut rows = list(&mut tx, b, project).await?;
        let pos = rows.iter().position(|s| s.id == id).ok_or(Error::Missing)?;
        let source = rows.remove(pos);
        if source.bucket == "done" && !rows.iter().any(|s| s.bucket == "done") {
            return Err(Error::Conflict("A project needs at least one done status"));
        }
        let dest = if target == 0 {
            None
        } else {
            Some(rows.iter().find(|s| s.id == target).ok_or(Error::Invalid(
                "Move tasks to another status in the same project",
            ))?)
        };
        let tasks = sqlx::query_scalar::<_, i64>(
            "SELECT id FROM flow_tasks WHERE status_id=? AND business_id=? FOR UPDATE",
        )
        .bind(id)
        .bind(b)
        .fetch_all(&mut *tx)
        .await?;
        let mut moved = 0;
        let mut blockers = vec![];
        if !tasks.is_empty() {
            let to = dest.ok_or(Error::Conflict(
                "This status still has tasks. Choose a status to move them to.",
            ))?;
            if !closed(&source.bucket) && closed(&to.bucket) {
                blockers = tasks.clone()
            }
            sqlx::query("INSERT INTO flow_task_activity(task_id,user_id,action,old_value,new_value) SELECT id,?,'status_changed',?,? FROM flow_tasks WHERE status_id=? AND business_id=?").bind(c.user).bind(&source.name).bind(&to.name).bind(id).bind(b).execute(&mut *tx).await?;
            moved=sqlx::query("UPDATE flow_tasks SET status_id=?,section_id=?,status=?,completed_at=IF(?='done',COALESCE(completed_at,NOW()),NULL) WHERE status_id=? AND business_id=?")
                .bind(target).bind(target).bind(&to.legacy_status).bind(&to.legacy_status).bind(id).bind(b).execute(&mut *tx).await?.rows_affected();
        }
        sqlx::query("DELETE FROM flow_statuses WHERE id=? AND business_id=?")
            .bind(id)
            .bind(b)
            .execute(&mut *tx)
            .await?;
        if source.is_default {
            if let Some(next) = dest
                .or_else(|| rows.iter().find(|s| s.bucket == "backlog"))
                .or_else(|| rows.first())
            {
                sqlx::query("UPDATE flow_statuses SET is_default=(id=?) WHERE project_id=? AND business_id=?").bind(next.id).bind(project).bind(b).execute(&mut *tx).await?;
            }
        }
        onion_follow_ups::tasks_changed(&mut tx, b, c.user, &tasks).await?;
        tx.commit().await?;
        Ok((source, moved, blockers))
    }
    pub async fn set_status(
        &self,
        c: Caller,
        id: i64,
        target: i64,
    ) -> Result<(String, bool, bool), Error> {
        self.transition(c, id, target, None, None).await
    }
    pub async fn legacy_status(
        &self,
        c: Caller,
        id: i64,
        status: &str,
    ) -> Result<(String, bool, bool), Error> {
        self.transition(c, id, 0, None, Some(status)).await
    }
    pub async fn move_card(
        &self,
        c: Caller,
        id: i64,
        target: i64,
        order: &[i64],
    ) -> Result<(String, bool, bool), Error> {
        if !self.task_writer(c, id, false).await? {
            return Err(Error::Denied);
        }
        crate::domain::statuses::validate_task_order(id, order)?;
        self.transition(c, id, target, Some(order), None).await
    }
    async fn transition(
        &self,
        c: Caller,
        id: i64,
        target: i64,
        order: Option<&[i64]>,
        legacy: Option<&str>,
    ) -> Result<(String, bool, bool), Error> {
        let b = c.business;
        let mut tx = self.0.begin().await?;
        let project: i64 = if order.is_some() {
            sqlx::query_scalar("SELECT t.project_id FROM flow_tasks t WHERE t.business_id=? AND t.id=? AND (
                EXISTS(SELECT 1 FROM flow_project_members WHERE project_id=t.project_id AND user_id=?)
                OR EXISTS(SELECT 1 FROM flow_projects WHERE id=t.project_id AND ? IN (owner_id,created_by))
                OR EXISTS(SELECT 1 FROM flow_workspaces WHERE id=t.workspace_id AND owner_id=?)
                OR EXISTS(SELECT 1 FROM flow_workspace_members WHERE workspace_id=t.workspace_id AND user_id=?)) FOR UPDATE")
                .bind(b).bind(id).bind(c.user).bind(c.user).bind(c.user).bind(c.user).fetch_optional(&mut *tx).await?.ok_or(Error::Denied)?
        } else {
            Self::lock_editable_task(&mut tx, b, c.user, id, c.admin)
                .await?
                .ok_or(Error::Denied)?
                .try_get(0)?
        };
        let (old,old_id,old_name,bucket)=sqlx::query_as::<_,(String,Option<i64>,String,String)>("SELECT COALESCE(t.status,''),t.status_id,COALESCE(s.name,''),COALESCE(s.bucket,t.status,'todo') FROM flow_tasks t LEFT JOIN flow_statuses s ON s.id=t.status_id WHERE t.id=? AND t.business_id=? FOR UPDATE")
            .bind(id).bind(b).fetch_optional(&mut *tx).await?.ok_or(Error::Missing)?;
        let rows = list(&mut tx, b, project).await?;
        let dest = if target == 0 {
            let desired = legacy.unwrap_or(&old);
            let fallback = match desired {
                "todo" | "backlog" => "backlog",
                "in_progress" | "in_review" => "active",
                other => other,
            };
            rows.iter()
                .find(|s| {
                    (legacy.is_some() || order.is_some())
                        && Some(s.id) == old_id
                        && s.legacy_status == desired
                })
                .or_else(|| rows.iter().find(|s| s.legacy_status == desired))
                .or_else(|| rows.iter().find(|s| s.bucket == fallback))
        } else {
            let Some(status) = rows.iter().find(|s| s.id == target) else {
                if order.is_some() {
                    return Err(Error::Denied);
                }
                return Err(
                    if sqlx::query("SELECT id FROM flow_statuses WHERE business_id=? AND id=?")
                        .bind(b)
                        .bind(target)
                        .fetch_optional(&mut *tx)
                        .await?
                        .is_some()
                    {
                        Error::Denied
                    } else {
                        Error::Missing
                    },
                );
            };
            Some(status)
        };
        let next = dest.map(|v| v.id);
        if let Some(ids) = order {
            if !ids.is_empty() {
                let matched=sqlx::query("UPDATE flow_tasks t JOIN JSON_TABLE(?,'$[*]' COLUMNS(pos FOR ORDINALITY,task BIGINT PATH '$')) j ON j.task=t.id SET t.sort_order=j.pos,t.updated_at=t.updated_at WHERE t.project_id=? AND t.business_id=?")
                    .bind(sqlx::types::Json(ids)).bind(project).bind(b).execute(&mut *tx).await?;
                if matched.rows_affected() != ids.len() as u64 {
                    return Err(Error::Invalid(
                        "ordered_task_ids must belong to the task's project",
                    ));
                }
            }
            sqlx::query("UPDATE flow_tasks SET updated_at=NOW() WHERE id=? AND business_id=?")
                .bind(id)
                .bind(b)
                .execute(&mut *tx)
                .await?;
        }
        let status = if target == 0 {
            legacy.unwrap_or(&old).to_owned()
        } else {
            dest.map(|v| v.legacy_status.clone())
                .ok_or(Error::Missing)?
        };
        let finished =
            !closed(&bucket) && closed(dest.map(|v| v.bucket.as_str()).unwrap_or(&status));
        sqlx::query("UPDATE flow_tasks SET status_id=?,section_id=?,status=NULLIF(?,''),completed_at=CASE WHEN ?=0 THEN completed_at WHEN ?='done' THEN COALESCE(completed_at,NOW()) ELSE NULL END WHERE id=? AND business_id=?")
            .bind(next).bind(next).bind(&status).bind(target!=0||legacy.is_some()).bind(&status).bind(id).bind(b).execute(&mut *tx).await?;
        onion_follow_ups::tasks_changed(&mut tx, b, c.user, &[id]).await?;
        tx.commit().await?;
        let mut from = shown(&old, &old_name);
        let mut to = shown(&status, dest.map(|v| v.name.as_str()).unwrap_or_default());
        if old_id == next || from == to {
            from = shown(&old, "");
            to = shown(&status, "")
        }
        if from != to {
            if let Err(e)=sqlx::query("INSERT INTO flow_task_activity(task_id,user_id,action,old_value,new_value) VALUES(?,?,'status_changed',?,?)").bind(id).bind(c.user).bind(from).bind(to).execute(&self.0).await{eprintln!("Flow status history failed: {e}")}
        }
        Ok((status.clone(), old != status, finished))
    }
}
