use super::IdentityService;
use onion_platform::backplane::realtime::Membership;
use sqlx::{MySqlPool, Row};
use std::sync::Arc;

pub struct Topics {
    pub pool: MySqlPool,
    pub identity: Arc<IdentityService>,
}
#[async_trait::async_trait]
impl Membership for Topics {
    async fn allowed(&self, user: i64, scope: &str, id: i64) -> bool {
        if user <= 0 || id <= 0 {
            return false;
        }
        match scope {
            "business" => self.identity.effective_access(id, user).await.is_ok(),
            "workspace" => self.workspace(user, id, 0).await.unwrap_or(false),
            "project" => self.project(user, id, 0).await.unwrap_or(false),
            "task" => self.task(user, id).await.unwrap_or(false),
            _ => false,
        }
    }
}
impl Topics {
    async fn workspace(&self, user: i64, id: i64, stamp: i64) -> sqlx::Result<bool> {
        let (owner,b,member)=sqlx::query_as::<_,(i64,i64,i64)>("SELECT w.owner_id,COALESCE(w.business_id,0),CAST(EXISTS(SELECT 1 FROM flow_workspace_members m WHERE m.workspace_id=w.id AND m.user_id=?) AS SIGNED) FROM flow_workspaces w WHERE w.id=?")
            .bind(user).bind(id).fetch_one(&self.pool).await?;
        if stamp != 0 && stamp != b {
            return Ok(false);
        }
        if b == 0 {
            return Ok(owner == user);
        }
        Ok((owner == user || member == 1) && self.identity.effective_access(b, user).await.is_ok())
    }
    async fn project(&self, user: i64, id: i64, stamp: i64) -> sqlx::Result<bool> {
        let row=sqlx::query("SELECT p.owner_id,p.created_by,p.is_personal,p.workspace_id,CAST(CASE WHEN p.business_id=0 OR (p.is_personal AND p.business_id=p.owner_id)
            THEN COALESCE(w.business_id,0) ELSE COALESCE(p.business_id,0) END AS SIGNED) business_id,
            CAST(EXISTS(SELECT 1 FROM flow_project_members m WHERE m.project_id=p.id AND m.user_id=?) OR
            EXISTS(SELECT 1 FROM flow_workspace_members wm WHERE wm.workspace_id=p.workspace_id AND wm.user_id=?) AS SIGNED) member_access
            FROM flow_projects p LEFT JOIN flow_workspaces w ON w.id=p.workspace_id WHERE p.id=?")
            .bind(user).bind(user).bind(id).fetch_one(&self.pool).await?;
        let b: i64 = row.try_get("business_id")?;
        let owner: i64 = row.try_get("owner_id")?;
        let creator = row
            .try_get::<Option<i64>, _>("created_by")?
            .unwrap_or_default();
        let owns = owner == user || creator == user;
        if b == 0 && stamp == 0 {
            return Ok(owns);
        }
        if stamp > 0 && b > 0 && stamp != b {
            return Ok(false);
        }
        let business = if b == 0 { stamp } else { b };
        let Ok(access) = self.identity.effective_access(business, user).await else {
            return Ok(false);
        };
        if owns || row.try_get::<i64, _>("member_access")? == 1 {
            return Ok(true);
        }
        if row.try_get::<bool, _>("is_personal")? {
            return Ok(false);
        }
        if b == business
            && (access.is_owner
                || access.is_admin
                || access.apps.iter().any(|app| {
                    app.app_id == "flow" && app.permissions.iter().any(|v| v == "flow:team:manage")
                }))
        {
            return Ok(true);
        }
        let workspace: Option<i64> = row.try_get("workspace_id")?;
        Ok(sqlx::query("SELECT 1 FROM hr_staff s LEFT JOIN hr_departments d ON d.business_id=s.business_id AND d.id=s.department_id
            JOIN hr_staff m ON m.business_id=s.business_id AND (m.id=d.manager_staff_id OR (m.id=s.manager_staff_id AND m.id<>s.id))
            WHERE s.business_id=? AND m.user_id=? AND s.user_id<>m.user_id AND s.status<>'terminated'
            AND (s.user_id IN (?,?) OR EXISTS(SELECT 1 FROM flow_project_members pm WHERE pm.project_id=? AND pm.user_id=s.user_id)
            OR EXISTS(SELECT 1 FROM flow_workspace_members wm WHERE wm.workspace_id=? AND wm.user_id=s.user_id)) LIMIT 1")
            .bind(business).bind(user).bind(owner).bind(creator).bind(id).bind(workspace).fetch_optional(&self.pool).await?.is_some())
    }
    async fn task(&self, user: i64, id: i64) -> sqlx::Result<bool> {
        let (b, owner, project, workspace) =
            sqlx::query_as::<_, (i64, i64, Option<i64>, Option<i64>)>(
                "SELECT business_id,owner_id,project_id,workspace_id FROM flow_tasks WHERE id=?",
            )
            .bind(id)
            .fetch_one(&self.pool)
            .await?;
        if let Some(p) = project.filter(|p| *p > 0) {
            return self.project(user, p, b).await;
        }
        if let Some(w) = workspace.filter(|w| *w > 0) {
            return self.workspace(user, w, b).await;
        }
        Ok(owner == user && (b == 0 || self.identity.effective_access(b, user).await.is_ok()))
    }
}
