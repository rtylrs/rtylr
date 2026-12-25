use super::*;
/// Everyone who reports to a user, directly or through a department the user manages.
/// Starts from the manager so it never reads the whole staff list.
pub const MANAGED:&str="WITH manager AS (SELECT id,business_id,user_id FROM hr_staff WHERE business_id=? AND user_id=?), managed AS (
    SELECT s.user_id FROM manager m JOIN hr_staff s ON s.business_id=m.business_id AND s.manager_staff_id=m.id
    WHERE s.id<>m.id AND s.user_id<>m.user_id AND s.status<>'terminated'
    UNION SELECT s.user_id FROM manager m JOIN hr_departments d ON d.business_id=m.business_id AND d.manager_staff_id=m.id
    JOIN hr_staff s ON s.business_id=d.business_id AND s.department_id=d.id
    WHERE s.user_id<>m.user_id AND s.status<>'terminated'
)";
type ProjectRow = (i64, String, String, String);
fn project((id, name, status, visibility): ProjectRow) -> DashboardProject {
    DashboardProject {
        id,
        name,
        status,
        visibility,
    }
}
impl Reader<'_> {
    pub async fn managed_users(&self, b: i64, user: i64) -> sqlx::Result<Vec<i64>> {
        sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "{MANAGED} SELECT DISTINCT user_id FROM managed"
        )))
        .bind(b)
        .bind(user)
        .fetch_all(self.0)
        .await
    }
    pub async fn projects(&self, b: i64, user: i64) -> sqlx::Result<Vec<DashboardProject>> {
        // Flow's sidebar and Insights' public list each have their own 500-project cap.
        // Resolve the team and its memberships once, not once per project.
        let sql=format!("{MANAGED}, team AS (SELECT DISTINCT user_id FROM managed),
        team_projects AS (SELECT DISTINCT pm.project_id FROM flow_projects p
            JOIN flow_project_members pm ON pm.project_id=p.id JOIN team ON team.user_id=pm.user_id WHERE p.business_id=?),
        available AS (
            SELECT p.id,p.name,COALESCE(p.status,'active') status,p.visibility,CAST(p.created_at AS DATETIME) AS created_at,p.owner_id,p.created_by,
            EXISTS(SELECT 1 FROM flow_project_members pm WHERE pm.project_id=p.id AND pm.user_id=?) member_of
            FROM flow_projects p WHERE p.business_id=? AND p.is_personal=FALSE AND p.archived_at IS NULL
        ), direct AS (SELECT id FROM available WHERE status<>'archived' AND
            (visibility='public' OR owner_id=? OR created_by=? OR member_of) ORDER BY name,id LIMIT 500),
        sidebar AS (SELECT p.id FROM available p WHERE p.created_by=? OR member_of OR
            p.created_by IN (SELECT user_id FROM team) OR p.owner_id IN (SELECT user_id FROM team) OR
            p.id IN (SELECT project_id FROM team_projects)
            ORDER BY p.created_at DESC,p.id DESC LIMIT 500)
        SELECT id,name,status,visibility FROM available WHERE status<>'archived' AND
            (id IN (SELECT id FROM direct) OR id IN (SELECT id FROM sidebar)) ORDER BY name,id");
        let rows = sqlx::query_as::<_, ProjectRow>(sqlx::AssertSqlSafe(sql.as_str()))
            .bind(b)
            .bind(user)
            .bind(b)
            .bind(user)
            .bind(b)
            .bind(user)
            .bind(user)
            .bind(user)
            .fetch_all(self.0)
            .await?;
        Ok(rows.into_iter().map(project).collect())
    }
    pub async fn project(
        &self,
        b: i64,
        user: i64,
        id: i64,
        bypass: bool,
    ) -> sqlx::Result<Option<DashboardProject>> {
        if user <= 0 || id <= 0 {
            return Ok(None);
        }
        let sql=format!("{MANAGED} SELECT p.id,p.name,COALESCE(p.status,'active'),p.visibility FROM flow_projects p
            WHERE p.business_id=? AND p.id=? AND p.is_personal=FALSE AND
            (? OR p.visibility='public' OR p.owner_id=? OR p.created_by=?
            OR EXISTS(SELECT 1 FROM flow_project_members pm WHERE pm.project_id=p.id AND pm.user_id=?)
            OR EXISTS(SELECT 1 FROM flow_workspace_members wm WHERE wm.workspace_id=p.workspace_id AND wm.user_id=?)
            OR EXISTS(SELECT 1 FROM managed m WHERE m.user_id IN (p.created_by,p.owner_id)
                OR EXISTS(SELECT 1 FROM flow_project_members pm WHERE pm.project_id=p.id AND pm.user_id=m.user_id)
                OR EXISTS(SELECT 1 FROM flow_workspace_members wm WHERE wm.workspace_id=p.workspace_id AND wm.user_id=m.user_id)))");
        sqlx::query_as::<_, ProjectRow>(sqlx::AssertSqlSafe(sql.as_str()))
            .bind(b)
            .bind(user)
            .bind(b)
            .bind(id)
            .bind(bypass)
            .bind(user)
            .bind(user)
            .bind(user)
            .bind(user)
            .fetch_optional(self.0)
            .await
            .map(|r| r.map(project))
    }
    pub async fn progress(&self, b: i64, id: i64) -> sqlx::Result<Progress> {
        let (total,done,overdue)=sqlx::query_as("SELECT COUNT(IF(t.parent_task_id IS NULL AND COALESCE(s.bucket,t.status,'todo')<>'cancelled',1,NULL)),
            COUNT(IF(t.parent_task_id IS NULL AND COALESCE(s.bucket,t.status)='done',1,NULL)),
            COUNT(IF(t.status NOT IN ('done','cancelled') AND t.due_date<CURDATE(),1,NULL))
            FROM flow_tasks t LEFT JOIN flow_statuses s ON s.project_id=t.project_id AND s.id=t.status_id
            WHERE t.business_id=? AND t.project_id=? AND COALESCE(t.archived,0)=0").bind(b).bind(id).fetch_one(self.0).await?;
        let rows=sqlx::query_as::<_,(i64,String,String,Option<i64>,Option<String>)>("SELECT t.id,t.title,DATE_FORMAT(t.due_date,'%Y-%m-%d'),t.assignee_id,NULLIF(u.full_name,'')
            FROM flow_tasks t LEFT JOIN users u ON u.id=t.assignee_id AND EXISTS(SELECT 1 FROM businesses b WHERE b.id=t.business_id
            AND (b.owner_id=u.id OR u.business_id=b.id OR EXISTS(SELECT 1 FROM authorization_business_members m WHERE m.business_id=b.id AND m.user_id=u.id)))
            WHERE t.business_id=? AND t.project_id=? AND COALESCE(t.archived,0)=0 AND t.status NOT IN ('done','cancelled') AND t.due_date<CURDATE()
            ORDER BY t.due_date,t.id LIMIT 5").bind(b).bind(id).fetch_all(self.0).await?;
        let tasks = rows
            .into_iter()
            .map(|(id, title, due, assignee, name)| LateTask {
                id,
                title,
                due,
                assignee: assignee.filter(|v| *v > 0),
                name,
            })
            .collect();
        Ok(Progress {
            total,
            done,
            overdue,
            tasks,
        })
    }
    pub async fn project_time(
        &self,
        b: i64,
        id: i64,
        [(start, end), (a, z)]: [(NaiveDateTime, NaiveDateTime); 2],
    ) -> sqlx::Result<(i64, i64, i64)> {
        // The same rules as WORKED, with each source looked up by project so its index is used.
        sqlx::query_as(
            "SELECT CAST(COALESCE(SUM(w.minutes),0) AS SIGNED),
            CAST(COALESCE(SUM(IF(w.at BETWEEN ? AND ?,w.minutes,0)),0) AS SIGNED),
            CAST(COALESCE(SUM(IF(w.at BETWEEN ? AND ?,w.minutes,0)),0) AS SIGNED)
            FROM (SELECT l.logged_at at,l.duration_minutes minutes
                FROM flow_tasks t JOIN flow_time_logs l ON l.task_id=t.id
                WHERE t.business_id=? AND t.project_id=? AND l.time_entry_id IS NULL AND l.logged_at<=?
                UNION ALL SELECT CAST(e.date AS DATETIME),e.duration_minutes FROM hr_time_entries e
                WHERE e.business_id=? AND e.project_id=? AND e.status<>'rejected' AND e.date<=?
                UNION ALL SELECT CAST(e.date AS DATETIME),e.duration_minutes
                FROM hr_time_entries e JOIN flow_tasks t ON t.id=e.task_id AND t.business_id=e.business_id
                WHERE e.business_id=? AND (e.project_id IS NULL OR e.project_id=0) AND t.project_id=?
                AND e.status<>'rejected' AND e.date<=?) w",
        )
        .bind(start)
        .bind(end)
        .bind(a)
        .bind(z)
        .bind(b)
        .bind(id)
        .bind(end)
        .bind(b)
        .bind(id)
        .bind(end.date())
        .bind(b)
        .bind(id)
        .bind(end.date())
        .fetch_one(self.0)
        .await
    }
}
