use super::Store;
use sqlx::Row;
use voxie_contracts::contracts::flow::task::v2::types::EpicRollup;
impl Store {
    pub async fn subtasks(
        &self,
        b: i64,
        id: i64,
        page: &super::Page,
    ) -> sqlx::Result<(
        Vec<voxie_contracts::contracts::flow::task::v2::types::TaskPayloadCompact>,
        i64,
    )> {
        use voxie_contracts::contracts::flow::task::v2::types::TaskPayloadCompact;
        let scope = " FROM flow_tasks WHERE business_id=? AND (parent_task_id=? OR epic_id=?)";
        let total = sqlx::query_scalar(&format!("SELECT COUNT(*){scope}"))
            .bind(b)
            .bind(id)
            .bind(id)
            .fetch_one(&self.0)
            .await?;
        let rows=sqlx::query(&format!("SELECT id,title,COALESCE(status,'todo'),COALESCE(priority,'none'),COALESCE(DATE_FORMAT(due_date,'%Y-%m-%d'),''),COALESCE(DATE_FORMAT(created_at,'%Y-%m-%dT%H:%i:%sZ'),'0001-01-01T00:00:00Z'){scope} ORDER BY sort_order,created_at LIMIT ? OFFSET ?"))
            .bind(b).bind(id).bind(id).bind(page.limit).bind(page.offset().min(i32::MAX.into())).try_map(|r:sqlx::mysql::MySqlRow|Ok(TaskPayloadCompact{id:r.try_get(0)?,title:r.try_get(1)?,status:r.try_get(2)?,priority:r.try_get(3)?,due_date:r.try_get(4)?,created_at:r.try_get(5)?})).fetch_all(&self.0).await?;
        Ok((rows, total))
    }
    pub async fn epic_rollups(&self, b: i64, p: i64) -> sqlx::Result<Vec<EpicRollup>> {
        sqlx::query("WITH epics AS (
          SELECT id,title,epic_color,status,sort_order,created_at FROM flow_tasks
          WHERE project_id=? AND business_id=? AND task_type='epic' AND NOT COALESCE(archived,FALSE)
          ORDER BY sort_order,created_at,id LIMIT 500
        ), children AS (
          SELECT e.id epic,c.id task,COALESCE(c.effort_minutes,ROUND(c.estimated_hours*60),0) estimate,
          COALESCE(s.bucket,CASE COALESCE(c.status,'todo') WHEN 'todo' THEN 'backlog' WHEN 'backlog' THEN 'backlog'
          WHEN 'in_progress' THEN 'active' WHEN 'in_review' THEN 'active' WHEN 'done' THEN 'done' WHEN 'cancelled' THEN 'cancelled' END) bucket
          FROM epics e LEFT JOIN flow_tasks c ON c.epic_id=e.id AND c.business_id=? AND c.parent_task_id IS NULL AND NOT COALESCE(c.archived,FALSE)
          LEFT JOIN flow_statuses s ON s.id=c.status_id AND s.business_id=c.business_id
        ), logged AS (
          SELECT x.epic,SUM(l.duration_minutes) minutes FROM (
            SELECT epic,task FROM children UNION ALL SELECT c.epic,t.id FROM children c
            JOIN flow_tasks t ON t.parent_task_id=c.task AND t.business_id=? AND NOT COALESCE(t.archived,FALSE)
          ) x JOIN flow_time_logs l ON l.task_id=x.task GROUP BY x.epic
        )
        SELECT e.id,e.title,COALESCE(e.epic_color,''),COALESCE(e.status,'todo'),COUNT(c.task),
          COUNT(IF(c.bucket='backlog',1,NULL)),COUNT(IF(c.bucket='active',1,NULL)),COUNT(IF(c.bucket='done',1,NULL)),COUNT(IF(c.bucket='cancelled',1,NULL)),
          CAST(SUM(c.estimate) AS SIGNED),CAST(SUM(IF(c.bucket='done',c.estimate,0)) AS SIGNED),CAST(COALESCE(MAX(l.minutes),0) AS SIGNED)
        FROM epics e JOIN children c ON c.epic=e.id LEFT JOIN logged l ON l.epic=e.id
        GROUP BY e.id,e.title,e.epic_color,e.status,e.sort_order,e.created_at ORDER BY e.sort_order,e.created_at,e.id")
        .bind(p).bind(b).bind(b).bind(b).try_map(|r:sqlx::mysql::MySqlRow|{
            let count=|i:usize|r.try_get::<i64,_>(i).map(|n|n.clamp(i32::MIN.into(),i32::MAX.into()) as i32);
            let epic_id=r.try_get(0)?;
            Ok(EpicRollup{epic_id,identifier:format!("T-{epic_id}"),title:r.try_get(1)?,color:r.try_get(2)?,status:r.try_get(3)?,total_tasks:count(4)?,backlog_tasks:count(5)?,active_tasks:count(6)?,done_tasks:count(7)?,cancelled_tasks:count(8)?,estimate_minutes:count(9)?,done_estimate_minutes:count(10)?,logged_minutes:count(11)?})
        }).fetch_all(&self.0).await
    }
}
