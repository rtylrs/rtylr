use crate::{
    domain::{Change, Page},
    wire::*,
};
use sqlx::Row;
mod attachments;
mod comments;
mod cycle_planning;
mod cycles;
mod dashboard;
mod days;
mod fields;
mod github;
mod github_webhook;
mod hierarchy;
mod insights;
mod labels;
mod links;
mod logs;
mod milestones;
mod people;
mod project_members;
mod projects;
mod relations;
mod releases;
mod statuses;
mod task_create;
mod task_events;
mod task_page;
mod task_query;
mod task_templates;
mod task_update;
mod views;
mod work_types;
pub struct Store(pub sqlx::MySqlPool);
pub async fn manages_project<'a>(
    db: impl sqlx::Executor<'a, Database = sqlx::MySql>,
    business: i64,
    user: i64,
    owner: i64,
    creator: i64,
    id: i64,
    workspace: Option<i64>,
) -> sqlx::Result<bool> {
    Ok(sqlx::query("SELECT 1 FROM hr_staff s LEFT JOIN hr_departments d ON d.business_id=s.business_id AND d.id=s.department_id
        JOIN hr_staff m ON m.business_id=s.business_id AND (m.id=d.manager_staff_id OR (m.id=s.manager_staff_id AND m.id<>s.id))
        WHERE s.business_id=? AND m.user_id=? AND s.user_id<>m.user_id AND s.status<>'terminated'
        AND (s.user_id IN (?,?) OR EXISTS(SELECT 1 FROM flow_project_members pm WHERE pm.project_id=? AND pm.user_id=s.user_id)
        OR EXISTS(SELECT 1 FROM flow_workspace_members wm WHERE wm.workspace_id=? AND wm.user_id=s.user_id)) LIMIT 1")
        .bind(business).bind(user).bind(owner).bind(creator).bind(id).bind(workspace).fetch_optional(db).await?.is_some())
}
impl Store {
    async fn count(&self, b: i64) -> sqlx::Result<i64> {
        sqlx::query_scalar("SELECT COUNT(*) FROM flow_workspaces WHERE business_id=?")
            .bind(b)
            .fetch_one(&self.0)
            .await
    }
    pub async fn list(&self, b: i64, p: Page) -> sqlx::Result<ListWorkspacesResponse> {
        let total = self.count(b).await?;
        let rows=sqlx::query("SELECT id,owner_id,name,COALESCE(description,''),COALESCE(icon,''),COALESCE(color,''),is_default,created_by,
            COALESCE(DATE_FORMAT(created_at,'%Y-%m-%dT%H:%i:%sZ'),'0001-01-01T00:00:00Z'),COALESCE(DATE_FORMAT(updated_at,'%Y-%m-%dT%H:%i:%sZ'),'0001-01-01T00:00:00Z')
            FROM flow_workspaces WHERE business_id=? ORDER BY is_default DESC,created_at,id LIMIT ? OFFSET ?").bind(b).bind(p.limit).bind(p.offset()).fetch_all(&self.0).await?;
        let pagination = Some(Box::new(p.response(total, rows.len())));
        let workspaces = rows
            .into_iter()
            .map(|r| {
                Ok(Workspace {
                    id: r.try_get(0)?,
                    owner_id: r.try_get(1)?,
                    name: r.try_get(2)?,
                    description: r.try_get(3)?,
                    icon: r.try_get(4)?,
                    color: r.try_get(5)?,
                    is_default: r.try_get::<Option<bool>, _>(6)?.unwrap_or_default(),
                    created_by: r.try_get(7)?,
                    created_at: r.try_get(8)?,
                    updated_at: r.try_get(9)?,
                    ..Default::default()
                })
            })
            .collect::<sqlx::Result<_>>()?;
        Ok(ListWorkspacesResponse {
            workspaces,
            pagination,
        })
    }
    pub async fn create(
        &self,
        b: i64,
        user: i64,
        f: CreateWorkspaceRequest,
    ) -> sqlx::Result<Workspace> {
        let is_default = self.count(b).await? == 0;
        let id=sqlx::query("INSERT INTO flow_workspaces(owner_id,business_id,name,description,icon,color,is_default,created_by) VALUES(?,?,?,NULLIF(?,''),?,?,?,?)").bind(user).bind(b).bind(&f.name).bind(&f.description).bind(&f.icon).bind(&f.color).bind(is_default).bind(user).execute(&self.0).await?.last_insert_id() as i64;
        // Go returns the in-memory input before reading database timestamps.
        let zero = "0001-01-01T00:00:00Z";
        Ok(Workspace {
            id,
            owner_id: user,
            name: f.name,
            description: f.description,
            icon: f.icon,
            color: f.color,
            is_default,
            created_by: user,
            created_at: zero.into(),
            updated_at: zero.into(),
            ..Default::default()
        })
    }
    pub async fn admin(&self, b: i64, id: i64, user: i64, bypass: bool) -> sqlx::Result<bool> {
        if b <= 0 || id <= 0 || user <= 0 {
            return Ok(false);
        }
        Ok(sqlx::query("SELECT 1 FROM flow_workspaces w WHERE w.id=? AND (w.business_id=? OR (w.business_id=0 AND w.owner_id=?)) AND
            (? OR w.owner_id=? OR EXISTS(SELECT 1 FROM flow_workspace_members m WHERE m.workspace_id=w.id AND m.user_id=? AND m.role IN ('admin','manager')))").bind(id).bind(b).bind(user).bind(bypass).bind(user).bind(user).fetch_optional(&self.0).await?.is_some())
    }
    pub async fn update(&self, b: i64, id: i64, f: UpdateWorkspaceBody) -> sqlx::Result<()> {
        sqlx::query("UPDATE flow_workspaces SET name=?,description=NULLIF(?,''),icon=NULLIF(?,''),color=NULLIF(?,'') WHERE id=? AND business_id=?").bind(f.name).bind(f.description).bind(f.icon).bind(f.color).bind(id).bind(b).execute(&self.0).await?;
        Ok(())
    }
    pub async fn delete(&self, b: i64, id: i64) -> sqlx::Result<()> {
        sqlx::query("DELETE FROM flow_workspaces WHERE id=? AND business_id=?")
            .bind(id)
            .bind(b)
            .execute(&self.0)
            .await?;
        Ok(())
    }
    pub async fn change(&self, id: i64, user: i64, change: Change) -> sqlx::Result<bool> {
        match change{
            Change::Add(role)=>sqlx::query("INSERT INTO flow_workspace_members(workspace_id,user_id,role) VALUES(?,?,?) ON DUPLICATE KEY UPDATE role=VALUES(role)").bind(id).bind(user).bind(role).execute(&self.0).await.map(|_|true),
            Change::Update(role)=>sqlx::query("UPDATE flow_workspace_members SET role=? WHERE workspace_id=? AND user_id=?").bind(role).bind(id).bind(user).execute(&self.0).await.map(|r|r.rows_affected()>0),
            Change::Remove=>sqlx::query("DELETE FROM flow_workspace_members WHERE workspace_id=? AND user_id=?").bind(id).bind(user).execute(&self.0).await.map(|r|r.rows_affected()>0)
        }
    }
}
