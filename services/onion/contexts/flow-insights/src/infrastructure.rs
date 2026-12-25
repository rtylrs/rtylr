mod projects;
use crate::domain::*;
use chrono::NaiveDateTime;
pub use projects::MANAGED;
pub struct Reader<'a>(pub &'a sqlx::MySqlPool);
/// All logged time since a date: time logged on a task, plus My day and timesheet lines.
/// A task log that made its own time entry is counted once, through that entry.
/// Binds: business, since, business, since.
const WORKED: &str = "SELECT t.project_id,l.logged_at at,l.duration_minutes minutes
    FROM flow_time_logs l JOIN flow_tasks t ON t.id=l.task_id
    WHERE t.business_id=? AND l.time_entry_id IS NULL AND l.logged_at>=?
    UNION ALL SELECT COALESCE(NULLIF(e.project_id,0),t.project_id),CAST(e.date AS DATETIME),e.duration_minutes
    FROM hr_time_entries e LEFT JOIN flow_tasks t ON t.id=e.task_id AND t.business_id=e.business_id
    WHERE e.business_id=? AND e.status<>'rejected' AND e.date>=?";
/// Leaves out the CRM follow-ups, which are not project work. Binds: business.
const PROJECT_WORK: &str =
    "project_id NOT IN (SELECT id FROM flow_projects WHERE business_id=? AND system_key='crm_follow_ups')";
impl Reader<'_> {
    pub async fn delivery(&self, b: i64) -> sqlx::Result<Delivery> {
        let (total,completed,overdue,active,cycle_days,this_week,last_week)=sqlx::query_as(sqlx::AssertSqlSafe(format!("SELECT COUNT(*),COUNT(IF(status='done',1,NULL)),
            COUNT(IF(status NOT IN ('done','cancelled') AND due_date<CURDATE(),1,NULL)),
            COUNT(IF(status='in_progress' AND created_at>=DATE_SUB(UTC_TIMESTAMP(),INTERVAL 12 MONTH),1,NULL)),
            CAST(COALESCE(AVG(IF(status='done',DATEDIFF(completed_at,created_at),NULL)),0) AS DOUBLE),
            COUNT(IF(status='done' AND completed_at>=monday AND completed_at<monday+INTERVAL 7 DAY,1,NULL)),
            COUNT(IF(status='done' AND completed_at>=monday-INTERVAL 7 DAY AND completed_at<monday,1,NULL))
            FROM flow_tasks CROSS JOIN (SELECT DATE_SUB(CURDATE(),INTERVAL WEEKDAY(CURDATE()) DAY) monday) week_bounds WHERE business_id=? AND {PROJECT_WORK}"))).bind(b).bind(b).fetch_one(self.0).await?;
        Ok(Delivery {
            total,
            completed,
            overdue,
            active,
            cycle_days,
            this_week,
            last_week,
        })
    }
    pub async fn workload(&self, b: i64) -> sqlx::Result<Vec<Workload>> {
        let rows=sqlx::query_as::<_,(i64,i64,i64,i64,i64)>(sqlx::AssertSqlSafe(format!("SELECT assignee_id,COUNT(*),COUNT(IF(status='done',1,NULL)),COUNT(IF(status='in_progress',1,NULL)),
            COUNT(IF(status NOT IN ('done','cancelled') AND due_date<CURDATE(),1,NULL)) FROM flow_tasks
            WHERE business_id=? AND created_at>=DATE_SUB(UTC_TIMESTAMP(),INTERVAL 12 MONTH) AND assignee_id IS NOT NULL AND {PROJECT_WORK} GROUP BY assignee_id"))).bind(b).bind(b).fetch_all(self.0).await?;
        Ok(rows
            .into_iter()
            .map(|(user_id, total, completed, active, overdue)| Workload {
                user_id,
                total,
                completed,
                active,
                overdue,
            })
            .collect())
    }
    pub async fn public_roadmap(&self, b: i64) -> sqlx::Result<Vec<Project>> {
        let rows=sqlx::query_as::<_,(i64,String,String,String,String,i64,i64)>("SELECT p.id,p.name,p.status,COALESCE(DATE_FORMAT(p.start_date,'%Y-%m-%d'),''),COALESCE(DATE_FORMAT(p.due_date,'%Y-%m-%d'),''),
            COUNT(IF(t.id IS NOT NULL AND COALESCE(s.bucket,t.status,'todo')<>'cancelled',1,NULL)),COUNT(IF(COALESCE(s.bucket,t.status)='done',1,NULL))
            FROM flow_projects p LEFT JOIN flow_tasks t ON t.project_id=p.id AND t.business_id=p.business_id AND t.parent_task_id IS NULL AND COALESCE(t.archived,0)=0 AND t.created_at>=DATE_SUB(UTC_TIMESTAMP(),INTERVAL 12 MONTH)
            LEFT JOIN flow_statuses s ON s.id=t.status_id AND s.project_id=t.project_id
            WHERE p.business_id=? AND BINARY p.visibility='public' AND p.status<>'archived'
            GROUP BY p.id,p.name,p.status,p.start_date,p.due_date,p.created_at ORDER BY p.created_at").bind(b).fetch_all(self.0).await?;
        Ok(rows
            .into_iter()
            .map(|(id, name, status, start, due, total, done)| Project {
                id,
                name,
                status,
                start,
                due,
                total,
                done,
            })
            .collect())
    }
    pub async fn logged(
        &self,
        b: i64,
        [(start, end), (a, z)]: [(NaiveDateTime, NaiveDateTime); 2],
    ) -> sqlx::Result<Vec<Logged>> {
        // Rows with no project, or a deleted one, come back as project 0.
        let sql = format!(
            "SELECT COALESCE(p.id,0) project,COALESCE(p.name,''),COALESCE(p.visibility,''),COALESCE(p.status,''),
            CAST(COALESCE(SUM(IF(w.at BETWEEN ? AND ?,w.minutes,0)),0) AS SIGNED) minutes,
            CAST(COALESCE(SUM(IF(w.at BETWEEN ? AND ?,w.minutes,0)),0) AS SIGNED)
            FROM ({WORKED}) w LEFT JOIN flow_projects p ON p.id=w.project_id AND p.business_id=?
            WHERE w.at BETWEEN ? AND ? OR w.at BETWEEN ? AND ?
            GROUP BY p.id,p.name,p.visibility,p.status ORDER BY minutes DESC,project"
        );
        let rows = sqlx::query_as::<_, (i64, String, String, String, i64, i64)>(
            sqlx::AssertSqlSafe(sql.as_str()),
        )
        .bind(start)
        .bind(end)
        .bind(a)
        .bind(z)
        .bind(b)
        .bind(a.min(start))
        .bind(b)
        .bind(a.min(start).date())
        .bind(b)
        .bind(start)
        .bind(end)
        .bind(a)
        .bind(z)
        .fetch_all(self.0)
        .await?;
        Ok(rows
            .into_iter()
            .map(
                |(project_id, name, visibility, status, minutes, prior_minutes)| Logged {
                    project_id,
                    name,
                    public: visibility == "public" && status != "archived",
                    minutes,
                    prior_minutes,
                },
            )
            .collect())
    }
}
