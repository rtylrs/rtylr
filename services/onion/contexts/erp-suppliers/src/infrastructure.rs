use async_trait::async_trait;
use chrono::NaiveDateTime;
use sqlx::mysql::{MySqlPool, MySqlRow};
use sqlx::Row;

use crate::application::SupplierRepository;
use crate::domain::{Supplier, SupplierInput, SUPPLIER_NOT_FOUND};

#[derive(Clone)]
pub struct SqlxSupplierRepository {
    pool: MySqlPool,
}

impl SqlxSupplierRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }
}

fn optional(value: &str) -> Option<&str> {
    if value.is_empty() {
        None
    } else {
        Some(value)
    }
}

const SUPPLIER_COLUMNS: &str = "CAST(id AS SIGNED), CAST(owner_id AS SIGNED), \
     CAST(business_id AS SIGNED), name, email, phone, address, city, country, \
     tax_id, payment_terms, notes, CAST(is_active AS SIGNED), \
     CAST(created_at AS DATETIME), CAST(updated_at AS DATETIME)";

fn supplier_from_row(row: &MySqlRow) -> Result<Supplier, String> {
    Ok(Supplier {
        id: row.try_get::<i64, _>(0).map_err(|e| e.to_string())?,
        owner_id: row.try_get::<i64, _>(1).map_err(|e| e.to_string())?,
        business_id: row.try_get::<i64, _>(2).map_err(|e| e.to_string())?,
        name: row.try_get::<String, _>(3).map_err(|e| e.to_string())?,
        email: row
            .try_get::<Option<String>, _>(4)
            .map_err(|e| e.to_string())?
            .unwrap_or_default(),
        phone: row
            .try_get::<Option<String>, _>(5)
            .map_err(|e| e.to_string())?
            .unwrap_or_default(),
        address: row
            .try_get::<Option<String>, _>(6)
            .map_err(|e| e.to_string())?
            .unwrap_or_default(),
        city: row
            .try_get::<Option<String>, _>(7)
            .map_err(|e| e.to_string())?
            .unwrap_or_default(),
        country: row
            .try_get::<Option<String>, _>(8)
            .map_err(|e| e.to_string())?
            .unwrap_or_default(),
        tax_id: row
            .try_get::<Option<String>, _>(9)
            .map_err(|e| e.to_string())?
            .unwrap_or_default(),
        payment_terms: row
            .try_get::<Option<String>, _>(10)
            .map_err(|e| e.to_string())?
            .unwrap_or_default(),
        notes: row
            .try_get::<Option<String>, _>(11)
            .map_err(|e| e.to_string())?
            .unwrap_or_default(),
        is_active: row
            .try_get::<Option<i64>, _>(12)
            .map_err(|e| e.to_string())?
            .map(|value| value != 0)
            .unwrap_or(false),
        created_at: row
            .try_get::<Option<NaiveDateTime>, _>(13)
            .map_err(|e| e.to_string())?,
        updated_at: row
            .try_get::<Option<NaiveDateTime>, _>(14)
            .map_err(|e| e.to_string())?,
    })
}

#[async_trait]
impl SupplierRepository for SqlxSupplierRepository {
    async fn list_suppliers(
        &self,
        business_id: i64,
        limit: i32,
        offset: i32,
    ) -> Result<(Vec<Supplier>, bool), String> {
        let query = format!(
            "SELECT {SUPPLIER_COLUMNS} FROM erp_suppliers \
             WHERE business_id = ? ORDER BY name ASC, id ASC LIMIT ? OFFSET ?"
        );
        let rows = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(business_id)
            .bind(i64::from(limit) + 1)
            .bind(i64::from(offset))
            .fetch_all(&self.pool)
            .await
            .map_err(|error| error.to_string())?;
        let mut suppliers = Vec::with_capacity(rows.len());
        for row in rows {
            suppliers.push(supplier_from_row(&row)?);
        }
        let limit = usize::try_from(limit).unwrap_or(0);
        let has_more = suppliers.len() > limit;
        if has_more {
            suppliers.truncate(limit);
        }
        Ok((suppliers, has_more))
    }

    async fn get_supplier_by_id(&self, business_id: i64, id: i64) -> Result<Supplier, String> {
        let query = format!(
            "SELECT {SUPPLIER_COLUMNS} FROM erp_suppliers \
             WHERE business_id = ? AND id = ? ORDER BY id ASC LIMIT 1"
        );
        let row = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(business_id)
            .bind(id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|error| error.to_string())?;
        match row {
            Some(row) => supplier_from_row(&row),
            None => Err(SUPPLIER_NOT_FOUND.to_string()),
        }
    }

    async fn create_supplier(
        &self,
        business_id: i64,
        input: &SupplierInput,
    ) -> Result<i64, String> {
        let mut tx = self.pool.begin().await.map_err(|error| error.to_string())?;
        let result = sqlx::query(
            "INSERT INTO erp_suppliers \
               (owner_id, business_id, name, email, phone, address, city, country, \
                tax_id, payment_terms, notes, is_active) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(business_id)
        .bind(business_id)
        .bind(&input.name)
        .bind(optional(&input.email))
        .bind(optional(&input.phone))
        .bind(optional(&input.address))
        .bind(optional(&input.city))
        .bind(optional(&input.country))
        .bind(optional(&input.tax_id))
        .bind(optional(&input.payment_terms))
        .bind(optional(&input.notes))
        .bind(input.is_active)
        .execute(&mut *tx)
        .await
        .map_err(|error| error.to_string())?;
        let id = result.last_insert_id() as i64;
        tx.commit().await.map_err(|error| error.to_string())?;
        Ok(id)
    }

    async fn update_supplier(
        &self,
        business_id: i64,
        id: i64,
        input: &SupplierInput,
    ) -> Result<(), String> {
        let mut tx = self.pool.begin().await.map_err(|error| error.to_string())?;
        sqlx::query(
            "UPDATE erp_suppliers \
             SET name = ?, email = ?, phone = ?, address = ?, city = ?, country = ?, \
                 tax_id = ?, payment_terms = ?, notes = ?, is_active = ? \
             WHERE business_id = ? AND id = ?",
        )
        .bind(&input.name)
        .bind(optional(&input.email))
        .bind(optional(&input.phone))
        .bind(optional(&input.address))
        .bind(optional(&input.city))
        .bind(optional(&input.country))
        .bind(optional(&input.tax_id))
        .bind(optional(&input.payment_terms))
        .bind(optional(&input.notes))
        .bind(input.is_active)
        .bind(business_id)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(|error| error.to_string())?;
        tx.commit().await.map_err(|error| error.to_string())?;
        Ok(())
    }

    async fn delete_supplier(&self, business_id: i64, id: i64) -> Result<(), String> {
        let mut tx = self.pool.begin().await.map_err(|error| error.to_string())?;
        sqlx::query("DELETE FROM erp_suppliers WHERE business_id = ? AND id = ?")
            .bind(business_id)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(|error| error.to_string())?;
        tx.commit().await.map_err(|error| error.to_string())?;
        Ok(())
    }
}
