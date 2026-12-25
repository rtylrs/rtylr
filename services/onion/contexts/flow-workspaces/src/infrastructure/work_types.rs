use super::Store;
use crate::domain::TypeError;
use sqlx::Row;
use voxie_contracts::contracts::flow::time::v2::types::WorkType;

const READ:&str="SELECT id,parent_id,name,COALESCE(description,''),hr_category_id,sort_order,archived FROM flow_work_types WHERE business_id=?";
fn decode(r: sqlx::mysql::MySqlRow) -> sqlx::Result<WorkType> {
    Ok(WorkType {
        id: r.try_get(0)?,
        parent_id: r.try_get(1)?,
        name: r.try_get(2)?,
        description: r.try_get(3)?,
        hr_category_id: r.try_get(4)?,
        sort_order: r.try_get(5)?,
        archived: r.try_get(6)?,
    })
}
impl Store {
    pub async fn work_types(&self, b: i64, all: bool) -> sqlx::Result<Vec<WorkType>> {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "{READ} AND (archived=FALSE OR ?) ORDER BY sort_order,name"
        )))
        .bind(b)
        .bind(all)
        .try_map(decode)
        .fetch_all(&self.0)
        .await
    }
    pub async fn archive_type(&self, b: i64, id: i64) -> sqlx::Result<bool> {
        Ok(sqlx::query("UPDATE flow_work_types SET archived=TRUE WHERE business_id=? AND id=? AND archived=FALSE").bind(b).bind(id).execute(&self.0).await?.rows_affected()>0)
    }
    pub async fn save_type(&self, b: i64, f: WorkType) -> Result<WorkType, TypeError> {
        let mut tx = self.0.begin().await?;
        let parent = f.parent_id.filter(|v| *v > 0);
        let category = f.hr_category_id.filter(|v| *v > 0);
        if let Some(p) = parent {
            let grandparent = sqlx::query_scalar::<_, Option<i64>>(
                "SELECT parent_id FROM flow_work_types WHERE business_id=? AND id=? FOR UPDATE",
            )
            .bind(b)
            .bind(p)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(TypeError::MissingParent)?;
            if grandparent.unwrap_or_default()>0 || (f.id>0 && sqlx::query("SELECT id FROM flow_work_types WHERE business_id=? AND parent_id=? LIMIT 1 FOR UPDATE").bind(b).bind(f.id).fetch_optional(&mut *tx).await?.is_some()){
                return Err(TypeError::TooDeep)
            }
        }
        let id = if f.id == 0 {
            sqlx::query("INSERT INTO flow_work_types(workspace_id,business_id,parent_id,name,description,hr_category_id,sort_order) VALUES(0,?,?,?,NULLIF(?,''),?,?)").bind(b).bind(parent).bind(f.name).bind(f.description).bind(category).bind(f.sort_order).execute(&mut *tx).await?.last_insert_id() as i64
        } else {
            sqlx::query("UPDATE flow_work_types SET parent_id=?,name=?,description=NULLIF(?,''),hr_category_id=?,sort_order=?,archived=? WHERE business_id=? AND id=?").bind(parent).bind(f.name).bind(f.description).bind(category).bind(f.sort_order).bind(f.archived).bind(b).bind(f.id).execute(&mut *tx).await?;
            f.id
        };
        let saved = sqlx::query(sqlx::AssertSqlSafe(format!("{READ} AND id=?")))
            .bind(b)
            .bind(id)
            .try_map(decode)
            .fetch_one(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(saved)
    }
}
