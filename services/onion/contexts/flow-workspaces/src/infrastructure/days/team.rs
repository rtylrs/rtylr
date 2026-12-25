use super::{day, NaiveDate, Page, Store, WorkDay, DAY};
use crate::{domain::Caller, time::PlannedWorkloadTask};
use sqlx::{types::Json, Row};
use std::collections::HashSet;
impl Store {
    pub async fn managed_roster(
        &self,
        c: Caller,
        planned: bool,
    ) -> sqlx::Result<(Vec<i64>, Vec<i64>)> {
        if c.team {
            return Ok((vec![], vec![]));
        }
        let rows=sqlx::query_as::<_,(i64,i64,Option<i64>)>("WITH direct AS (
            SELECT p.id,p.created_by,CAST(p.created_at AS DATETIME) AS created_at,p.owner_id,p.workspace_id,m.role FROM flow_projects p
            LEFT JOIN flow_project_members m ON m.project_id=p.id AND m.user_id=?
            WHERE p.business_id=? AND NOT p.is_personal AND p.archived_at IS NULL AND (p.created_by=? OR m.user_id IS NOT NULL)
            ORDER BY p.created_at DESC,p.id DESC LIMIT 500),
            managed AS (SELECT d.* FROM direct d LEFT JOIN flow_workspaces w ON w.id=d.workspace_id
            LEFT JOIN flow_workspace_members wm ON wm.workspace_id=w.id AND wm.user_id=?
            WHERE d.owner_id=? OR d.role='admin' OR (d.role IS NULL AND (w.owner_id=? OR wm.role='admin'))),
            members AS (SELECT pm.project_id,pm.user_id,ROW_NUMBER() OVER(PARTITION BY pm.project_id ORDER BY pm.joined_at) AS seq FROM flow_project_members pm JOIN managed p ON p.id=pm.project_id)
            SELECT p.id,p.created_by,m.user_id FROM managed p LEFT JOIN members m ON m.project_id=p.id AND m.seq<=500 ORDER BY p.created_at DESC,p.id DESC,m.seq")
            .bind(c.user).bind(c.business).bind(c.user).bind(c.user).bind(c.user).bind(c.user).fetch_all(&self.0).await?;
        let mut projects = vec![];
        let mut people = vec![];
        let mut seen = HashSet::new();
        if planned {
            people.push(c.user);
            seen.insert(c.user);
        }
        for (id, creator, member) in rows {
            if projects.last() != Some(&id) {
                projects.push(id)
            }
            if !planned && seen.insert(creator) {
                people.push(creator)
            }
            if let Some(user) = member.filter(|v| seen.insert(*v)) {
                people.push(user)
            }
        }
        Ok((projects, people))
    }
    pub async fn team_days(
        &self,
        c: Caller,
        workspace: Option<i64>,
        from: NaiveDate,
        to: NaiveDate,
        p: &Page,
    ) -> sqlx::Result<(Vec<WorkDay>, i64)> {
        let b = c.business;
        let users: Vec<i64> = if let Some(w) = workspace {
            sqlx::query_scalar("SELECT owner_id FROM flow_workspaces WHERE id=? UNION SELECT user_id FROM (SELECT user_id FROM flow_workspace_members WHERE workspace_id=? ORDER BY joined_at LIMIT 500) m").bind(w).bind(w).fetch_all(&self.0).await?
        } else {
            self.managed_roster(c, false).await?.1
        };
        let all = workspace.is_none() && c.team;
        if !all && users.is_empty() {
            return Ok((vec![], 0));
        }
        let roster="WITH candidates AS (SELECT user_id FROM JSON_TABLE(?, '$[*]' COLUMNS(user_id BIGINT PATH '$')) j),
            active AS (SELECT owner_id user_id FROM businesses WHERE id=? UNION SELECT user_id FROM authorization_business_members WHERE business_id=? AND status='active'),
            employees AS (SELECT id,user_id,status FROM hr_employees WHERE business_id=? ORDER BY created_at DESC LIMIT 5000),
            visible AS (SELECT d.id,CASE WHEN ? AND d.employee_id=d.logged_by AND a.user_id IS NOT NULL THEN a.user_id ELSE e.user_id END AS person
            FROM flow_work_days d LEFT JOIN active a ON a.user_id=d.employee_id LEFT JOIN employees e ON e.id=d.employee_id AND e.status IN ('active','probation')
            WHERE d.business_id=? AND d.date BETWEEN ? AND ? AND
            ((? AND d.employee_id=d.logged_by AND a.user_id IS NOT NULL AND (? OR a.user_id IN (SELECT user_id FROM candidates)))
            OR (e.id IS NOT NULL AND (? OR e.user_id IN (SELECT user_id FROM candidates))
            AND (? OR d.employee_id<>d.logged_by OR a.user_id IS NULL OR ? OR a.user_id IN (SELECT user_id FROM candidates)))))";
        let v2 = workspace.is_none();
        let query = |sql: &str| {
            sqlx::query(sqlx::AssertSqlSafe(sql))
                .bind(Json(users.clone()))
                .bind(b)
                .bind(b)
                .bind(b)
                .bind(v2)
                .bind(b)
                .bind(from)
                .bind(to)
                .bind(v2)
                .bind(all)
                .bind(all)
                .bind(!v2)
                .bind(all)
        };
        let count_sql = format!("{roster} SELECT COUNT(*) FROM visible");
        let total = query(&count_sql).fetch_one(&self.0).await?.try_get(0)?;
        let sql=format!("{roster} {DAY},CAST(IF(?,COALESCE((SELECT SUM(duration_minutes) FROM hr_time_entries e WHERE e.business_id=d.business_id AND e.work_day_id=d.id AND e.source='flow'),0),0) AS SIGNED),v.person FROM visible v JOIN flow_work_days d ON d.id=v.id ORDER BY d.employee_id,d.date DESC LIMIT ? OFFSET ?");
        let days = query(&sql)
            .bind(v2)
            .bind(p.limit)
            .bind(p.offset().min(i32::MAX.into()))
            .try_map(|r| {
                let user: Option<i64> = r.try_get(17)?;
                let mut d = day(r)?;
                d.user_id = user.filter(|v| *v != 0);
                if !v2 {
                    d.gap_minutes = 0
                }
                Ok(d)
            })
            .fetch_all(&self.0)
            .await?;
        Ok((days, total))
    }
    pub async fn planned_tasks(
        &self,
        c: Caller,
        projects: Vec<i64>,
        from: NaiveDate,
        to: NaiveDate,
    ) -> sqlx::Result<Vec<PlannedWorkloadTask>> {
        sqlx::query("SELECT t.id,t.title,t.project_id,t.assignee_id,CAST(t.start_date AS CHAR),CAST(t.due_date AS CHAR),CAST(COALESCE(t.effort_minutes,ROUND(t.estimated_hours*60),0) AS SIGNED),COALESCE(u.full_name,'')
            FROM flow_tasks t JOIN flow_projects p ON p.id=t.project_id AND p.business_id=t.business_id
            LEFT JOIN flow_statuses s ON s.id=t.status_id AND s.project_id=t.project_id
            LEFT JOIN users u ON u.id=t.assignee_id AND (EXISTS(SELECT 1 FROM businesses WHERE id=t.business_id AND owner_id=u.id) OR EXISTS(SELECT 1 FROM authorization_business_members WHERE business_id=t.business_id AND user_id=u.id))
            WHERE t.business_id=? AND t.assignee_id IS NOT NULL AND COALESCE(t.archived,0)=0 AND p.archived_at IS NULL
            AND COALESCE(t.effort_minutes,ROUND(t.estimated_hours*60),0)>0 AND COALESCE(s.bucket,t.status) NOT IN ('done','cancelled')
            AND COALESCE(t.start_date,t.due_date)<=? AND COALESCE(t.due_date,t.start_date)>=?
            AND (? OR t.assignee_id=? OR t.project_id IN (SELECT id FROM JSON_TABLE(?,'$[*]' COLUMNS(id BIGINT PATH '$')) j)) ORDER BY t.id LIMIT 5000")
            .bind(c.business).bind(to).bind(from).bind(c.team).bind(c.user).bind(Json(projects)).try_map(|r:sqlx::mysql::MySqlRow|{
                let id=r.try_get(0)?;
                Ok(PlannedWorkloadTask{id,identifier:format!("T-{id}"),title:r.try_get(1)?,project_id:r.try_get(2)?,assignee_id:r.try_get(3)?,start_date:r.try_get::<Option<String>,_>(4)?.unwrap_or_default(),due_date:r.try_get::<Option<String>,_>(5)?.unwrap_or_default(),estimate_minutes:r.try_get::<i64,_>(6)?.min(i32::MAX.into()) as i32,assignee_name:r.try_get(7)?})
            }).fetch_all(&self.0).await
    }
}
