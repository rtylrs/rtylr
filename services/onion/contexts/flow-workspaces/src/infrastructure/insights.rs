use super::Store;
use crate::domain::{
    insights::{
        cycle_burndown, round1, week_start, weekly_throughput, Burndown, MemberMinutes,
        RoadmapProject, Snapshot, Velocity, WorkloadMember, WorkloadTask, CYCLE_TIME_DAYS,
        THROUGHPUT_WEEKS, VELOCITY_CYCLES,
    },
    Page,
};
use chrono::{Days, NaiveDate, NaiveDateTime, NaiveTime, Utc};
use sqlx::{types::Json, Row};
use std::collections::{HashMap, HashSet};

const BUCKET: &str = "COALESCE(fs.bucket, CASE COALESCE(t.status,'todo') WHEN 'backlog' THEN 'backlog' WHEN 'todo' THEN 'backlog' WHEN 'in_progress' THEN 'active' WHEN 'in_review' THEN 'active' WHEN 'done' THEN 'done' WHEN 'cancelled' THEN 'cancelled' END, '')";
const PROGRESS_TASK: &str = "t.parent_task_id IS NULL AND COALESCE(t.archived, FALSE) = FALSE";

struct InsightCycle {
    id: i64,
    project_id: i64,
    name: String,
    project_name: String,
    start_date: Option<NaiveDate>,
    end_date: Option<NaiveDate>,
}

impl Store {
    async fn insights_counts(&self, workspace: i64) -> sqlx::Result<(i64, i64)> {
        let row = sqlx::query(
            "SELECT COUNT(*), COUNT(CASE WHEN status = 'done' THEN 1 END) FROM flow_tasks WHERE workspace_id = ? AND parent_task_id IS NULL",
        )
        .bind(workspace)
        .fetch_one(&self.0)
        .await?;
        Ok((row.try_get(0)?, row.try_get(1)?))
    }
    pub async fn insights_v1(&self, workspace: i64) -> sqlx::Result<Snapshot> {
        let mut snapshot = Snapshot::default();
        let (total, done) = self.insights_counts(workspace).await?;
        snapshot.total_tasks = total;
        snapshot.done_tasks = done;
        let average: Option<f64> = sqlx::query_scalar(
            "SELECT CAST(AVG(DATEDIFF(completed_at, created_at)) AS DOUBLE) FROM flow_tasks WHERE workspace_id = ? AND status = 'done' AND completed_at IS NOT NULL",
        )
        .bind(workspace)
        .fetch_one(&self.0)
        .await?;
        snapshot.cycle_time = average.map(round1).unwrap_or(0.0);
        let rows = sqlx::query_as::<_, (String, i64, i64)>(
            "SELECT COALESCE(DATE_FORMAT(DATE_SUB(MIN(day), INTERVAL WEEKDAY(MIN(day)) DAY), '%Y-%m-%d'), '') AS week_start,
       COUNT(CASE WHEN kind = 2 THEN 1 END), COUNT(*)
FROM (
    SELECT CAST(created_at AS DATETIME) AS day, 1 AS kind
    FROM flow_tasks
    WHERE flow_tasks.workspace_id = ? AND flow_tasks.created_at >= DATE_SUB(NOW(), INTERVAL 8 WEEK)
    UNION ALL
    SELECT CAST(completed_at AS DATETIME) AS day, 2 AS kind
    FROM flow_tasks
    WHERE flow_tasks.workspace_id = ? AND flow_tasks.status = 'done' AND flow_tasks.completed_at IS NOT NULL
      AND completed_at >= DATE_SUB(NOW(), INTERVAL 8 WEEK)
) events
GROUP BY YEARWEEK(day, 1)
ORDER BY week_start ASC",
        )
        .bind(workspace)
        .bind(workspace)
        .fetch_all(&self.0)
        .await?;
        for (week, completed, count) in rows {
            let rate = if count > 0 {
                completed as f64 / count as f64
            } else {
                0.0
            };
            snapshot.velocity.push(Velocity {
                cycle: week,
                completed,
                total: count,
                completion_rate: rate,
            });
        }
        let activity = sqlx::query_as::<_, (String, i64, i64)>(
            "SELECT DATE_FORMAT(day, '%Y-%m-%d') AS day,
       COUNT(CASE WHEN kind = 1 THEN 1 END),
       COUNT(CASE WHEN kind = 2 THEN 1 END)
FROM (
    SELECT CAST(created_at AS DATETIME) AS day, 1 AS kind
    FROM flow_tasks
    WHERE flow_tasks.workspace_id = ? AND flow_tasks.parent_task_id IS NULL AND flow_tasks.status != 'cancelled'
      AND flow_tasks.created_at >= DATE_SUB(CURDATE(), INTERVAL 14 DAY)
    UNION ALL
    SELECT CAST(completed_at AS DATETIME) AS day, 2 AS kind
    FROM flow_tasks
    WHERE flow_tasks.workspace_id = ? AND flow_tasks.parent_task_id IS NULL AND flow_tasks.status = 'done'
      AND flow_tasks.completed_at IS NOT NULL
      AND flow_tasks.completed_at >= DATE_SUB(CURDATE(), INTERVAL 14 DAY)
) events
GROUP BY DATE_FORMAT(day, '%Y-%m-%d')
ORDER BY day ASC",
        )
        .bind(workspace)
        .bind(workspace)
        .fetch_all(&self.0)
        .await?;
        let mut created_by_day = HashMap::new();
        let mut completed_by_day = HashMap::new();
        for (day, created, completed) in activity {
            if day.is_empty() {
                continue;
            }
            *created_by_day.entry(day.clone()).or_insert(0i64) += created;
            *completed_by_day.entry(day).or_insert(0i64) += completed;
        }
        let base: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM flow_tasks
WHERE workspace_id = ?
  AND parent_task_id IS NULL
  AND status != 'cancelled'
  AND created_at < DATE_SUB(CURDATE(), INTERVAL 14 DAY)
  AND (completed_at IS NULL OR completed_at >= DATE_SUB(CURDATE(), INTERVAL 14 DAY))",
        )
        .bind(workspace)
        .fetch_one(&self.0)
        .await?;
        let today = Utc::now().date_naive();
        let window_start = today.checked_sub_days(Days::new(14)).unwrap_or(today);
        let mut remaining = base;
        for d in 0..=14i64 {
            let day = window_start
                .checked_add_days(Days::new(d as u64))
                .unwrap_or(window_start);
            let key = day.to_string();
            remaining += created_by_day.get(&key).copied().unwrap_or(0)
                - completed_by_day.get(&key).copied().unwrap_or(0);
            if remaining < 0 {
                remaining = 0;
            }
            snapshot.burndown.push(Burndown {
                day: d as i32,
                ideal: 0.0,
                actual: remaining as f64,
            });
        }
        let scope = snapshot
            .burndown
            .first()
            .map(|point| point.actual)
            .unwrap_or(0.0);
        for d in 0..=14i64 {
            snapshot.burndown[d as usize].ideal = round1(scope * ((14 - d) as f64 / 14.0));
        }
        let members = sqlx::query_as::<_, (i64, i64)>(
            "SELECT tl.user_id, CAST(COALESCE(SUM(tl.duration_minutes), 0) AS SIGNED)
FROM flow_time_logs tl
JOIN flow_tasks t ON t.id = tl.task_id
WHERE t.workspace_id = ? AND tl.time_entry_id IS NULL
GROUP BY tl.user_id",
        )
        .bind(workspace)
        .fetch_all(&self.0)
        .await?;
        snapshot.members = members
            .into_iter()
            .map(|(user_id, minutes)| MemberMinutes { user_id, minutes })
            .collect();
        Ok(snapshot)
    }
    async fn insight_cycles(
        &self,
        business: i64,
        project_ids: &[i64],
        status: &str,
        order: &str,
        limit: i64,
    ) -> sqlx::Result<Vec<InsightCycle>> {
        let query = format!(
            "SELECT cy.id, cy.project_id, cy.name, p.name, cy.start_date, cy.end_date
FROM flow_cycles cy
JOIN flow_projects p ON p.id = cy.project_id AND p.business_id = cy.business_id
WHERE cy.business_id = ? AND cy.project_id IN (SELECT cid FROM JSON_TABLE(?,'$[*]' COLUMNS(cid BIGINT PATH '$')) j) AND cy.status = ?
ORDER BY {order}
LIMIT ?"
        );
        sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(business)
            .bind(Json(project_ids.to_vec()))
            .bind(status)
            .bind(limit)
            .try_map(|r: sqlx::mysql::MySqlRow| {
                Ok(InsightCycle {
                    id: r.try_get(0)?,
                    project_id: r.try_get(1)?,
                    name: r.try_get(2)?,
                    project_name: r.try_get(3)?,
                    start_date: r.try_get(4)?,
                    end_date: r.try_get(5)?,
                })
            })
            .fetch_all(&self.0)
            .await
    }
    async fn cycle_totals(
        &self,
        business: i64,
        cycle_ids: &[i64],
    ) -> sqlx::Result<HashMap<i64, (i64, i64)>> {
        if cycle_ids.is_empty() {
            return Ok(HashMap::new());
        }
        let query = format!(
            "SELECT ct.cycle_id,
  COUNT(CASE WHEN {BUCKET} <> 'cancelled' THEN 1 END),
  COUNT(CASE WHEN {BUCKET} = 'done' THEN 1 END)
FROM flow_cycle_tasks ct
JOIN flow_cycles cy ON cy.id = ct.cycle_id AND cy.business_id = ?
JOIN flow_tasks t ON t.id = ct.task_id AND t.business_id = cy.business_id
LEFT JOIN flow_statuses fs ON fs.id = t.status_id AND fs.project_id = t.project_id
JOIN JSON_TABLE(?,'$[*]' COLUMNS(cid BIGINT PATH '$')) j ON j.cid = ct.cycle_id
WHERE COALESCE(t.archived, FALSE) = FALSE
GROUP BY ct.cycle_id"
        );
        let rows = sqlx::query_as::<_, (i64, i64, i64)>(sqlx::AssertSqlSafe(query.as_str()))
            .bind(business)
            .bind(Json(cycle_ids.to_vec()))
            .fetch_all(&self.0)
            .await?;
        Ok(rows
            .into_iter()
            .map(|(id, scope, completed)| (id, (scope, completed)))
            .collect())
    }
    async fn insights_v2_velocity(
        &self,
        business: i64,
        project_ids: &[i64],
    ) -> sqlx::Result<Vec<Velocity>> {
        let cycles = self
            .insight_cycles(
                business,
                project_ids,
                "completed",
                "COALESCE(cy.completed_at, cy.end_date) DESC, cy.id DESC",
                VELOCITY_CYCLES as i64,
            )
            .await?;
        if cycles.is_empty() {
            return Ok(vec![]);
        }
        let ids = cycles.iter().map(|c| c.id).collect::<Vec<_>>();
        let totals = self.cycle_totals(business, &ids).await?;
        let left_open: HashMap<i64, i64> = sqlx::query_as::<_, (i64, i64)>(
            "SELECT co.cycle_id, COUNT(DISTINCT co.task_id)
FROM flow_cycle_carryovers co
JOIN flow_tasks t ON t.id = co.task_id AND t.business_id = co.business_id
JOIN JSON_TABLE(?,'$[*]' COLUMNS(cid BIGINT PATH '$')) j ON j.cid = co.cycle_id
WHERE co.business_id = ? AND co.decision IN ('move', 'backlog') AND COALESCE(t.archived, FALSE) = FALSE
GROUP BY co.cycle_id",
        )
        .bind(Json(ids))
        .bind(business)
        .fetch_all(&self.0)
        .await?
        .into_iter()
        .collect::<HashMap<_, _>>();
        let projects = cycles
            .iter()
            .map(|cycle| cycle.project_id)
            .collect::<HashSet<_>>();
        let mut points = Vec::with_capacity(cycles.len());
        for cycle in cycles.iter().rev() {
            let (scope, completed) = totals.get(&cycle.id).copied().unwrap_or((0, 0));
            let total = scope + left_open.get(&cycle.id).copied().unwrap_or(0);
            let rate = if total > 0 {
                (completed as f64 / total as f64 * 1000.0).round() / 10.0
            } else {
                0.0
            };
            let label = if projects.len() > 1 {
                format!("{} · {}", cycle.project_name, cycle.name)
            } else {
                cycle.name.clone()
            };
            points.push(Velocity {
                cycle: label,
                completed,
                total,
                completion_rate: rate,
            });
        }
        Ok(points)
    }
    async fn cycle_scope_completions(
        &self,
        business: i64,
        cycle_id: i64,
    ) -> sqlx::Result<Vec<Option<NaiveDateTime>>> {
        let query = format!(
            "SELECT CASE WHEN {BUCKET} = 'done' THEN DATE_FORMAT(t.completed_at, '%Y-%m-%d %H:%i:%s') END
FROM flow_cycle_tasks ct
JOIN flow_cycles cy ON cy.id = ct.cycle_id AND cy.business_id = ?
JOIN flow_tasks t ON t.id = ct.task_id AND t.business_id = cy.business_id
LEFT JOIN flow_statuses fs ON fs.id = t.status_id AND fs.project_id = t.project_id
WHERE ct.cycle_id = ? AND COALESCE(t.archived, FALSE) = FALSE
  AND COALESCE({BUCKET}, '') <> 'cancelled'"
        );
        let rows = sqlx::query_scalar::<_, Option<String>>(sqlx::AssertSqlSafe(query.as_str()))
            .bind(business)
            .bind(cycle_id)
            .fetch_all(&self.0)
            .await?;
        Ok(rows
            .into_iter()
            .map(|raw| {
                raw.and_then(|text| NaiveDateTime::parse_from_str(&text, "%Y-%m-%d %H:%M:%S").ok())
            })
            .collect())
    }
    /// The project that holds the business's CRM follow-ups, once it has one.
    pub async fn follow_ups_project(&self, business: i64) -> sqlx::Result<Option<i64>> {
        sqlx::query_scalar("SELECT id FROM flow_projects WHERE business_id=? AND system_key=?")
            .bind(business)
            .bind(onion_follow_ups::PROJECT_KEY)
            .fetch_optional(&self.0)
            .await
    }
    pub async fn insights_v2(
        &self,
        business: i64,
        project_ids: &[i64],
        now: NaiveDateTime,
        today: NaiveDate,
    ) -> sqlx::Result<Snapshot> {
        let mut snapshot = Snapshot::default();
        if project_ids.is_empty() {
            return Ok(snapshot);
        }
        // CRM follow-ups are not project work, so they say nothing about delivery.
        let follow_ups = self.follow_ups_project(business).await?;
        let delivering: Vec<_> = project_ids
            .iter()
            .filter(|id| Some(**id) != follow_ups)
            .collect();
        let since = week_start(now.date())
            .checked_sub_days(Days::new((7 * (THROUGHPUT_WEEKS as i64 - 1)) as u64))
            .unwrap_or(now.date())
            .and_time(NaiveTime::MIN);
        let throughput_query = format!(
            "SELECT DATE_FORMAT(t.completed_at, '%Y-%m-%d'), COUNT(*)
FROM flow_tasks t
LEFT JOIN flow_statuses fs ON fs.id = t.status_id AND fs.project_id = t.project_id
WHERE t.business_id = ? AND t.project_id IN (SELECT cid FROM JSON_TABLE(?,'$[*]' COLUMNS(cid BIGINT PATH '$')) j) AND {PROGRESS_TASK}
  AND {BUCKET} = 'done' AND t.completed_at >= ?
GROUP BY DATE_FORMAT(t.completed_at, '%Y-%m-%d')"
        );
        let rows = sqlx::query_as::<_, (Option<String>, i64)>(sqlx::AssertSqlSafe(
            throughput_query.as_str(),
        ))
        .bind(business)
        .bind(Json(&delivering))
        .bind(since)
        .fetch_all(&self.0)
        .await?;
        let by_day = rows
            .into_iter()
            .filter_map(|(day, count)| day.map(|day| (day, count)))
            .collect::<HashMap<_, _>>();
        snapshot.throughput = weekly_throughput(&by_day, today, THROUGHPUT_WEEKS);
        let cutoff = now - chrono::Duration::days(CYCLE_TIME_DAYS);
        let cycle_time_query = format!(
            "SELECT CAST(AVG(TIMESTAMPDIFF(SECOND, t.created_at, t.completed_at)) AS DOUBLE)
FROM flow_tasks t
LEFT JOIN flow_statuses fs ON fs.id = t.status_id AND fs.project_id = t.project_id
WHERE t.business_id = ? AND t.project_id IN (SELECT cid FROM JSON_TABLE(?,'$[*]' COLUMNS(cid BIGINT PATH '$')) j) AND {PROGRESS_TASK}
  AND {BUCKET} = 'done' AND t.completed_at >= ? AND t.completed_at >= t.created_at"
        );
        let average: Option<f64> =
            sqlx::query_scalar(sqlx::AssertSqlSafe(cycle_time_query.as_str()))
                .bind(business)
                .bind(Json(&delivering))
                .bind(cutoff)
                .fetch_one(&self.0)
                .await?;
        snapshot.cycle_time = round1(average.unwrap_or(0.0) / 86400.0);
        snapshot.velocity = self.insights_v2_velocity(business, project_ids).await?;
        let active = self
            .insight_cycles(
                business,
                project_ids,
                "active",
                "cy.start_date DESC, cy.id DESC",
                project_ids.len() as i64,
            )
            .await?;
        if !active.is_empty() {
            let ids = active.iter().map(|cycle| cycle.id).collect::<Vec<_>>();
            let totals = self.cycle_totals(business, &ids).await?;
            let mut chosen: Option<&InsightCycle> = None;
            let mut chosen_scope = -1i64;
            for cycle in &active {
                let scope = totals.get(&cycle.id).map(|v| v.0).unwrap_or(0);
                if chosen.is_none() || scope > chosen_scope {
                    chosen = Some(cycle);
                    chosen_scope = scope;
                }
            }
            if let Some(chosen) = chosen {
                let completions = self.cycle_scope_completions(business, chosen.id).await?;
                snapshot.burndown =
                    cycle_burndown(chosen.start_date, chosen.end_date, today, &completions);
            }
        }
        let members = sqlx::query_as::<_, (i64, i64)>(
            "SELECT tl.user_id, CAST(COALESCE(SUM(tl.duration_minutes), 0) AS SIGNED)
FROM flow_time_logs tl
JOIN flow_tasks t ON t.id = tl.task_id
WHERE t.business_id = ? AND t.project_id IN (SELECT cid FROM JSON_TABLE(?,'$[*]' COLUMNS(cid BIGINT PATH '$')) j) AND tl.time_entry_id IS NULL
GROUP BY tl.user_id",
        )
        .bind(business)
        .bind(Json(project_ids.to_vec()))
        .fetch_all(&self.0)
        .await?;
        snapshot.members = members
            .into_iter()
            .map(|(user_id, minutes)| MemberMinutes { user_id, minutes })
            .collect();
        Ok(snapshot)
    }
    /// Work-day minutes per person, on tasks of the workspace or of the given projects.
    pub async fn workday_minutes(
        &self,
        business: i64,
        workspace: Option<i64>,
        project_ids: &[i64],
    ) -> sqlx::Result<Vec<(i64, i64)>> {
        let scope = if workspace.is_some() {
            "t.workspace_id = ?"
        } else if project_ids.is_empty() {
            return Ok(vec![]);
        } else {
            "t.business_id = ? AND t.project_id IN (SELECT cid FROM JSON_TABLE(?,'$[*]' COLUMNS(cid BIGINT PATH '$')) j)"
        };
        let sql = format!(
            "SELECT e.employee_id, CAST(COALESCE(SUM(e.duration_minutes), 0) AS SIGNED)
FROM hr_time_entries e
JOIN flow_tasks t ON t.id = e.task_id
WHERE e.business_id = ? AND e.source = 'flow' AND {scope}
GROUP BY e.employee_id"
        );
        let mut query = sqlx::query_as::<_, (i64, i64)>(sqlx::AssertSqlSafe(sql.as_str()))
            .bind(business)
            .bind(workspace.unwrap_or(business));
        if workspace.is_none() {
            query = query.bind(Json(project_ids));
        }
        let rows = query.fetch_all(&self.0).await?;
        if rows.is_empty() {
            return Ok(vec![]);
        }
        let employees = rows
            .iter()
            .map(|(employee, _)| *employee)
            .collect::<Vec<_>>();
        let mapping: HashMap<i64, i64> = sqlx::query_as::<_, (i64, i64)>(
            "SELECT id, COALESCE(user_id,0) FROM hr_employees WHERE business_id = ? AND id IN (SELECT eid FROM JSON_TABLE(?,'$[*]' COLUMNS(eid BIGINT PATH '$')) j)",
        )
        .bind(business)
        .bind(Json(employees))
        .fetch_all(&self.0)
        .await
        .unwrap_or_default()
        .into_iter()
        .collect::<HashMap<_, _>>();
        Ok(rows
            .into_iter()
            .map(|(employee, minutes)| {
                let user = mapping
                    .get(&employee)
                    .copied()
                    .filter(|user| *user > 0)
                    .unwrap_or(employee);
                (user, minutes)
            })
            .collect())
    }
    pub async fn legacy_insights_roadmap(
        &self,
        workspace: i64,
        page: &Page,
    ) -> sqlx::Result<(Vec<RoadmapProject>, i64)> {
        let total: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM flow_projects WHERE workspace_id = ? AND status != 'archived'",
        )
        .bind(workspace)
        .fetch_one(&self.0)
        .await?;
        let rows=sqlx::query("SELECT p.id, p.workspace_id, p.name, COALESCE(p.color,''), COALESCE(p.description,''),
  COALESCE(DATE_FORMAT(p.start_date,'%Y-%m-%d'), ''), COALESCE(DATE_FORMAT(p.due_date,'%Y-%m-%d'), ''),
  (SELECT COUNT(CASE WHEN COALESCE(s.bucket, t.status, 'todo') <> 'cancelled' THEN 1 END) FROM flow_tasks t LEFT JOIN flow_statuses s ON s.id=t.status_id AND s.project_id=t.project_id WHERE t.project_id=p.id AND t.parent_task_id IS NULL AND COALESCE(t.archived,FALSE)=FALSE),
  (SELECT COUNT(CASE WHEN COALESCE(s.bucket, t.status) = 'done' THEN 1 END) FROM flow_tasks t LEFT JOIN flow_statuses s ON s.id=t.status_id AND s.project_id=t.project_id WHERE t.project_id=p.id AND t.parent_task_id IS NULL AND COALESCE(t.archived,FALSE)=FALSE)
FROM flow_projects p
WHERE p.workspace_id = ? AND p.status != 'archived'
ORDER BY p.start_date ASC, p.created_at ASC
LIMIT ? OFFSET ?")
            .bind(workspace)
            .bind(page.limit)
            .bind(page.offset().min(i32::MAX.into()))
            .try_map(|r:sqlx::mysql::MySqlRow|Ok(RoadmapProject{id:r.try_get(0)?,workspace_id:r.try_get(1)?,name:r.try_get(2)?,color:r.try_get(3)?,description:r.try_get(4)?,start_date:r.try_get(5)?,target_date:r.try_get(6)?,task_count:r.try_get(7)?,done_count:r.try_get(8)?}))
            .fetch_all(&self.0)
            .await?;
        Ok((rows, total))
    }
    pub async fn team_workload(
        &self,
        workspace: i64,
        page: &Page,
    ) -> sqlx::Result<(Vec<WorkloadMember>, i64)> {
        let total: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM flow_workspace_members WHERE workspace_id = ?",
        )
        .bind(workspace)
        .fetch_one(&self.0)
        .await?;
        let rows = sqlx::query_as::<_, (i64, i64)>(
            "SELECT wm.user_id, COUNT(t.id)
FROM flow_workspace_members wm
JOIN flow_workspaces w ON w.id = wm.workspace_id
LEFT JOIN flow_tasks t ON t.assignee_id = wm.user_id AND t.workspace_id = ? AND t.status NOT IN ('done', 'cancelled') AND t.parent_task_id IS NULL
WHERE wm.workspace_id = ?
GROUP BY wm.user_id, w.business_id
ORDER BY COUNT(t.id) DESC
LIMIT ? OFFSET ?",
        )
        .bind(workspace)
        .bind(workspace)
        .bind(page.limit)
        .bind(page.offset().min(i32::MAX.into()))
        .fetch_all(&self.0)
        .await?;
        Ok((
            rows.into_iter()
                .map(|(user_id, task_count)| WorkloadMember {
                    user_id,
                    task_count,
                })
                .collect(),
            total,
        ))
    }
    /// Up to ten open tasks for each person, keyed by assignee.
    pub async fn workload_tasks(
        &self,
        workspace: i64,
        users: &[i64],
    ) -> sqlx::Result<HashMap<i64, Vec<WorkloadTask>>> {
        let mut tasks = HashMap::<i64, Vec<WorkloadTask>>::new();
        if users.is_empty() {
            return Ok(tasks);
        }
        let rows = sqlx::query(
            "SELECT id, title, COALESCE(status,''), COALESCE(priority,''), COALESCE(DATE_FORMAT(due_date,'%Y-%m-%d'), ''), assignee_id
FROM (SELECT t.id, t.title, t.status, t.priority, t.due_date, t.assignee_id,
  ROW_NUMBER() OVER (PARTITION BY t.assignee_id ORDER BY t.priority DESC, t.due_date ASC, t.id ASC) AS seq
  FROM flow_tasks t JOIN JSON_TABLE(?,'$[*]' COLUMNS(uid BIGINT PATH '$')) j ON j.uid = t.assignee_id
  WHERE t.workspace_id = ? AND t.status NOT IN ('done', 'cancelled') AND t.parent_task_id IS NULL) ranked
WHERE seq <= 10
ORDER BY assignee_id, seq",
        )
        .bind(Json(users))
        .bind(workspace)
        .fetch_all(&self.0)
        .await?;
        for r in rows {
            tasks.entry(r.try_get(5)?).or_default().push(WorkloadTask {
                id: r.try_get(0)?,
                title: r.try_get(1)?,
                status: r.try_get(2)?,
                priority: r.try_get(3)?,
                due_date: r.try_get(4)?,
            });
        }
        Ok(tasks)
    }
}
