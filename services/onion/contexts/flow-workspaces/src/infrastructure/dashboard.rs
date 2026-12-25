use super::Store;
use chrono::{Datelike, Days, Utc};
use sqlx::Row;
use voxie_contracts::contracts::flow::{
    dashboard::v1::types::GetFlowDashboardResponse, task::v1::types::Task,
};

const ASSIGNED:&str=" FROM flow_tasks t LEFT JOIN flow_projects p ON p.id=t.project_id
            WHERE t.business_id=? AND t.assignee_id=? AND (? IS NULL OR t.workspace_id=?) AND t.parent_task_id IS NULL AND p.archived_at IS NULL
            AND (t.status NOT IN ('done','cancelled') OR (t.status='done' AND t.completed_at>=?))";
impl Store {
    pub async fn assigned_ids(
        &self,
        b: i64,
        user: i64,
        page: &super::Page,
    ) -> sqlx::Result<(Vec<i64>, i64)> {
        let cutoff = (Utc::now() - Days::new(14)).naive_utc();
        let count = format!("SELECT COUNT(*){ASSIGNED}");
        let total = sqlx::query_scalar(sqlx::AssertSqlSafe(count.as_str()))
            .bind(b)
            .bind(user)
            .bind(None::<i64>)
            .bind(None::<i64>)
            .bind(cutoff)
            .fetch_one(&self.0);
        let page_sql = format!("SELECT t.id{ASSIGNED} ORDER BY t.due_date IS NULL,t.due_date,t.created_at DESC LIMIT ? OFFSET ?");
        let ids = sqlx::query_scalar(sqlx::AssertSqlSafe(page_sql.as_str()))
            .bind(b)
            .bind(user)
            .bind(None::<i64>)
            .bind(None::<i64>)
            .bind(cutoff)
            .bind(page.limit)
            .bind(page.offset())
            .fetch_all(&self.0);
        let (total, ids) = tokio::try_join!(total, ids)?;
        Ok((ids, total))
    }
    pub async fn dashboard(
        &self,
        b: i64,
        user: i64,
        w: Option<i64>,
    ) -> sqlx::Result<GetFlowDashboardResponse> {
        let today = Utc::now().date_naive();
        let monday = today - Days::new(today.weekday().num_days_from_monday().into());
        let (open_tasks, in_progress_tasks, completed_this_week, overdue_tasks) = sqlx::query_as(
            "SELECT COUNT(IF(status='todo',1,NULL)),COUNT(IF(status='in_progress',1,NULL)),
            COUNT(IF(status='done' AND completed_at>=? AND completed_at<?,1,NULL)),
            COUNT(IF(status NOT IN ('done','cancelled') AND due_date<NOW(),1,NULL))
            FROM flow_tasks WHERE business_id=? AND (? IS NULL OR workspace_id=?)
            AND project_id NOT IN (SELECT id FROM flow_projects WHERE business_id=? AND system_key=?)",
        )
        .bind(monday)
        .bind(monday + Days::new(7))
        .bind(b)
        .bind(w)
        .bind(w)
        .bind(b)
        .bind(onion_follow_ups::PROJECT_KEY)
        .fetch_one(&self.0)
        .await?;
        let (my_tasks, _) = self.assigned_tasks(b, user, w, 500, 0).await?;
        Ok(GetFlowDashboardResponse {
            open_tasks,
            in_progress_tasks,
            completed_this_week,
            overdue_tasks,
            my_tasks,
        })
    }
    pub async fn assigned_tasks(
        &self,
        b: i64,
        user: i64,
        w: Option<i64>,
        limit: i64,
        offset: i64,
    ) -> sqlx::Result<(Vec<Task>, i64)> {
        let cutoff = (Utc::now() - Days::new(14)).naive_utc();
        let count = format!("SELECT COUNT(*){ASSIGNED}");
        let total = sqlx::query_scalar(sqlx::AssertSqlSafe(count.as_str()))
            .bind(b)
            .bind(user)
            .bind(w)
            .bind(w)
            .bind(cutoff)
            .fetch_one(&self.0)
            .await?;
        let tasks=sqlx::query(sqlx::AssertSqlSafe(format!("SELECT t.id,t.project_id,t.workspace_id,t.owner_id,t.title,COALESCE(t.description,''),COALESCE(t.status,'todo'),COALESCE(t.priority,'none'),t.assignee_id,t.reporter_id,
            DATE_FORMAT(t.due_date,'%Y-%m-%dT%H:%i:%sZ'),DATE_FORMAT(t.start_date,'%Y-%m-%dT%H:%i:%sZ'),DATE_FORMAT(t.completed_at,'%Y-%m-%dT%H:%i:%sZ'),
            CAST(t.estimated_hours AS DOUBLE),CAST(t.actual_hours AS DOUBLE),t.sort_order,t.labels,DATE_FORMAT(t.created_at,'%Y-%m-%dT%H:%i:%sZ'),DATE_FORMAT(t.updated_at,'%Y-%m-%dT%H:%i:%sZ'),
            COALESCE(p.name,''),COALESCE(p.color,''),(SELECT COUNT(*) FROM flow_tasks st WHERE st.parent_task_id=t.id),t.section_id,t.archived
            {ASSIGNED} ORDER BY t.due_date IS NULL,t.due_date,t.created_at DESC LIMIT ? OFFSET ?")))
            .bind(b).bind(user).bind(w).bind(w).bind(cutoff).bind(limit).bind(offset)
            .try_map(|r:sqlx::mysql::MySqlRow|{
                let id:i64=r.try_get(0)?;
                Ok(Task{id,identifier:format!("T-{id}"),project_id:r.try_get(1)?,workspace_id:r.try_get(2)?,owner_id:r.try_get(3)?,title:r.try_get(4)?,description:r.try_get(5)?,status:r.try_get(6)?,priority:r.try_get(7)?,assignee_id:r.try_get(8)?,reporter_id:r.try_get(9)?,due_date:r.try_get(10)?,start_date:r.try_get(11)?,completed_at:r.try_get(12)?,estimated_hours:r.try_get(13)?,actual_hours:r.try_get(14)?,sort_order:r.try_get::<i32,_>(15)?.into(),labels:r.try_get::<Option<sqlx::types::Json<Vec<i64>>>,_>(16)?.map(|v|v.0).unwrap_or_default(),created_at:r.try_get(17)?,updated_at:r.try_get(18)?,project_name:r.try_get(19)?,project_color:r.try_get(20)?,subtask_count:r.try_get::<i64,_>(21)? as i32,section_id:r.try_get(22)?,archived:r.try_get::<Option<bool>,_>(23)?.unwrap_or(false),..Default::default()})
            }).fetch_all(&self.0).await?;
        Ok((tasks, total))
    }
}
