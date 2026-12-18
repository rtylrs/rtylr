use super::Store;
use crate::domain::{Caller, ProjectSetting};
use serde_json::json;
use sqlx::Row;
use voxie_contracts::contracts::flow::project::v2::types::Project;
const SELECT:&str="SELECT p.id,p.owner_id,p.name,COALESCE(p.description,''),COALESCE(p.icon,''),COALESCE(p.color,''),COALESCE(p.status,'active'),COALESCE(p.visibility,'private'),p.is_personal,p.developer_mode,p.points_scale,
COALESCE(DATE_FORMAT(p.start_date,'%Y-%m-%d'),''),COALESCE(DATE_FORMAT(p.due_date,'%Y-%m-%d'),''),p.created_by,
COALESCE(DATE_FORMAT(p.created_at,'%Y-%m-%dT%H:%i:%sZ'),'0001-01-01T00:00:00Z'),COALESCE(DATE_FORMAT(p.updated_at,'%Y-%m-%dT%H:%i:%sZ'),'0001-01-01T00:00:00Z'),
DATE_FORMAT(p.archived_at,'%Y-%m-%dT%H:%i:%sZ'),DATE_FORMAT(p.purge_at,'%Y-%m-%dT%H:%i:%sZ'),
(SELECT COUNT(*) FROM flow_tasks t LEFT JOIN flow_statuses s ON s.id=t.status_id AND s.project_id=t.project_id WHERE t.project_id=p.id AND t.parent_task_id IS NULL AND NOT COALESCE(t.archived,FALSE) AND COALESCE(s.bucket,t.status,'todo')<>'cancelled'),
(SELECT COUNT(*) FROM flow_tasks t LEFT JOIN flow_statuses s ON s.id=t.status_id AND s.project_id=t.project_id WHERE t.project_id=p.id AND t.parent_task_id IS NULL AND NOT COALESCE(t.archived,FALSE) AND COALESCE(s.bucket,t.status)='done'),
(SELECT COUNT(*) FROM flow_project_members pm WHERE pm.project_id=p.id) FROM flow_projects p ";
fn project(r: sqlx::mysql::MySqlRow) -> sqlx::Result<Project> {
    Ok(Project {
        id: r.try_get(0)?,
        owner_id: r.try_get(1)?,
        name: r.try_get(2)?,
        description: r.try_get(3)?,
        icon: r.try_get(4)?,
        color: r.try_get(5)?,
        status: r.try_get(6)?,
        visibility: r.try_get(7)?,
        is_personal: r.try_get(8)?,
        developer_mode: r.try_get(9)?,
        points_scale: r.try_get(10)?,
        start_date: r.try_get(11)?,
        due_date: r.try_get(12)?,
        created_by: r.try_get(13)?,
        created_at: r.try_get(14)?,
        updated_at: r.try_get(15)?,
        archived_at: r.try_get(16)?,
        purge_at: r.try_get(17)?,
        task_count: r.try_get::<i64, _>(18)? as i32,
        completed_count: r.try_get::<i64, _>(19)? as i32,
        member_count: r.try_get::<i64, _>(20)? as i32,
        ..Default::default()
    })
}
impl Store {
    pub async fn archive_project(&self, b: i64, id: i64, restore: bool) -> sqlx::Result<()> {
        let sql = if restore {
            "UPDATE flow_projects SET status='active',archived_at=NULL,purge_at=NULL,updated_at=NOW() WHERE id=? AND business_id=?"
        } else {
            "UPDATE flow_projects SET status='archived',archived_at=NOW(),purge_at=DATE_ADD(UTC_TIMESTAMP(),INTERVAL 30 DAY) WHERE id=? AND business_id=?"
        };
        sqlx::query(sql).bind(id).bind(b).execute(&self.0).await?;
        Ok(())
    }
    pub async fn project_assignees(&self, b: i64, id: i64) -> sqlx::Result<Vec<i64>> {
        sqlx::query_scalar("SELECT DISTINCT assignee_id FROM flow_tasks WHERE project_id=? AND business_id=? AND assignee_id IS NOT NULL AND assignee_id<>0").bind(id).bind(b).fetch_all(&self.0).await
    }
    pub async fn projects(
        &self,
        c: Caller,
        filters: Option<[String; 3]>,
        page: &super::Page,
    ) -> sqlx::Result<(Vec<Project>, i64)> {
        use sqlx::types::Json;
        let archived = filters.is_none();
        let managed = if archived {
            vec![]
        } else {
            onion_flow_insights::infrastructure::Reader(&self.0)
                .managed_users(c.business, c.user)
                .await
                .unwrap_or_default()
        };
        let [status, visibility, q] = filters.unwrap_or_default();
        let scope=" WHERE p.business_id=? AND ((? AND p.archived_at IS NOT NULL) OR (NOT ? AND NOT p.is_personal AND p.archived_at IS NULL))
            AND (? OR p.created_by=? OR EXISTS(SELECT 1 FROM flow_project_members pm WHERE pm.project_id=p.id AND pm.user_id=?)
              OR EXISTS(SELECT 1 FROM JSON_TABLE(?,'$[*]' COLUMNS(uid BIGINT PATH '$')) reports WHERE reports.uid IN (p.created_by,p.owner_id)
              OR EXISTS(SELECT 1 FROM flow_project_members pm WHERE pm.project_id=p.id AND pm.user_id=reports.uid)))
            AND (?='' OR p.status=?) AND (?='' OR p.visibility=?) AND (?='' OR p.name LIKE CONCAT('%',?,'%'))";
        let order = if archived {
            "p.purge_at ASC"
        } else {
            "p.created_at DESC"
        };
        let count = format!("SELECT COUNT(*) FROM flow_projects p{scope}");
        let rows = format!("{SELECT}{scope} ORDER BY {order},p.id DESC LIMIT ? OFFSET ?");
        let bind = |sql| {
            sqlx::query(sql)
                .bind(c.business)
                .bind(archived)
                .bind(archived)
                .bind(archived && c.team)
                .bind(c.user)
                .bind(c.user)
                .bind(Json(&managed))
                .bind(&status)
                .bind(&status)
                .bind(&visibility)
                .bind(&visibility)
                .bind(&q)
                .bind(&q)
        };
        let total = bind(&count).fetch_one(&self.0).await?.try_get(0)?;
        let mut projects = bind(&rows)
            .bind(page.limit)
            .bind(page.offset().min(i32::MAX.into()))
            .try_map(project)
            .fetch_all(&self.0)
            .await?;
        if !managed.is_empty() && !projects.is_empty() {
            let ids = projects.iter().map(|p| p.id).collect::<Vec<_>>();
            let direct=sqlx::query_scalar::<_,i64>("SELECT p.id FROM flow_projects p JOIN JSON_TABLE(?,'$[*]' COLUMNS(pid BIGINT PATH '$')) j ON j.pid=p.id WHERE p.business_id=? AND (EXISTS(SELECT 1 FROM flow_project_members WHERE project_id=p.id AND user_id=?) OR EXISTS(SELECT 1 FROM flow_workspace_members WHERE workspace_id=p.workspace_id AND user_id=?))")
                .bind(Json(ids)).bind(c.business).bind(c.user).bind(c.user).fetch_all(&self.0).await?.into_iter().collect::<std::collections::HashSet<_>>();
            for p in &mut projects {
                p.visible_via_report =
                    c.user != p.owner_id && c.user != p.created_by && !direct.contains(&p.id)
            }
        }
        Ok((projects, total))
    }
    pub async fn project(&self, b: i64, id: i64) -> sqlx::Result<Project> {
        sqlx::query(&format!("{SELECT} WHERE p.business_id=? AND p.id=?"))
            .bind(b)
            .bind(id)
            .try_map(project)
            .fetch_one(&self.0)
            .await
    }
    pub async fn project_visible(&self, c: Caller, p: &Project) -> sqlx::Result<bool> {
        if c.user == p.owner_id || c.user == p.created_by || (!p.is_personal && c.team) {
            return Ok(true);
        }
        let workspace = sqlx::query_scalar::<_, i64>(
            "SELECT workspace_id FROM flow_projects WHERE business_id=? AND id=?",
        )
        .bind(c.business)
        .bind(p.id)
        .fetch_one(&self.0)
        .await?;
        if sqlx::query("SELECT 1 FROM flow_project_members WHERE project_id=? AND user_id=? UNION ALL SELECT 1 FROM flow_workspace_members WHERE workspace_id=? AND user_id=? LIMIT 1").bind(p.id).bind(c.user).bind(workspace).bind(c.user).fetch_optional(&self.0).await?.is_some(){return Ok(true)}
        Ok(!p.is_personal
            && super::manages_project(
                &self.0,
                c.business,
                c.user,
                p.owner_id,
                p.created_by,
                p.id,
                Some(workspace),
            )
            .await?)
    }
    pub async fn apply_setting(
        &self,
        c: Caller,
        p: &Project,
        change: ProjectSetting,
        ip: &str,
    ) -> sqlx::Result<Project> {
        use ProjectSetting::*;
        let mut conn = self.0.acquire().await?;
        let (query,audit)=match change{
            Visibility(v)=>(sqlx::query("UPDATE flow_projects SET visibility=?,updated_at=NOW() WHERE id=? AND business_id=?").bind(v),None),
            Developer(enabled)=>{
                let (action,mode)=if enabled{("developer_mode_enabled","on")}else{("developer_mode_disabled","off")};
                (sqlx::query("UPDATE flow_projects SET developer_mode=?,updated_at=NOW() WHERE id=? AND business_id=?").bind(enabled),Some((action,format!("Turned {mode} developer features for {}",p.name),json!({"developer_mode":p.developer_mode}),json!({"developer_mode":enabled}))))
            }
            Points(scale)=>{
                let new=json!({"points_scale":scale});
                (sqlx::query("UPDATE flow_projects SET points_scale=?,updated_at=NOW() WHERE id=? AND business_id=?").bind(scale),Some(("points_scale_changed",format!("Changed the story points scale of {}",p.name),json!({"points_scale":p.points_scale}),new)))
            }
        };
        query
            .bind(p.id)
            .bind(c.business)
            .execute(&mut *conn)
            .await?;
        if let Some((action, description, old, new)) = audit {
            let fact = onion_platform::erp_outbox::Mutation {
                business_id: c.business,
                entity: "flow_project",
                entity_id: p.id,
                actor_id: c.user,
                ip,
                action,
                old,
                new,
            };
            if let Err(e) = fact.append_flow(&mut conn, &description).await {
                eprintln!("Flow project audit failed: {e}")
            }
        }
        drop(conn);
        self.project(c.business, p.id).await
    }
}
