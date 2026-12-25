use super::{line, Store, WorkDayLine, LINE};
use crate::domain::{Caller, DayError, LineChange};
use sqlx::{types::Json, MySqlConnection, Row};
use std::collections::{HashMap, HashSet};

pub(in crate::infrastructure) async fn readable(
    db: &mut MySqlConnection,
    c: Caller,
    project: i64,
    task: Option<i64>,
) -> sqlx::Result<bool> {
    if let Some(id) = task {
        return Ok(visible_tasks(db, c, &[id]).await?.contains(&id));
    }
    let u = c.user;
    let Some(r)=sqlx::query("SELECT p.owner_id,p.created_by,p.is_personal,p.workspace_id,
        CAST(IF(p.business_id=0 OR (p.is_personal AND p.business_id=p.owner_id),COALESCE(w.business_id,0),p.business_id) AS SIGNED),w.owner_id,m.user_id,wm.user_id
        FROM flow_projects p LEFT JOIN flow_workspaces w ON w.id=p.workspace_id
        LEFT JOIN flow_project_members m ON m.project_id=p.id AND m.user_id=?
        LEFT JOIN flow_workspace_members wm ON wm.workspace_id=p.workspace_id AND wm.user_id=? WHERE p.id=?")
        .bind(u).bind(u).bind(project).fetch_optional(&mut *db).await? else{return Ok(false)};
    let owner: i64 = r.try_get(0)?;
    let creator: i64 = r.try_get(1)?;
    let b: i64 = r.try_get(4)?;
    let owns = u == owner || u == creator;
    if b != c.business && !(b == 0 && owns) {
        return Ok(false);
    }
    if owns
        || r.try_get::<Option<i64>, _>(6)?.is_some()
        || r.try_get::<Option<i64>, _>(7)?.is_some()
        || c.admin
        || r.try_get::<Option<i64>, _>(5)? == Some(u)
    {
        return Ok(true);
    }
    if r.try_get::<bool, _>(2)? {
        return Ok(false);
    }
    Ok((b == c.business && c.team)
        || super::super::manages_project(db, c.business, u, owner, creator, project, r.try_get(3)?)
            .await?)
}
/// The tasks among `ids` that the caller can open.
pub(in crate::infrastructure) async fn visible_tasks(
    db: &mut MySqlConnection,
    c: Caller,
    ids: &[i64],
) -> sqlx::Result<HashSet<i64>> {
    let mut visible = HashSet::new();
    if ids.is_empty() {
        return Ok(visible);
    }
    let u = c.user;
    let rows = sqlx::query("SELECT t.id,t.project_id,t.workspace_id,t.owner_id,t.business_id,COALESCE(tw.business_id,0),tw.owner_id,tm.user_id,
        p.owner_id,p.created_by,p.is_personal,p.workspace_id,
        CAST(IF(p.business_id=0 OR (p.is_personal AND p.business_id=p.owner_id),COALESCE(w.business_id,0),p.business_id) AS SIGNED),pm.user_id,wm.user_id,COALESCE(t.assignee_id=? AND p.system_key=?,FALSE)
        FROM JSON_TABLE(?,'$[*]' COLUMNS(tid BIGINT PATH '$')) j JOIN flow_tasks t ON t.id=j.tid AND t.business_id IN (0,?)
        LEFT JOIN flow_workspaces tw ON tw.id=t.workspace_id
        LEFT JOIN flow_workspace_members tm ON tm.workspace_id=tw.id AND tm.user_id=?
        LEFT JOIN flow_projects p ON p.id=t.project_id LEFT JOIN flow_workspaces w ON w.id=p.workspace_id
        LEFT JOIN flow_project_members pm ON pm.project_id=p.id AND pm.user_id=?
        LEFT JOIN flow_workspace_members wm ON wm.workspace_id=p.workspace_id AND wm.user_id=?")
        .bind(u).bind(onion_follow_ups::PROJECT_KEY).bind(Json(ids)).bind(c.business).bind(u).bind(u).bind(u).fetch_all(&mut *db).await?;
    let mut managed = HashMap::new();
    for r in rows {
        let id: i64 = r.try_get(0)?;
        let project: i64 = r.try_get(1)?;
        let stamp: i64 = r.try_get(4)?;
        if project == 0 {
            let owns = r.try_get::<i64, _>(3)? == u;
            let tenant = if stamp == 0 { r.try_get(5)? } else { stamp };
            let member = if r.try_get::<i64, _>(2)? == 0 {
                owns
            } else {
                r.try_get::<Option<i64>, _>(6)? == Some(u)
                    || r.try_get::<Option<i64>, _>(7)?.is_some()
            };
            if member && (tenant == c.business || (tenant == 0 && owns)) {
                visible.insert(id);
            }
            continue;
        }
        let Some(owner) = r.try_get::<Option<i64>, _>(8)? else {
            continue;
        };
        let creator: i64 = r.try_get(9)?;
        let tenant: i64 = r.try_get(12)?;
        let owns = u == owner || u == creator;
        if tenant != c.business && !(tenant == 0 && (owns || stamp == c.business)) {
            continue;
        }
        let member = r.try_get::<Option<i64>, _>(13)?.is_some()
            || r.try_get::<Option<i64>, _>(14)?.is_some();
        let follow_up: bool = r.try_get(15)?;
        let allowed = if owns || member || follow_up {
            true
        } else if r.try_get::<bool, _>(10)? {
            false
        } else if tenant == c.business && c.team {
            true
        } else if let Some(known) = managed.get(&project) {
            *known
        } else {
            let workspace = r.try_get(11)?;
            let manages = super::super::manages_project(
                &mut *db, c.business, u, owner, creator, project, workspace,
            )
            .await?;
            managed.insert(project, manages);
            manages
        };
        if allowed {
            visible.insert(id);
        }
    }
    Ok(visible)
}
impl Store {
    pub async fn write_line(
        &self,
        c: Caller,
        op: LineChange,
    ) -> Result<(Option<WorkDayLine>, Option<i64>), DayError> {
        use DayError::*;
        let b = c.business;
        let u = c.user;
        let mut tx = self.0.begin().await?;
        let (employee, previous, old_project, day) = match &op {
            LineChange::Create(id, _, _) => {
                let (employee,status,date,zone)=sqlx::query_as::<_,(i64,String,chrono::NaiveDate,String)>("SELECT employee_id,status,date,timezone FROM flow_work_days WHERE id=? AND business_id=? FOR UPDATE").bind(id).bind(b).fetch_optional(&mut *tx).await?.ok_or(Missing)?;
                if status == "approved" {
                    return Err(Locked);
                }
                (employee, None, None, Some((date, zone)))
            }
            LineChange::Edit(id, _) | LineChange::Remove(id) => {
                let (employee,task,project)=sqlx::query_as::<_,(i64,Option<i64>,Option<i64>)>("SELECT employee_id,task_id,project_id FROM hr_time_entries WHERE id=? AND business_id=? AND owner_id=? AND source='flow' FOR UPDATE").bind(id).bind(b).bind(b).fetch_optional(&mut *tx).await?.ok_or(if matches!(&op,LineChange::Remove(_)){MissingLine}else{Missing})?;
                (employee, task, project, None)
            }
        };
        if employee!=u&&sqlx::query("SELECT 1 FROM (SELECT id,user_id,status FROM hr_employees WHERE business_id=? ORDER BY created_at DESC LIMIT 5000) e WHERE id=? AND user_id=? AND status IN ('active','probation')").bind(b).bind(employee).bind(u).fetch_optional(&mut *tx).await?.is_none(){return Err(Missing)}
        let (id, key, f) = match op {
            LineChange::Remove(id) => {
                sqlx::query("DELETE FROM hr_time_entries WHERE id=? AND owner_id=? AND business_id=? AND source='flow'").bind(id).bind(b).bind(b).execute(&mut *tx).await?;
                tx.commit().await?;
                return Ok((None, previous));
            }
            LineChange::Create(day, key, f) => (day, Some(key), f),
            LineChange::Edit(id, f) => (id, None, f),
        };
        if f.project_id != old_project
            && !readable(&mut tx, c, f.project_id.unwrap_or_default(), None)
                .await
                .unwrap_or(false)
        {
            return Err(Denied);
        }
        let task = f.task_id.filter(|id| *id > 0);
        if task.is_some()
            && task != previous
            && !readable(&mut tx, c, 0, task).await.unwrap_or(false)
        {
            return Err(Denied);
        }
        let work_type = f.work_type_id.filter(|id| *id > 0);
        let mode = f.work_mode.filter(|s| !s.is_empty());
        let id = if let Some((date, zone)) = day {
            sqlx::query("INSERT INTO hr_time_entries(owner_id,business_id,employee_id,work_day_id,date,project_id,task_id,work_type_id,work_mode,timezone,duration_minutes,description,is_billable,client_key,logged_by,source)
                VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,'flow') ON DUPLICATE KEY UPDATE id=LAST_INSERT_ID(id)")
                .bind(b).bind(b).bind(employee).bind(id).bind(date).bind(f.project_id).bind(task).bind(work_type).bind(mode).bind(zone).bind(f.duration_minutes).bind(f.description).bind(f.is_billable).bind(key).bind(u).execute(&mut *tx).await?.last_insert_id() as i64
        } else {
            sqlx::query("UPDATE hr_time_entries SET project_id=?,task_id=?,work_type_id=?,work_mode=?,duration_minutes=?,description=?,is_billable=? WHERE id=? AND owner_id=? AND business_id=? AND source='flow'")
                .bind(f.project_id).bind(task).bind(work_type).bind(mode).bind(f.duration_minutes).bind(f.description).bind(f.is_billable).bind(id).bind(b).bind(b).execute(&mut *tx).await?;
            id
        };
        let saved = sqlx::query(sqlx::AssertSqlSafe(format!(
            "{LINE} AND id=? AND employee_id=?"
        )))
        .bind(b)
        .bind(b)
        .bind(id)
        .bind(employee)
        .try_map(line)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(Missing)?;
        tx.commit().await?;
        Ok((Some(saved), previous))
    }
    pub async fn recalculate(&self, c: Caller, id: i64) -> sqlx::Result<()> {
        // Only a task without a business of its own takes it from its workspace.
        sqlx::query("UPDATE flow_tasks t LEFT JOIN flow_workspaces ws ON ws.id=t.workspace_id SET t.actual_hours=ROUND((
            COALESCE((SELECT SUM(duration_minutes) FROM flow_time_logs WHERE task_id=t.id AND time_entry_id IS NULL),0)+
            COALESCE((SELECT SUM(duration_minutes) FROM hr_time_entries WHERE task_id=t.id AND business_id=? AND source='flow'),0))/60,2)
            WHERE t.id=? AND COALESCE(NULLIF(t.business_id,0),ws.business_id)=? AND (EXISTS(SELECT 1 FROM flow_project_members WHERE project_id=t.project_id AND user_id=?)
            OR EXISTS(SELECT 1 FROM flow_projects WHERE id=t.project_id AND (? IN (owner_id,created_by) OR (system_key=? AND t.assignee_id=?)))
            OR EXISTS(SELECT 1 FROM flow_workspaces WHERE id=t.workspace_id AND owner_id=?)
            OR EXISTS(SELECT 1 FROM flow_workspace_members WHERE workspace_id=t.workspace_id AND user_id=?))")
            .bind(c.business).bind(id).bind(c.business).bind(c.user).bind(c.user).bind(onion_follow_ups::PROJECT_KEY).bind(c.user).bind(c.user).bind(c.user).execute(&self.0).await?;
        Ok(())
    }
}
