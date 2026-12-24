mod projects;
use crate::domain::*;
use chrono::NaiveDateTime;
pub use projects::MANAGED;
pub struct Reader<'a>(pub &'a sqlx::MySqlPool);
impl Reader<'_> {
    pub async fn delivery(&self, b: i64) -> sqlx::Result<Delivery> {
        let (total,completed,overdue,active,cycle_days,this_week,last_week)=sqlx::query_as("SELECT COUNT(*),COUNT(IF(status='done',1,NULL)),
            COUNT(IF(status NOT IN ('done','cancelled') AND due_date<CURDATE(),1,NULL)),
            COUNT(IF(status='in_progress' AND created_at>=DATE_SUB(UTC_TIMESTAMP(),INTERVAL 12 MONTH),1,NULL)),
            CAST(COALESCE(AVG(IF(status='done' AND project_id NOT IN (SELECT id FROM flow_projects WHERE business_id=? AND system_key='crm_follow_ups'),DATEDIFF(completed_at,created_at),NULL)),0) AS DOUBLE),
            COUNT(IF(status='done' AND completed_at>=monday AND completed_at<monday+INTERVAL 7 DAY,1,NULL)),
            COUNT(IF(status='done' AND completed_at>=monday-INTERVAL 7 DAY AND completed_at<monday,1,NULL))
            FROM flow_tasks CROSS JOIN (SELECT DATE_SUB(CURDATE(),INTERVAL WEEKDAY(CURDATE()) DAY) monday) week_bounds WHERE business_id=?").bind(b).bind(b).fetch_one(self.0).await?;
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
        let rows=sqlx::query_as::<_,(i64,i64,i64,i64,i64)>("SELECT assignee_id,COUNT(*),COUNT(IF(status='done',1,NULL)),COUNT(IF(status='in_progress',1,NULL)),
            COUNT(IF(status NOT IN ('done','cancelled') AND due_date<CURDATE(),1,NULL)) FROM flow_tasks
            WHERE business_id=? AND created_at>=DATE_SUB(UTC_TIMESTAMP(),INTERVAL 12 MONTH) AND assignee_id IS NOT NULL GROUP BY assignee_id").bind(b).fetch_all(self.0).await?;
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
        let rows=sqlx::query_as::<_,(i64,String,String,String,i64,i64)>("SELECT p.id,p.name,p.visibility,p.status,
            CAST(COALESCE(SUM(IF(l.logged_at BETWEEN ? AND ?,l.duration_minutes,0)),0) AS SIGNED) minutes,
            CAST(COALESCE(SUM(IF(l.logged_at BETWEEN ? AND ?,l.duration_minutes,0)),0) AS SIGNED)
            FROM flow_time_logs l JOIN flow_tasks t ON t.id=l.task_id JOIN flow_projects p ON p.id=t.project_id
            WHERE t.business_id=? AND p.business_id=? AND l.time_entry_id IS NULL AND (l.logged_at BETWEEN ? AND ? OR l.logged_at BETWEEN ? AND ?)
            GROUP BY p.id,p.name,p.visibility,p.status ORDER BY minutes DESC,p.id").bind(start).bind(end).bind(a).bind(z).bind(b).bind(b).bind(start).bind(end).bind(a).bind(z).fetch_all(self.0).await?;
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
