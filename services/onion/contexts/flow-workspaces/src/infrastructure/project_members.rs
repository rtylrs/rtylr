use super::{projects::CLOSED_PROJECT, Page, Store};
use crate::domain::{role, statuses::Error, Caller};
use sqlx::Row;
use voxie_contracts::contracts::flow::project::v2::types::ProjectMember;
const SCOPE:&str=" FROM flow_projects p LEFT JOIN flow_workspaces w ON w.id=p.workspace_id WHERE p.id=? AND
 IF(p.business_id=0 OR (p.is_personal AND p.business_id=p.owner_id),
 w.business_id=? OR (COALESCE(w.business_id,0)=0 AND ? IN (p.owner_id,p.created_by)),p.business_id=?)";
impl Store {
    pub async fn move_project(&self, c: Caller, p: i64, workspace: i64) -> Result<(), Error> {
        // Only its owner can move a project, so only its owner learns why this one stays.
        if self.scoped_owner(c, p).await? != Some(c.user) {
            return Ok(());
        }
        if self.system_project(c.business, p).await? {
            return Err(CLOSED_PROJECT);
        }
        sqlx::query(
            "UPDATE flow_projects SET workspace_id=? WHERE id=? AND owner_id=? AND business_id=?",
        )
        .bind(workspace)
        .bind(p)
        .bind(c.user)
        .bind(c.business)
        .execute(&self.0)
        .await?;
        Ok(())
    }
    pub async fn scoped_owner(&self, c: Caller, p: i64) -> sqlx::Result<Option<i64>> {
        sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT p.owner_id{SCOPE}")))
            .bind(p)
            .bind(c.business)
            .bind(c.user)
            .bind(c.business)
            .fetch_optional(&self.0)
            .await
    }
    pub async fn transfer_project(&self, c: Caller, p: i64, user: i64) -> Result<bool, Error> {
        if self.system_project(c.business, p).await? {
            return Err(CLOSED_PROJECT);
        }
        let mut tx = self.0.begin().await?;
        let owner = sqlx::query_scalar::<_, i64>(sqlx::AssertSqlSafe(format!(
            "SELECT p.owner_id{SCOPE} FOR UPDATE"
        )))
        .bind(p)
        .bind(c.business)
        .bind(c.user)
        .bind(c.business)
        .fetch_optional(&mut *tx)
        .await?;
        if owner != Some(c.user) {
            return Ok(false);
        }
        sqlx::query("UPDATE flow_projects SET business_id=IF(is_personal AND business_id=owner_id,?,business_id),owner_id=? WHERE id=? AND owner_id=?")
            .bind(c.business).bind(user).bind(p).bind(c.user).execute(&mut *tx).await?;
        tx.commit().await?;
        Ok(true)
    }
    pub async fn project_roster(
        &self,
        c: Caller,
        p: i64,
        page: &Page,
        v2: bool,
    ) -> sqlx::Result<Option<(Vec<ProjectMember>, i64)>> {
        let allowed = if v2 {
            let board = match self.project(c.business, p).await {
                Ok(board) => board,
                Err(sqlx::Error::RowNotFound) => return Ok(None),
                Err(e) => return Err(e),
            };
            self.project_visible(c, &board).await?
        } else {
            sqlx::query(sqlx::AssertSqlSafe(format!("SELECT 1{SCOPE} AND (p.owner_id=? OR EXISTS(SELECT 1 FROM flow_project_members WHERE project_id=p.id AND user_id=?) OR EXISTS(SELECT 1 FROM flow_workspace_members WHERE workspace_id=p.workspace_id AND user_id=?))")))
                .bind(p).bind(c.business).bind(c.user).bind(c.business).bind(c.user).bind(c.user).bind(c.user).fetch_optional(&self.0).await?.is_some()
        };
        if !allowed {
            return Ok(None);
        }
        let total =
            sqlx::query_scalar("SELECT COUNT(*) FROM flow_project_members WHERE project_id=?")
                .bind(p)
                .fetch_one(&self.0)
                .await?;
        let rows=sqlx::query("SELECT id,user_id,COALESCE(role,''),COALESCE(DATE_FORMAT(joined_at,'%Y-%m-%dT%H:%i:%sZ'),'0001-01-01T00:00:00Z') FROM flow_project_members WHERE project_id=? ORDER BY joined_at LIMIT ? OFFSET ?")
            .bind(p).bind(page.limit).bind(page.offset().min(i32::MAX.into())).try_map(|r:sqlx::mysql::MySqlRow|{
                let raw=r.try_get::<&str,_>(2)?;
                Ok(ProjectMember{id:r.try_get(0)?,project_id:p,user_id:r.try_get(1)?,role:role(raw).unwrap_or(raw).into(),added_at:r.try_get(3)?,..Default::default()})
            }).fetch_all(&self.0).await?;
        Ok(Some((rows, total)))
    }
    pub async fn change_project_member(
        &self,
        c: Caller,
        p: i64,
        user: i64,
        role: Option<&str>,
        add: bool,
    ) -> Result<bool, Error> {
        if role.is_some() && self.system_project(c.business, p).await? {
            return Err(CLOSED_PROJECT);
        }
        let mut tx = self.0.begin().await?;
        if sqlx::query(sqlx::AssertSqlSafe(format!("SELECT 1{SCOPE} FOR UPDATE")))
            .bind(p)
            .bind(c.business)
            .bind(c.user)
            .bind(c.business)
            .fetch_optional(&mut *tx)
            .await?
            .is_none()
        {
            return Ok(false);
        }
        let result=match role{
            Some(role) if add=>sqlx::query("INSERT INTO flow_project_members(project_id,user_id,role) VALUES(?,?,?) ON DUPLICATE KEY UPDATE role=VALUES(role)").bind(p).bind(user).bind(role),
            Some(role)=>sqlx::query("UPDATE flow_project_members SET role=? WHERE project_id=? AND user_id=?").bind(role).bind(p).bind(user),
            None=>sqlx::query("DELETE FROM flow_project_members WHERE project_id=? AND user_id=?").bind(p).bind(user)
        }.execute(&mut *tx).await?;
        tx.commit().await?;
        Ok(result.rows_affected() > 0)
    }
}
