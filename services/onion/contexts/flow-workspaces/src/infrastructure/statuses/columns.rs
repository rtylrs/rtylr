use super::{Caller, Error, Store};
use sqlx::Row;
use voxie_contracts::contracts::flow::project::v1::types::ProjectColumn;
impl Store {
    pub async fn columns(
        &self,
        c: Caller,
        p: i64,
        limit: i32,
        offset: i64,
    ) -> Result<(Vec<ProjectColumn>, i64), Error> {
        let total = self.statuses(c, p).await?.len() as i64;
        let rows=sqlx::query("SELECT id,name,color,sort_order,COALESCE(DATE_FORMAT(created_at,'%Y-%m-%dT%H:%i:%sZ'),'0001-01-01T00:00:00Z'),COALESCE(DATE_FORMAT(updated_at,'%Y-%m-%dT%H:%i:%sZ'),'0001-01-01T00:00:00Z') FROM flow_statuses WHERE business_id=? AND project_id=? ORDER BY sort_order,id LIMIT ? OFFSET ?")
        .bind(c.business).bind(p).bind(limit).bind(offset.min(i32::MAX.into())).try_map(|r:sqlx::mysql::MySqlRow|Ok(ProjectColumn{id:r.try_get(0)?,project_id:p,workspace_id:0,name:r.try_get(1)?,color:r.try_get(2)?,sort_order:r.try_get(3)?,created_at:r.try_get(4)?,updated_at:r.try_get(5)?})).fetch_all(&self.0).await?;
        Ok((rows, total))
    }
    pub async fn create_column(
        &self,
        c: Caller,
        mut col: ProjectColumn,
        legacy: bool,
    ) -> Result<ProjectColumn, Error> {
        let p = col.project_id;
        if !self.project_writer(c, p, false).await? {
            return Err(Error::Denied);
        }
        let workspace: i64 = sqlx::query_scalar(
            "SELECT workspace_id FROM flow_projects WHERE business_id=? AND id=?",
        )
        .bind(c.business)
        .bind(p)
        .fetch_optional(&self.0)
        .await?
        .ok_or(Error::Denied)?;
        if legacy && (workspace == 0 || workspace != col.workspace_id) {
            return Err(Error::Invalid("Invalid workspace_id"));
        }
        if col.color.is_empty() {
            col.color = "#6b7280".into()
        }
        col.id=sqlx::query("INSERT INTO flow_statuses(business_id,project_id,name,bucket,legacy_status,color,sort_order,is_default,created_by) VALUES(?,?,?,'active','in_progress',?,?,FALSE,?)")
            .bind(c.business).bind(p).bind(col.name.trim()).bind(&col.color).bind(col.sort_order).bind(c.user).execute(&self.0).await?.last_insert_id() as i64;
        col.created_at = "0001-01-01T00:00:00Z".into();
        col.updated_at = col.created_at.clone();
        Ok(self
            .columns(c, p, 500, 0)
            .await?
            .0
            .into_iter()
            .find(|v| v.id == col.id)
            .unwrap_or(col))
    }
    pub(super) async fn column_project(&self, c: Caller, id: i64) -> Result<i64, Error> {
        let p =
            sqlx::query_scalar("SELECT project_id FROM flow_statuses WHERE business_id=? AND id=?")
                .bind(c.business)
                .bind(id)
                .fetch_optional(&self.0)
                .await?
                .ok_or(Error::Denied)?;
        if !self.project_writer(c, p, false).await? {
            return Err(Error::Denied);
        }
        Ok(p)
    }
    pub async fn update_column(
        &self,
        c: Caller,
        id: i64,
        name: &str,
        color: &str,
        order: i32,
    ) -> Result<i64, Error> {
        let p = self.column_project(c, id).await?;
        let result=sqlx::query("UPDATE flow_statuses SET name=?,color=COALESCE(NULLIF(?,''),color),sort_order=? WHERE business_id=? AND project_id=? AND id=?")
            .bind(name.trim()).bind(color).bind(order).bind(c.business).bind(p).bind(id).execute(&self.0).await?;
        if result.rows_affected() == 0 {
            return Err(Error::Denied);
        }
        Ok(p)
    }
}
