use crate::{domain::CategoryError, wire::ExpenseCategory};
use sqlx::{mysql::MySqlRow, MySqlPool, Row};
pub struct Store(pub MySqlPool);
pub mod records;
pub mod register;
pub mod review;
const CATEGORIES:&str="SELECT id,owner_id,name,COALESCE(color,''),COALESCE(DATE_FORMAT(created_at,'%Y-%m-%dT%H:%i:%sZ'),'0001-01-01T00:00:00Z') FROM finance_expense_categories WHERE business_id=?";
fn category(r: MySqlRow) -> sqlx::Result<ExpenseCategory> {
    Ok(ExpenseCategory {
        id: r.try_get(0)?,
        owner_id: r.try_get(1)?,
        name: r.try_get(2)?,
        color: r.try_get(3)?,
        created_at: r.try_get(4)?,
    })
}
impl Store {
    pub async fn categories(&self, b: i64) -> sqlx::Result<Vec<ExpenseCategory>> {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "{CATEGORIES} ORDER BY name,id"
        )))
        .bind(b)
        .fetch_all(&self.0)
        .await?
        .into_iter()
        .map(category)
        .collect()
    }
    pub async fn category(&self, b: i64, id: i64) -> Result<ExpenseCategory, CategoryError> {
        let r = sqlx::query(sqlx::AssertSqlSafe(format!("{CATEGORIES} AND id=?")))
            .bind(b)
            .bind(id)
            .fetch_optional(&self.0)
            .await?
            .ok_or(CategoryError::Missing)?;
        Ok(category(r)?)
    }
    pub async fn find(&self, b: i64, name: &str) -> sqlx::Result<Option<ExpenseCategory>> {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "{CATEGORIES} AND name=? ORDER BY id LIMIT 1"
        )))
        .bind(b)
        .bind(name)
        .fetch_optional(&self.0)
        .await?
        .map(category)
        .transpose()
    }
    pub async fn insert(
        &self,
        b: i64,
        actor: i64,
        name: &str,
        color: &str,
    ) -> Result<i64, CategoryError> {
        self.insert_with_icon(b, actor, name, color, "tag").await
    }
    pub async fn insert_with_icon(
        &self,
        b: i64,
        actor: i64,
        name: &str,
        color: &str,
        icon: &str,
    ) -> Result<i64, CategoryError> {
        sqlx::query("INSERT INTO finance_expense_categories(owner_id,business_id,name,color,icon) VALUES(?,?,?,NULLIF(?,''),?)").bind(actor).bind(b).bind(name).bind(color).bind(icon).execute(&self.0).await?.last_insert_id().try_into().map_err(|_|CategoryError::Storage)
    }
    pub async fn rename(
        &self,
        b: i64,
        id: i64,
        name: &str,
        color: &str,
    ) -> Result<(), CategoryError> {
        self.category(b, id).await?;
        if self.find(b, name).await?.is_some_and(|c| c.id != id) {
            return Err(CategoryError::Taken);
        }
        sqlx::query("UPDATE finance_expense_categories SET name=?,color=NULLIF(?,'') WHERE business_id=? AND id=?").bind(name).bind(color).bind(b).bind(id).execute(&self.0).await?;
        Ok(())
    }
    pub async fn remove_category(&self, b: i64, id: i64) -> Result<(), CategoryError> {
        let mut tx = self.0.begin().await?;
        sqlx::query(
            "SELECT id FROM finance_expense_categories WHERE business_id=? AND id=? FOR UPDATE",
        )
        .bind(b)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(CategoryError::Missing)?;
        if sqlx::query(
            "SELECT 1 FROM finance_expenses WHERE business_id=? AND category_id=? LIMIT 1",
        )
        .bind(b)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?
        .is_some()
        {
            return Err(CategoryError::InUse);
        }
        sqlx::query("DELETE FROM finance_expense_categories WHERE business_id=? AND id=?")
            .bind(b)
            .bind(id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(())
    }
}
