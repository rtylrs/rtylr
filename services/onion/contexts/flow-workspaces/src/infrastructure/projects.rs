use super::Store;
use crate::domain::{statuses::Error, Caller, ProjectSetting};
use serde_json::json;
use sqlx::{MySql, QueryBuilder, Row};
use voxie_contracts::contracts::flow::project::v2::types::Project;
const SELECT:&str="SELECT p.id,p.owner_id,p.name,COALESCE(p.description,''),COALESCE(p.icon,''),COALESCE(p.color,''),COALESCE(p.status,'active'),COALESCE(p.visibility,'private'),p.is_personal,p.developer_mode,p.points_scale,
COALESCE(DATE_FORMAT(p.start_date,'%Y-%m-%d'),''),COALESCE(DATE_FORMAT(p.due_date,'%Y-%m-%d'),''),p.created_by,
COALESCE(DATE_FORMAT(p.created_at,'%Y-%m-%dT%H:%i:%sZ'),'0001-01-01T00:00:00Z'),COALESCE(DATE_FORMAT(p.updated_at,'%Y-%m-%dT%H:%i:%sZ'),'0001-01-01T00:00:00Z'),
DATE_FORMAT(p.archived_at,'%Y-%m-%dT%H:%i:%sZ'),DATE_FORMAT(p.purge_at,'%Y-%m-%dT%H:%i:%sZ'),
n.total,n.done,(SELECT COUNT(*) FROM flow_project_members pm WHERE pm.project_id=p.id) FROM (";
const COUNTS:&str=") p JOIN LATERAL (SELECT COUNT(IF(COALESCE(s.bucket,t.status,'todo')<>'cancelled',1,NULL)) total,COUNT(IF(COALESCE(s.bucket,t.status)='done',1,NULL)) done
FROM flow_tasks t LEFT JOIN flow_statuses s ON s.id=t.status_id AND s.project_id=t.project_id
WHERE t.project_id=p.id AND t.parent_task_id IS NULL AND NOT COALESCE(t.archived,FALSE)) n";
const SYSTEM_PROJECT: Error =
    Error::Conflict("This project holds the CRM follow-ups, so it cannot be archived or deleted.");
pub(super) const CLOSED_PROJECT: Error = Error::Conflict(
    "This project holds the CRM follow-ups, so it cannot be moved, transferred or shared.",
);
/// Everything a project list needs besides the page itself.
struct Scope<'a> {
    c: Caller,
    archived: bool,
    managed: &'a [i64],
    filters: &'a [String; 3],
}
impl Scope<'_> {
    /// Starts from the projects the caller can see instead of testing every project of the business.
    fn push(&self, q: &mut QueryBuilder<MySql>) {
        let c = self.c;
        let people = |q: &mut QueryBuilder<MySql>, me: bool| {
            q.push(" IN (");
            let mut list = q.separated(",");
            for id in me.then_some(&c.user).into_iter().chain(self.managed) {
                list.push_bind(*id);
            }
            q.push(")");
        };
        if self.archived && c.team {
            q.push(" FROM flow_projects p");
        } else {
            q.push(" FROM (SELECT id FROM flow_projects WHERE business_id=")
                .push_bind(c.business)
                .push(" AND created_by");
            people(q, true);
            q.push(" UNION SELECT project_id FROM flow_project_members WHERE user_id");
            people(q, true);
            if !self.managed.is_empty() {
                q.push(" UNION SELECT id FROM flow_projects WHERE business_id=")
                    .push_bind(c.business)
                    .push(" AND owner_id");
                people(q, false);
            }
            q.push(") seen JOIN flow_projects p ON p.id=seen.id");
        }
        q.push(" WHERE p.business_id=")
            .push_bind(c.business)
            .push(if self.archived {
                " AND p.archived_at IS NOT NULL"
            } else {
                " AND NOT p.is_personal AND p.archived_at IS NULL"
            });
        let [status, visibility, name] = self.filters;
        if given(status) {
            q.push(" AND p.status=").push_bind(status.clone());
        }
        if given(visibility) {
            q.push(" AND p.visibility=").push_bind(visibility.clone());
        }
        if given(name) {
            q.push(" AND p.name LIKE CONCAT('%',")
                .push_bind(name.clone())
                .push(",'%')");
        }
    }
}
/// MySQL compares a value of only spaces as equal to '', so it means "no filter".
fn given(filter: &str) -> bool {
    !filter.trim_end_matches(' ').is_empty()
}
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
    pub async fn my_board(&self, c: Caller, w: i64) -> sqlx::Result<(i64, bool)> {
        let mut tx = self.0.begin().await?;
        sqlx::query("SELECT id FROM flow_workspaces WHERE id=? AND business_id=? FOR UPDATE")
            .bind(w)
            .bind(c.business)
            .fetch_one(&mut *tx)
            .await?;
        if let Some((id,name))=sqlx::query_as::<_,(i64,String)>("SELECT id,name FROM flow_projects WHERE owner_id=? AND workspace_id=? AND name IN ('My Tasks','Inbox') AND (business_id IN (0,?) OR (is_personal AND business_id=owner_id)) ORDER BY (name='My Tasks') DESC,created_at LIMIT 1")
            .bind(c.user).bind(w).bind(c.business).fetch_optional(&mut *tx).await?{
            let mut changed=false;
            if name=="Inbox"{
                match sqlx::query("UPDATE flow_projects SET name='My Tasks' WHERE id=? AND owner_id=? AND workspace_id=? AND business_id=?").bind(id).bind(c.user).bind(w).bind(c.business).execute(&mut *tx).await{
                    Ok(r)=>changed=r.rows_affected()>0,
                    Err(e)=>eprintln!("Flow personal board rename failed: {e}")
                }
            }
            tx.commit().await?;
            return Ok((id,changed))
        }
        let id=sqlx::query("INSERT INTO flow_projects(workspace_id,owner_id,business_id,name,description,icon,color,visibility,is_personal,created_by) VALUES(?,?,?,'My Tasks','Your personal task board. Quick-created tasks land here.','✅','#64C5B9','private',TRUE,?)")
            .bind(w).bind(c.user).bind(c.business).bind(c.user).execute(&mut *tx).await?.last_insert_id() as i64;
        tx.commit().await?;
        if let Err(e) = self.statuses(c, id).await {
            eprintln!("Flow personal board seeding failed: {e:?}")
        }
        Ok((id, true))
    }
    pub async fn purge_project(&self, c: Caller, id: i64) -> Result<u64, Error> {
        let mut tx = self.0.begin().await?;
        let b = c.business;
        let (owner,creator,archived,system)=sqlx::query_as::<_,(i64,i64,bool,bool)>("SELECT owner_id,created_by,archived_at IS NOT NULL,system_key IS NOT NULL FROM flow_projects WHERE id=? AND business_id=? FOR UPDATE")
            .bind(id).bind(b).fetch_one(&mut *tx).await?;
        if system {
            return Err(SYSTEM_PROJECT);
        }
        if !archived {
            return Err(Error::Conflict("only archived projects can be purged"));
        }
        if !c.team && c.user != owner && c.user != creator {
            return Err(Error::Denied);
        }
        let mut files = 0;
        for table in [
            "flow_task_attachments",
            "flow_task_links",
            "flow_time_logs",
            "flow_task_comments",
            "flow_task_activity",
            "flow_task_focus_pins",
            "flow_task_field_values",
            "flow_cycle_tasks",
            "flow_cycle_carryovers",
            "flow_task_client_keys",
        ] {
            let affected=sqlx::query(sqlx::AssertSqlSafe(format!("DELETE x FROM {table} x JOIN flow_tasks t ON t.id=x.task_id WHERE t.project_id=? AND t.business_id=?")))
                .bind(id).bind(b).execute(&mut *tx).await?.rows_affected();
            if table == "flow_task_attachments" {
                files = affected
            }
        }
        for sql in [
            "DELETE d FROM flow_task_dependencies d JOIN flow_tasks t ON t.id=d.task_id OR t.id=d.depends_on_task_id WHERE t.project_id=? AND t.business_id=?",
            "DELETE x FROM flow_cycle_tasks x JOIN flow_cycles y ON y.id=x.cycle_id WHERE y.project_id=? AND y.business_id=?",
            "DELETE x FROM flow_cycle_carryovers x JOIN flow_cycles y ON y.id=x.cycle_id AND x.business_id=y.business_id WHERE y.project_id=? AND y.business_id=?",
            "DELETE x FROM flow_milestone_tasks x JOIN flow_milestones y ON y.id=x.milestone_id WHERE y.project_id=? AND y.business_id=?",
            "DELETE x FROM flow_release_tasks x JOIN flow_releases y ON y.id=x.release_id WHERE y.project_id=? AND y.business_id=?",
            "UPDATE flow_tasks x JOIN flow_tasks t ON t.id=x.parent_task_id AND x.business_id=t.business_id SET x.parent_task_id=NULL WHERE t.project_id=? AND t.business_id=?"
        ]{sqlx::query(sql).bind(id).bind(b).execute(&mut *tx).await?;}
        let tasks = sqlx::query_scalar::<_, i64>(
            "SELECT id FROM flow_tasks WHERE project_id=? AND business_id=? ORDER BY id FOR UPDATE",
        )
        .bind(id)
        .bind(b)
        .fetch_all(&mut *tx)
        .await?;
        for table in [
            "flow_custom_fields",
            "flow_releases",
            "flow_tasks",
            "flow_statuses",
            "flow_project_repositories",
            "flow_milestones",
            "flow_cycles",
            "flow_project_view_settings",
        ] {
            sqlx::query(sqlx::AssertSqlSafe(format!(
                "DELETE FROM {table} WHERE project_id=? AND business_id=?"
            )))
            .bind(id)
            .bind(b)
            .execute(&mut *tx)
            .await?;
        }
        sqlx::query("DELETE FROM flow_project_columns WHERE project_id=?")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM flow_projects WHERE id=? AND business_id=?")
            .bind(id)
            .bind(b)
            .execute(&mut *tx)
            .await?;
        onion_follow_ups::tasks_deleted(&mut tx, b, &tasks).await?;
        tx.commit().await?;
        Ok(files)
    }
    pub async fn workspace_projects(
        &self,
        b: i64,
        w: i64,
        page: &super::Page,
    ) -> sqlx::Result<(Vec<Project>, i64)> {
        let total = sqlx::query_scalar(
            "SELECT COUNT(*) FROM flow_projects WHERE workspace_id=? AND business_id=?",
        )
        .bind(w)
        .bind(b)
        .fetch_one(&self.0)
        .await?;
        let projects=sqlx::query(sqlx::AssertSqlSafe(format!("{SELECT}SELECT * FROM flow_projects WHERE workspace_id=? AND business_id=? ORDER BY created_at DESC,id DESC LIMIT ? OFFSET ?{COUNTS} ORDER BY p.created_at DESC,p.id DESC")))
            .bind(w).bind(b).bind(page.limit).bind(page.offset().min(i32::MAX.into())).try_map(project).fetch_all(&self.0).await?;
        Ok((projects, total))
    }
    pub async fn create_project(
        &self,
        c: Caller,
        w: i64,
        f: &voxie_contracts::contracts::flow::project::v2::types::CreateProjectRequest,
    ) -> sqlx::Result<i64> {
        let id=sqlx::query("INSERT INTO flow_projects(workspace_id,owner_id,business_id,name,description,icon,color,visibility,is_personal,developer_mode,start_date,due_date,created_by)
            VALUES(?,?,?,?,NULLIF(?,''),COALESCE(NULLIF(?,''),'📋'),COALESCE(NULLIF(?,''),'#4583C4'),?,FALSE,?,NULLIF(?,''),NULLIF(?,''),?)")
            .bind(w).bind(c.user).bind(c.business).bind(&f.name).bind(&f.description).bind(&f.icon).bind(&f.color).bind(&f.visibility).bind(f.developer_mode).bind(&f.start_date).bind(&f.due_date).bind(c.user).execute(&self.0).await?.last_insert_id() as i64;
        if let Err(e) = self
            .change_project_member(c, id, c.user, Some("admin"), true)
            .await
        {
            eprintln!("Flow owner membership failed: {e:?}")
        }
        if let Err(e) = self.statuses(c, id).await {
            eprintln!("Flow project status seeding failed: {e:?}")
        }
        Ok(id)
    }
    pub async fn update_project(
        &self,
        b: i64,
        id: i64,
        f: &voxie_contracts::contracts::flow::project::v2::types::UpdateProjectBody,
    ) -> Result<(), Error> {
        if f.status.trim().eq_ignore_ascii_case("archived") && self.system_project(b, id).await? {
            return Err(SYSTEM_PROJECT);
        }
        sqlx::query("UPDATE flow_projects SET name=?,description=NULLIF(?,''),icon=NULLIF(?,''),color=NULLIF(?,''),status=COALESCE(NULLIF(?,''),'active'),start_date=NULLIF(?,''),due_date=NULLIF(?,'') WHERE id=? AND business_id=?")
            .bind(&f.name).bind(&f.description).bind(&f.icon).bind(&f.color).bind(&f.status).bind(&f.start_date).bind(&f.due_date).bind(id).bind(b).execute(&self.0).await?;
        Ok(())
    }
    pub(super) async fn system_project(&self, b: i64, id: i64) -> sqlx::Result<bool> {
        Ok(sqlx::query(
            "SELECT id FROM flow_projects WHERE id=? AND business_id=? AND system_key IS NOT NULL",
        )
        .bind(id)
        .bind(b)
        .fetch_optional(&self.0)
        .await?
        .is_some())
    }
    pub async fn archive_project(&self, b: i64, id: i64, restore: bool) -> Result<(), Error> {
        if !restore && self.system_project(b, id).await? {
            return Err(SYSTEM_PROJECT);
        }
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
        let scope = Scope {
            c,
            archived,
            managed: &managed,
            filters: &filters.unwrap_or_default(),
        };
        let order = if archived {
            " ORDER BY p.purge_at ASC,p.id DESC"
        } else {
            " ORDER BY p.created_at DESC,p.id DESC"
        };
        let mut count = QueryBuilder::new("SELECT COUNT(*)");
        scope.push(&mut count);
        let mut rows = QueryBuilder::new(format!("{SELECT}SELECT p.*"));
        scope.push(&mut rows);
        rows.push(order)
            .push(" LIMIT ")
            .push_bind(page.limit)
            .push(" OFFSET ")
            .push_bind(page.offset().min(i32::MAX.into()))
            .push(COUNTS)
            .push(order);
        let (total, mut projects) = tokio::try_join!(
            count.build_query_scalar().fetch_one(&self.0),
            rows.build().try_map(project).fetch_all(&self.0),
        )?;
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
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "{SELECT}SELECT * FROM flow_projects WHERE business_id=? AND id=?{COUNTS}"
        )))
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
    ) -> Result<Project, Error> {
        use ProjectSetting::*;
        if matches!(change, Visibility(_)) && self.system_project(c.business, p.id).await? {
            return Err(CLOSED_PROJECT);
        }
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
        Ok(self.project(c.business, p.id).await?)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_filter_of_only_spaces_is_no_filter() {
        assert!(!super::given(""));
        assert!(!super::given("  "));
        assert!(super::given(" launch"));
        assert!(super::given("launch "));
    }
}
