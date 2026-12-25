use super::Store;
use crate::domain::{
    cycles::{CapacityData, CapacityLoad, Error},
    Caller, Page,
};
use chrono::{NaiveDate, Utc};
use sqlx::{types::Json, Row};
use std::collections::{HashMap, HashSet};
use voxie_contracts::contracts::flow::cycle::{v1::types as v1, v2::types as v2};

const TASK_BUCKET: &str = "COALESCE(fs.bucket,CASE COALESCE(t.status,'todo') WHEN 'backlog' THEN 'backlog' WHEN 'todo' THEN 'backlog' WHEN 'in_progress' THEN 'active' WHEN 'in_review' THEN 'active' WHEN 'done' THEN 'done' WHEN 'cancelled' THEN 'cancelled' END)";

impl Store {
    pub async fn create_cycle(
        &self,
        c: Caller,
        w: i64,
        p: Option<i64>,
        name: String,
        goal: String,
        dates: (NaiveDate, NaiveDate),
    ) -> Result<v2::Cycle, Error> {
        let (start, end) = dates;
        let mut tx = self.0.begin().await?;
        if let Some(project) = p {
            let archived = sqlx::query_scalar::<_, bool>(
                "SELECT archived_at IS NOT NULL FROM flow_projects WHERE business_id=? AND id=? FOR UPDATE",
            )
            .bind(c.business)
            .bind(project)
            .fetch_one(&mut *tx)
            .await?;
            if archived {
                return Err(Error::Conflict(
                    "This project is in the recycle bin. Restore it first.",
                ));
            }
        }
        let status = if p.is_some() && Utc::now().date_naive() > end {
            "completed"
        } else {
            "upcoming"
        };
        let id = sqlx::query("INSERT INTO flow_cycles(owner_id,business_id,workspace_id,project_id,name,start_date,end_date,status,goal,created_by) VALUES(?,?,?,?,?,?,?,?,NULLIF(?,''),?)")
            .bind(if p.is_some(){0}else{c.business})
            .bind(c.business)
            .bind(w)
            .bind(p)
            .bind(&name)
            .bind(start)
            .bind(end)
            .bind(status)
            .bind(&goal)
            .bind(c.user)
            .execute(&mut *tx)
            .await?
            .last_insert_id() as i64;
        tx.commit().await?;
        Ok(v2::Cycle {
            id,
            project_id: p.unwrap_or_default(),
            name,
            goal,
            status: status.into(),
            start_date: start.to_string(),
            end_date: end.to_string(),
            totals: Some(Box::default()),
            ..Default::default()
        })
    }
    pub async fn workspace_cycles(
        &self,
        w: i64,
        page: &Page,
    ) -> sqlx::Result<(Vec<v1::Cycle>, i64)> {
        let total = sqlx::query_scalar("SELECT COUNT(*) FROM flow_cycles WHERE workspace_id = ?")
            .bind(w)
            .fetch_one(&self.0)
            .await?;
        let cycles=sqlx::query("SELECT c.id, c.name, COALESCE(DATE_FORMAT(c.start_date,'%Y-%m-%d'),'0001-01-01'), COALESCE(DATE_FORMAT(c.end_date,'%Y-%m-%d'),'0001-01-01'),
          CASE WHEN c.status='completed' THEN 'completed' WHEN UTC_TIMESTAMP(6)<c.start_date THEN 'upcoming' WHEN c.end_date IS NULL OR UTC_TIMESTAMP(6)>c.end_date THEN 'completed' ELSE 'active' END,
          COUNT(CASE WHEN t.id IS NOT NULL AND COALESCE(s.bucket,t.status,'todo') <> 'cancelled' THEN 1 END),
          COUNT(CASE WHEN COALESCE(s.bucket,t.status) = 'done' THEN 1 END)
          FROM flow_cycles c
          LEFT JOIN flow_cycle_tasks ct ON ct.cycle_id = c.id
          LEFT JOIN flow_tasks t ON t.id = ct.task_id AND COALESCE(t.archived,FALSE) = FALSE
          LEFT JOIN flow_statuses s ON s.id = t.status_id AND s.project_id = t.project_id
          WHERE c.workspace_id = ?
          GROUP BY c.id
          ORDER BY c.start_date DESC
          LIMIT ? OFFSET ?")
            .bind(w)
            .bind(page.limit)
            .bind(page.offset().min(i32::MAX.into()))
            .try_map(|r: sqlx::mysql::MySqlRow| {
                Ok(v1::Cycle {
                    id: r.try_get(0)?,
                    workspace_id: w,
                    name: r.try_get(1)?,
                    start_date: r.try_get(2)?,
                    end_date: r.try_get(3)?,
                    status: r.try_get(4)?,
                    scope: r.try_get::<i64, _>(5)? as i32,
                    completed: r.try_get::<i64, _>(6)? as i32,
                })
            })
            .fetch_all(&self.0)
            .await?;
        Ok((cycles, total))
    }
    pub async fn project_cycles(
        &self,
        b: i64,
        p: i64,
        id: Option<i64>,
        page: &Page,
    ) -> sqlx::Result<(Vec<v2::Cycle>, i64)> {
        let total=sqlx::query_scalar("SELECT COUNT(*) FROM flow_cycles WHERE business_id=? AND project_id=? AND (? IS NULL OR id=?)").bind(b).bind(p).bind(id).bind(id).fetch_one(&self.0).await?;
        let mut cycles=sqlx::query("SELECT id,name,COALESCE(status,''),COALESCE(DATE_FORMAT(start_date,'%Y-%m-%d'),''),COALESCE(DATE_FORMAT(end_date,'%Y-%m-%d'),''),
          COALESCE(goal,''),COALESCE(DATE_FORMAT(started_at,'%Y-%m-%dT%H:%i:%sZ'),''),COALESCE(DATE_FORMAT(completed_at,'%Y-%m-%dT%H:%i:%sZ'),'')
          FROM flow_cycles WHERE business_id=? AND project_id=? AND (? IS NULL OR id=?) ORDER BY start_date DESC LIMIT ? OFFSET ?")
          .bind(b).bind(p).bind(id).bind(id).bind(page.limit).bind(page.offset().min(i32::MAX.into()))
          .try_map(|r:sqlx::mysql::MySqlRow|Ok(v2::Cycle{id:r.try_get(0)?,project_id:p,name:r.try_get(1)?,status:r.try_get(2)?,start_date:r.try_get(3)?,end_date:r.try_get(4)?,goal:r.try_get(5)?,started_at:r.try_get(6)?,completed_at:r.try_get(7)?,totals:Some(Box::default()),..Default::default()})).fetch_all(&self.0).await?;
        if cycles.is_empty() {
            return Ok((cycles, total));
        }
        let mut index = cycles
            .iter_mut()
            .map(|c| (c.id, c))
            .collect::<HashMap<_, _>>();
        let ids = index.keys().copied().collect::<Vec<_>>();
        let rows=sqlx::query("WITH work AS (
          SELECT cy.id,COALESCE(s.bucket,CASE t.status WHEN 'in_progress' THEN 'active' WHEN 'in_review' THEN 'active' ELSE t.status END,'todo') bucket,
          COALESCE(t.effort_minutes,ROUND(t.estimated_hours*60),0) minutes,COALESCE(t.story_points,0) points,cy.started_at IS NOT NULL AND ct.added_at>cy.started_at added
          FROM JSON_TABLE(?,'$[*]' COLUMNS(cid BIGINT PATH '$')) j JOIN flow_cycles cy ON cy.id=j.cid AND cy.business_id=?
          JOIN flow_cycle_tasks ct ON ct.cycle_id=cy.id JOIN flow_tasks t ON t.id=ct.task_id AND t.business_id=cy.business_id
          LEFT JOIN flow_statuses s ON s.id=t.status_id AND s.project_id=t.project_id WHERE NOT COALESCE(t.archived,FALSE))
          SELECT id,bucket,COUNT(*),CAST(SUM(minutes) AS SIGNED),CAST(SUM(points) AS SIGNED),CAST(SUM(added) AS SIGNED),CAST(SUM(IF(added,points,0)) AS SIGNED) FROM work GROUP BY id,bucket")
          .bind(Json(ids.clone())).bind(b).fetch_all(&self.0).await?;
        for row in rows {
            let Some(c) = index.get_mut(&row.try_get::<i64, _>(0)?) else {
                continue;
            };
            let count = |i: usize| {
                row.try_get::<i64, _>(i)
                    .map(|v| v.clamp(i32::MIN.into(), i32::MAX.into()) as i32)
            };
            let n = count(2)?;
            match row.try_get::<&str, _>(1)? {
                "cancelled" => {
                    if let Some(totals) = c.totals.as_mut() {
                        totals.cancelled = n;
                    }
                    continue;
                }
                "done" => {
                    if let Some(totals) = c.totals.as_mut() {
                        totals.done = n;
                    }
                    c.completed = n;
                    c.completed_points = count(4)?;
                }
                "active" => {
                    if let Some(totals) = c.totals.as_mut() {
                        totals.active = n;
                    }
                }
                _ => {
                    if let Some(totals) = c.totals.as_mut() {
                        totals.backlog += n;
                    }
                }
            }
            c.scope += n;
            c.estimate_minutes = c.estimate_minutes.saturating_add(count(3)?);
            c.committed_points = c.committed_points.saturating_add(count(4)? - count(6)?);
            c.scope_added_count += count(5)?;
            c.scope_added_points = c.scope_added_points.saturating_add(count(6)?);
        }
        let out=sqlx::query_as::<_,(i64,i64)>("SELECT co.cycle_id,CAST(SUM(COALESCE(t.story_points,0)) AS SIGNED) FROM flow_cycle_carryovers co
            JOIN JSON_TABLE(?,'$[*]' COLUMNS(cid BIGINT PATH '$')) j ON j.cid=co.cycle_id JOIN flow_tasks t ON t.id=co.task_id AND t.business_id=co.business_id
            WHERE co.business_id=? AND co.decision IN ('move','backlog') AND NOT EXISTS(SELECT 1 FROM flow_cycle_tasks ct WHERE ct.cycle_id=co.cycle_id AND ct.task_id=co.task_id) GROUP BY co.cycle_id")
            .bind(Json(ids.clone())).bind(b).fetch_all(&self.0).await?;
        for (id, points) in out {
            if let Some(c) = index.get_mut(&id) {
                c.committed_points = (i64::from(c.committed_points) + points)
                    .clamp(i32::MIN.into(), i32::MAX.into())
                    as i32
            }
        }
        let incoming=sqlx::query_as::<_,(i64,i64,String,i64)>("SELECT co.to_cycle_id,co.cycle_id,src.name,co.task_id FROM flow_cycle_carryovers co
          JOIN JSON_TABLE(?,'$[*]' COLUMNS(cid BIGINT PATH '$')) j ON j.cid=co.to_cycle_id JOIN flow_cycles src ON src.id=co.cycle_id AND src.business_id=co.business_id
          JOIN flow_cycle_tasks ct ON ct.cycle_id=co.to_cycle_id AND ct.task_id=co.task_id WHERE co.business_id=? AND co.decision='move' ORDER BY co.cycle_id,co.id")
          .bind(Json(ids)).bind(b).fetch_all(&self.0).await?;
        for (to, from, name, task) in incoming {
            let Some(c) = index.get_mut(&to) else {
                continue;
            };
            if let Some(group) = c
                .carried_over
                .last_mut()
                .filter(|v| v.from_cycle_id == from)
            {
                group.task_ids.push(task)
            } else {
                c.carried_over.push(v2::CycleCarryOver {
                    from_cycle_id: from,
                    from_cycle_name: name,
                    task_ids: vec![task],
                })
            }
        }
        Ok((cycles, total))
    }
    pub async fn cycle_by_id(&self, b: i64, id: i64) -> sqlx::Result<Option<v2::Cycle>> {
        let project: Option<Option<i64>> =
            sqlx::query_scalar("SELECT project_id FROM flow_cycles WHERE id=? AND business_id=?")
                .bind(id)
                .bind(b)
                .fetch_optional(&self.0)
                .await?;
        let Some(Some(project)) = project else {
            return Ok(None);
        };
        Ok(self
            .project_cycles(b, project, Some(id), &Page::new(1, 1))
            .await?
            .0
            .pop())
    }
    pub async fn legacy_cycle(
        &self,
        b: i64,
        id: i64,
    ) -> sqlx::Result<
        Option<(
            i64,
            Option<i64>,
            String,
            String,
            Option<NaiveDate>,
            Option<NaiveDate>,
        )>,
    > {
        sqlx::query_as("SELECT c.workspace_id,c.project_id,c.name,COALESCE(c.status,'upcoming'),c.start_date,c.end_date FROM flow_cycles c JOIN flow_workspaces w ON w.id=c.workspace_id WHERE c.id=? AND w.business_id=?")
            .bind(id)
            .bind(b)
            .fetch_optional(&self.0)
            .await
    }
    pub async fn legacy_update_cycle(
        &self,
        c: Caller,
        id: i64,
        name: &str,
        status: &str,
        end: Option<NaiveDate>,
    ) -> Result<(), Error> {
        let status_set = !status.is_empty();
        let res = sqlx::query(
            "UPDATE flow_cycles SET name=?, status=IF(?,?,status), end_date=IF(?,?,end_date)
             WHERE id=? AND (
               EXISTS (SELECT 1 FROM flow_project_members pm WHERE pm.project_id=flow_cycles.project_id AND pm.user_id=?)
               OR EXISTS (SELECT 1 FROM flow_projects p WHERE p.id=flow_cycles.project_id AND (p.owner_id=? OR p.created_by=?))
               OR EXISTS (SELECT 1 FROM flow_workspaces w WHERE w.id=flow_cycles.workspace_id AND w.owner_id=?)
               OR EXISTS (SELECT 1 FROM flow_workspace_members wm WHERE wm.workspace_id=flow_cycles.workspace_id AND wm.user_id=?))",
        )
        .bind(name)
        .bind(status_set)
        .bind(status)
        .bind(end.is_some())
        .bind(end)
        .bind(id)
        .bind(c.user)
        .bind(c.user)
        .bind(c.user)
        .bind(c.user)
        .bind(c.user)
        .execute(&self.0)
        .await?;
        if res.rows_affected() == 0 {
            return Err(Error::Denied);
        }
        Ok(())
    }
    pub async fn capacity_data(&self, c: Caller, id: i64) -> Result<CapacityData, Error> {
        let row = sqlx::query_as::<_, (Option<i64>, Option<NaiveDate>, Option<NaiveDate>)>(
            "SELECT project_id,start_date,end_date FROM flow_cycles WHERE id=? AND business_id=?",
        )
        .bind(id)
        .bind(c.business)
        .fetch_optional(&self.0)
        .await?
        .ok_or(Error::NotFound)?;
        let (project_id, start_date, end_date) = row;
        let project_members = if let Some(project) = project_id {
            sqlx::query_scalar("SELECT pm.user_id FROM flow_project_members pm JOIN flow_projects p ON p.id=pm.project_id WHERE pm.project_id=? ORDER BY pm.joined_at ASC LIMIT 500")
                .bind(project).fetch_all(&self.0).await?
        } else {
            vec![]
        };
        let rows=sqlx::query(sqlx::AssertSqlSafe(format!("SELECT COALESCE(t.assignee_id,0), COUNT(*), CAST(COALESCE(SUM(COALESCE(t.effort_minutes, ROUND(t.estimated_hours*60),0)),0) AS DOUBLE)
          FROM flow_cycle_tasks ct
          JOIN flow_cycles cy ON cy.id=ct.cycle_id AND cy.business_id=?
          JOIN flow_tasks t ON t.id=ct.task_id AND t.business_id=cy.business_id
          LEFT JOIN flow_statuses fs ON fs.id=t.status_id AND fs.project_id=t.project_id
          WHERE ct.cycle_id=? AND COALESCE(t.archived,FALSE)=FALSE AND COALESCE({TASK_BUCKET},'') <> 'cancelled'
          GROUP BY COALESCE(t.assignee_id,0)")))
            .bind(c.business).bind(id).fetch_all(&self.0).await?;
        let mut loads = Vec::with_capacity(rows.len());
        for row in rows {
            let minutes: f64 = row.try_get(2)?;
            loads.push(CapacityLoad {
                user_id: row.try_get(0)?,
                task_count: row.try_get(1)?,
                minutes: minutes as i64,
            });
        }
        Ok(CapacityData {
            project_id,
            start_date,
            end_date,
            project_members,
            loads,
        })
    }
    pub async fn approved_leave_dates(
        &self,
        b: i64,
        wanted: &[i64],
        from: NaiveDate,
        to: NaiveDate,
    ) -> sqlx::Result<HashMap<i64, HashSet<NaiveDate>>> {
        let wanted = wanted.iter().copied().collect::<HashSet<_>>();
        if wanted.is_empty() {
            return Ok(HashMap::new());
        }
        let employees = sqlx::query_as::<_, (i64, i64)>(
            "SELECT id,user_id FROM (SELECT id,user_id,status FROM hr_employees WHERE business_id=? ORDER BY created_at DESC LIMIT 5000) e WHERE e.status IN ('active','probation')",
        )
        .bind(b)
        .fetch_all(&self.0)
        .await?;
        let user_by_employee = employees
            .into_iter()
            .filter(|(_, user)| wanted.contains(user))
            .map(|(employee, user)| (employee, user))
            .collect::<HashMap<_, _>>();
        if user_by_employee.is_empty() {
            return Ok(HashMap::new());
        }
        let rows=sqlx::query("SELECT status,employee_id,CAST(start_date AS CHAR),CAST(end_date AS CHAR) FROM hr_leave_requests WHERE business_id=? AND status IN ('approved','pending') AND start_date <= ? AND end_date >= ? ORDER BY start_date ASC LIMIT 1000")
            .bind(b).bind(to).bind(from).fetch_all(&self.0).await?;
        let mut out: HashMap<i64, HashSet<NaiveDate>> = HashMap::new();
        for row in rows {
            if row.try_get::<String, _>(0)? != "approved" {
                continue;
            }
            let employee: i64 = row.try_get(1)?;
            let Some(&user) = user_by_employee.get(&employee) else {
                continue;
            };
            let start_s: String = row.try_get(2)?;
            let end_s: String = row.try_get(3)?;
            let (Some(mut start), Some(mut end)) = (
                onion_platform::dates::parse_date_strict(
                    &start_s.chars().take(10).collect::<String>(),
                ),
                onion_platform::dates::parse_date_strict(
                    &end_s.chars().take(10).collect::<String>(),
                ),
            ) else {
                continue;
            };
            if start < from {
                start = from;
            }
            if end > to {
                end = to;
            }
            let set = out.entry(user).or_default();
            let mut day = start;
            while day <= end {
                set.insert(day);
                let Some(next) = day.succ_opt() else {
                    break;
                };
                day = next;
            }
        }
        Ok(out)
    }
    pub async fn unfinished_tasks(
        &self,
        b: i64,
        id: i64,
        page: &Page,
    ) -> Result<(Vec<v2::UnfinishedCycleTask>, i64), Error> {
        let exists =
            sqlx::query_scalar::<_, i64>("SELECT id FROM flow_cycles WHERE id=? AND business_id=?")
                .bind(id)
                .bind(b)
                .fetch_optional(&self.0)
                .await?;
        if exists.is_none() {
            return Err(Error::NotFound);
        }
        let scope = format!(
            " FROM flow_cycle_tasks ct JOIN flow_tasks t ON t.id=ct.task_id AND t.business_id=? LEFT JOIN flow_statuses fs ON fs.id=t.status_id AND fs.project_id=t.project_id WHERE ct.cycle_id=? AND COALESCE({TASK_BUCKET},'') NOT IN ('done','cancelled')"
        );
        let total = sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT COUNT(*){scope}")))
            .bind(b)
            .bind(id)
            .fetch_one(&self.0)
            .await?;
        let tasks = sqlx::query(sqlx::AssertSqlSafe(format!(
            "SELECT t.id,t.title,COALESCE(t.archived,FALSE),COALESCE((SELECT p.title FROM flow_tasks p WHERE p.id=t.parent_task_id AND p.business_id=t.business_id),''){scope} ORDER BY ct.sort_rank,ct.added_at,ct.task_id LIMIT ? OFFSET ?"
        )))
        .bind(b)
        .bind(id)
        .bind(page.limit)
        .bind(page.offset())
        .try_map(|r: sqlx::mysql::MySqlRow| {
            Ok(v2::UnfinishedCycleTask {
                task_id: r.try_get(0)?,
                title: r.try_get(1)?,
                archived: r.try_get(2)?,
                parent_title: r.try_get(3)?,
            })
        })
        .fetch_all(&self.0)
        .await?;
        Ok((tasks, total))
    }
}
