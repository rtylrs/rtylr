use super::{Page, Store};
use crate::domain::filters;
use sqlx::Row;
use voxie_contracts::contracts::flow::view::v2::types::View;
const ACCESS:&str=" WHERE id=? AND business_id=? AND (created_by=? OR EXISTS(SELECT 1 FROM flow_workspaces w WHERE w.id=flow_views.workspace_id AND w.owner_id=?) OR EXISTS(SELECT 1 FROM flow_workspace_members m WHERE m.workspace_id=flow_views.workspace_id AND m.user_id=?))";
impl Store {
    pub async fn views(
        &self,
        b: i64,
        u: i64,
        w: Option<i64>,
        page: &Page,
    ) -> sqlx::Result<(Vec<View>, i64)> {
        let order = if w.is_some() { "ASC" } else { "DESC" };
        let rows=sqlx::query(sqlx::AssertSqlSafe(format!("SELECT id,name,COALESCE(icon,''),COALESCE(CAST(filters AS CHAR),'{{}}'),COALESCE(group_by,''),COALESCE(sort_by,''),COALESCE(sort_dir,?),COALESCE(visibility,'shared') FROM flow_views
            WHERE business_id=? AND (? IS NULL OR workspace_id=?) AND (COALESCE(visibility,'shared')<>'private' OR created_by=?) ORDER BY created_at {order} LIMIT ? OFFSET ?")))
            .bind(if w.is_some(){""}else{"asc"}).bind(b).bind(w).bind(w).bind(u).bind(page.limit).bind(page.offset().min(i32::MAX.into()))
            .try_map(|r:sqlx::mysql::MySqlRow|Ok(View{id:r.try_get(0)?,name:r.try_get(1)?,icon:r.try_get(2)?,filters:filters(r.try_get(3)?,w.is_none()),group_by:r.try_get(4)?,sort_by:r.try_get(5)?,sort_dir:r.try_get(6)?,visibility:r.try_get(7)?})).fetch_all(&self.0).await?;
        // v1 counts the workspace; v2 reports only the visible page length.
        let total = if let Some(w) = w {
            sqlx::query_scalar(
                "SELECT COUNT(*) FROM flow_views WHERE business_id=? AND workspace_id=?",
            )
            .bind(b)
            .bind(w)
            .fetch_one(&self.0)
            .await?
        } else {
            rows.len() as i64
        };
        Ok((rows, total))
    }
    pub async fn create_view(
        &self,
        b: i64,
        u: i64,
        w: Option<i64>,
        mut v: View,
    ) -> sqlx::Result<View> {
        v.id=sqlx::query("INSERT INTO flow_views(owner_id,business_id,workspace_id,name,icon,filters,group_by,sort_by,sort_dir,visibility,created_by) VALUES(?,?,?,?,NULLIF(?,''),?,NULLIF(?,''),NULLIF(?,''),NULLIF(?,''),COALESCE(NULLIF(?,''),'shared'),?)")
            .bind(if w.is_some(){b}else{0}).bind(b).bind(w.unwrap_or_default()).bind(&v.name).bind(&v.icon).bind(&v.filters).bind(&v.group_by).bind(&v.sort_by).bind(&v.sort_dir).bind(&v.visibility).bind(u).execute(&self.0).await?.last_insert_id() as i64;
        if w.is_some() {
            v.visibility.clear()
        }
        Ok(v)
    }
    pub async fn update_view(&self, b: i64, u: i64, v: View) -> sqlx::Result<bool> {
        let sql=format!("UPDATE flow_views SET name=?,icon=NULLIF(?,''),filters=?,group_by=NULLIF(?,''),sort_by=NULLIF(?,''),sort_dir=NULLIF(?,''),visibility=COALESCE(NULLIF(?,''),'shared'){ACCESS}
            AND NOT (BINARY name <=> BINARY ? AND BINARY icon <=> BINARY NULLIF(?,'') AND filters <=> CAST(? AS JSON) AND BINARY group_by <=> BINARY NULLIF(?,'') AND BINARY sort_by <=> BINARY NULLIF(?,'') AND sort_dir <=> NULLIF(?,'') AND visibility <=> COALESCE(NULLIF(?,''),'shared'))");
        Ok(sqlx::query(sqlx::AssertSqlSafe(sql.as_str()))
            .bind(&v.name)
            .bind(&v.icon)
            .bind(&v.filters)
            .bind(&v.group_by)
            .bind(&v.sort_by)
            .bind(&v.sort_dir)
            .bind(&v.visibility)
            .bind(v.id)
            .bind(b)
            .bind(u)
            .bind(u)
            .bind(u)
            .bind(&v.name)
            .bind(&v.icon)
            .bind(&v.filters)
            .bind(&v.group_by)
            .bind(&v.sort_by)
            .bind(&v.sort_dir)
            .bind(&v.visibility)
            .execute(&self.0)
            .await?
            .rows_affected()
            > 0)
    }
    pub async fn delete_view(&self, b: i64, u: i64, id: i64) -> sqlx::Result<bool> {
        Ok(sqlx::query(sqlx::AssertSqlSafe(format!(
            "DELETE FROM flow_views{ACCESS}"
        )))
        .bind(id)
        .bind(b)
        .bind(u)
        .bind(u)
        .bind(u)
        .execute(&self.0)
        .await?
        .rows_affected()
            > 0)
    }
}
