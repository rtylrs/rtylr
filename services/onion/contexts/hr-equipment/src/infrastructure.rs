use async_trait::async_trait;
use chrono::{NaiveDate, NaiveDateTime};
use sqlx::mysql::MySqlPool;
use sqlx::Row;

use crate::application::EquipmentRepository;
use crate::domain::{
    is_valid_asset_condition, parse_date_strict, ApprovalChainInfo, ApprovalLevelInfo, AssetRecord,
    CreateAssetParams, CreateEquipmentRequestParams, EquipmentError, EquipmentRequestRecord,
    ListAssetsParams, ListEquipmentRequestsParams, ASSET_CONDITION_GOOD, ASSET_STATUS_AVAILABLE,
};

const EQUIPMENT_REQUEST_COLUMNS: &str = "CAST(id AS SIGNED), CAST(owner_id AS SIGNED), \
    CAST(business_id AS SIGNED), CAST(employee_id AS SIGNED), item_name, \
    CAST(quantity AS SIGNED), reason, status, \
    CAST(current_approval_level AS SIGNED), CAST(approved_by AS SIGNED), rejection_reason, \
    CAST(needed_by_date AS CHAR), CAST(created_at AS DATETIME), \
    CAST(updated_at AS DATETIME)";

const ASSET_COLUMNS: &str = "CAST(id AS SIGNED), CAST(owner_id AS SIGNED), \
    CAST(business_id AS SIGNED), name, category, serial_number, CAST(location_id AS SIGNED), \
    CAST(assigned_to AS SIGNED), status, `condition`, CAST(purchase_date AS CHAR), \
    CAST(purchase_price AS CHAR), notes, CAST(created_at AS DATETIME), \
    CAST(updated_at AS DATETIME)";

#[derive(Clone)]
pub struct SqlxEquipmentRepository {
    pool: MySqlPool,
}

impl SqlxEquipmentRepository {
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

fn parse_date_opt(value: &str) -> Option<NaiveDate> {
    if value.is_empty() {
        return None;
    }
    parse_date_strict(value)
}

fn decimal_to_minor_units(raw: Option<String>) -> i64 {
    let value = raw.unwrap_or_default();
    if value.is_empty() {
        return 0;
    }
    match value.parse::<f64>() {
        Ok(parsed) => (parsed * 100.0 + 0.5) as i64,
        Err(_) => 0,
    }
}

fn equipment_request_from_row(
    row: &sqlx::mysql::MySqlRow,
) -> Result<EquipmentRequestRecord, EquipmentError> {
    Ok(EquipmentRequestRecord {
        id: row
            .try_get::<i64, _>(0)
            .map_err(|e| EquipmentError::Other(e.to_string()))?,
        owner_id: row
            .try_get::<i64, _>(1)
            .map_err(|e| EquipmentError::Other(e.to_string()))?,
        business_id: row
            .try_get::<i64, _>(2)
            .map_err(|e| EquipmentError::Other(e.to_string()))?,
        employee_id: row
            .try_get::<i64, _>(3)
            .map_err(|e| EquipmentError::Other(e.to_string()))?,
        item_name: row
            .try_get::<String, _>(4)
            .map_err(|e| EquipmentError::Other(e.to_string()))?,
        quantity: row
            .try_get::<i64, _>(5)
            .map_err(|e| EquipmentError::Other(e.to_string()))? as i32,
        reason: row
            .try_get::<Option<String>, _>(6)
            .map_err(|e| EquipmentError::Other(e.to_string()))?
            .unwrap_or_default(),
        status: row
            .try_get::<String, _>(7)
            .map_err(|e| EquipmentError::Other(e.to_string()))?,
        current_approval_level: row
            .try_get::<i64, _>(8)
            .map_err(|e| EquipmentError::Other(e.to_string()))?
            as i32,
        approved_by: row
            .try_get::<Option<i64>, _>(9)
            .map_err(|e| EquipmentError::Other(e.to_string()))?
            .unwrap_or(0),
        rejection_reason: row
            .try_get::<Option<String>, _>(10)
            .map_err(|e| EquipmentError::Other(e.to_string()))?
            .unwrap_or_default(),
        needed_by_date: row
            .try_get::<Option<String>, _>(11)
            .map_err(|e| EquipmentError::Other(e.to_string()))?
            .unwrap_or_default(),
        created_at: row
            .try_get::<Option<NaiveDateTime>, _>(12)
            .map_err(|e| EquipmentError::Other(e.to_string()))?,
        updated_at: row
            .try_get::<Option<NaiveDateTime>, _>(13)
            .map_err(|e| EquipmentError::Other(e.to_string()))?,
    })
}

fn asset_from_row(row: &sqlx::mysql::MySqlRow) -> Result<AssetRecord, EquipmentError> {
    Ok(AssetRecord {
        id: row
            .try_get::<i64, _>(0)
            .map_err(|e| EquipmentError::Other(e.to_string()))?,
        owner_id: row
            .try_get::<i64, _>(1)
            .map_err(|e| EquipmentError::Other(e.to_string()))?,
        business_id: row
            .try_get::<i64, _>(2)
            .map_err(|e| EquipmentError::Other(e.to_string()))?,
        name: row
            .try_get::<String, _>(3)
            .map_err(|e| EquipmentError::Other(e.to_string()))?,
        category: row
            .try_get::<String, _>(4)
            .map_err(|e| EquipmentError::Other(e.to_string()))?,
        serial_number: row
            .try_get::<Option<String>, _>(5)
            .map_err(|e| EquipmentError::Other(e.to_string()))?
            .unwrap_or_default(),
        location_id: row
            .try_get::<Option<i64>, _>(6)
            .map_err(|e| EquipmentError::Other(e.to_string()))?
            .unwrap_or(0),
        assigned_to: row
            .try_get::<Option<i64>, _>(7)
            .map_err(|e| EquipmentError::Other(e.to_string()))?
            .unwrap_or(0),
        status: row
            .try_get::<String, _>(8)
            .map_err(|e| EquipmentError::Other(e.to_string()))?,
        condition: row
            .try_get::<String, _>(9)
            .map_err(|e| EquipmentError::Other(e.to_string()))?,
        purchase_date: row
            .try_get::<Option<String>, _>(10)
            .map_err(|e| EquipmentError::Other(e.to_string()))?
            .unwrap_or_default(),
        purchase_price_minor_units: decimal_to_minor_units(
            row.try_get::<Option<String>, _>(11)
                .map_err(|e| EquipmentError::Other(e.to_string()))?,
        ),
        notes: row
            .try_get::<Option<String>, _>(12)
            .map_err(|e| EquipmentError::Other(e.to_string()))?
            .unwrap_or_default(),
        created_at: row
            .try_get::<Option<NaiveDateTime>, _>(13)
            .map_err(|e| EquipmentError::Other(e.to_string()))?,
        updated_at: row
            .try_get::<Option<NaiveDateTime>, _>(14)
            .map_err(|e| EquipmentError::Other(e.to_string()))?,
    })
}

/// The total when this page is the last one, so the count query can be skipped.
fn total_from_page(rows: usize, limit: i32, offset: i32) -> Option<i64> {
    let rows = rows as i64;
    let is_last = rows < i64::from(limit) && (rows > 0 || offset == 0);
    is_last.then(|| i64::from(offset) + rows)
}

#[async_trait]
impl EquipmentRepository for SqlxEquipmentRepository {
    async fn create_equipment_request(
        &self,
        business_id: i64,
        params: &CreateEquipmentRequestParams,
    ) -> Result<EquipmentRequestRecord, EquipmentError> {
        let needed_by_date = parse_date_opt(&params.needed_by_date);
        let result = sqlx::query(
            "INSERT INTO hr_equipment_requests \
               (owner_id, business_id, employee_id, item_name, quantity, reason, needed_by_date) \
             VALUES (?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(business_id)
        .bind(business_id)
        .bind(params.employee_id)
        .bind(&params.item_name)
        .bind(params.quantity)
        .bind(optional(&params.reason))
        .bind(needed_by_date)
        .execute(&self.pool)
        .await
        .map_err(|error| EquipmentError::Other(error.to_string()))?;
        let id = result.last_insert_id() as i64;
        self.get_equipment_request(business_id, id).await
    }

    async fn get_equipment_request(
        &self,
        business_id: i64,
        id: i64,
    ) -> Result<EquipmentRequestRecord, EquipmentError> {
        let query = format!(
            "SELECT {EQUIPMENT_REQUEST_COLUMNS} FROM hr_equipment_requests \
             WHERE business_id = ? AND id = ?"
        );
        let row = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(business_id)
            .bind(id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|error| EquipmentError::Other(error.to_string()))?;
        let Some(row) = row else {
            return Err(EquipmentError::RequestNotFound);
        };
        equipment_request_from_row(&row)
    }

    async fn list_equipment_requests(
        &self,
        business_id: i64,
        params: &ListEquipmentRequestsParams,
    ) -> Result<(Vec<EquipmentRequestRecord>, i64), EquipmentError> {
        let has_employee = params.employee_id != 0;
        let has_status = !params.status.is_empty();
        let (count_sql, list_sql) = match (has_employee, has_status) {
            (true, true) => (
                "SELECT COUNT(*) AS total FROM hr_equipment_requests \
                 WHERE business_id = ? AND employee_id = ? AND status = ?",
                format!(
                    "SELECT {EQUIPMENT_REQUEST_COLUMNS} FROM hr_equipment_requests \
                     WHERE business_id = ? AND employee_id = ? AND status = ? \
                     ORDER BY created_at DESC, id DESC LIMIT ? OFFSET ?"
                ),
            ),
            (true, false) => (
                "SELECT COUNT(*) AS total FROM hr_equipment_requests \
                 WHERE business_id = ? AND employee_id = ?",
                format!(
                    "SELECT {EQUIPMENT_REQUEST_COLUMNS} FROM hr_equipment_requests \
                     WHERE business_id = ? AND employee_id = ? \
                     ORDER BY created_at DESC, id DESC LIMIT ? OFFSET ?"
                ),
            ),
            (false, true) => (
                "SELECT COUNT(*) AS total FROM hr_equipment_requests \
                 WHERE business_id = ? AND status = ?",
                format!(
                    "SELECT {EQUIPMENT_REQUEST_COLUMNS} FROM hr_equipment_requests \
                     WHERE business_id = ? AND status = ? \
                     ORDER BY created_at DESC, id DESC LIMIT ? OFFSET ?"
                ),
            ),
            (false, false) => (
                "SELECT COUNT(*) AS total FROM hr_equipment_requests WHERE business_id = ?",
                format!(
                    "SELECT {EQUIPMENT_REQUEST_COLUMNS} FROM hr_equipment_requests \
                     WHERE business_id = ? \
                     ORDER BY created_at DESC, id DESC LIMIT ? OFFSET ?"
                ),
            ),
        };

        let rows = match (has_employee, has_status) {
            (true, true) => {
                sqlx::query(sqlx::AssertSqlSafe(list_sql.as_str()))
                    .bind(business_id)
                    .bind(params.employee_id)
                    .bind(&params.status)
                    .bind(params.limit)
                    .bind(params.offset)
                    .fetch_all(&self.pool)
                    .await
            }
            (true, false) => {
                sqlx::query(sqlx::AssertSqlSafe(list_sql.as_str()))
                    .bind(business_id)
                    .bind(params.employee_id)
                    .bind(params.limit)
                    .bind(params.offset)
                    .fetch_all(&self.pool)
                    .await
            }
            (false, true) => {
                sqlx::query(sqlx::AssertSqlSafe(list_sql.as_str()))
                    .bind(business_id)
                    .bind(&params.status)
                    .bind(params.limit)
                    .bind(params.offset)
                    .fetch_all(&self.pool)
                    .await
            }
            (false, false) => {
                sqlx::query(sqlx::AssertSqlSafe(list_sql.as_str()))
                    .bind(business_id)
                    .bind(params.limit)
                    .bind(params.offset)
                    .fetch_all(&self.pool)
                    .await
            }
        }
        .map_err(|error| EquipmentError::Other(error.to_string()))?;

        let mut records = Vec::with_capacity(rows.len());
        for row in &rows {
            records.push(equipment_request_from_row(row)?);
        }
        if let Some(total) = total_from_page(records.len(), params.limit, params.offset) {
            return Ok((records, total));
        }
        let count_row = match (has_employee, has_status) {
            (true, true) => {
                sqlx::query(count_sql)
                    .bind(business_id)
                    .bind(params.employee_id)
                    .bind(&params.status)
                    .fetch_one(&self.pool)
                    .await
            }
            (true, false) => {
                sqlx::query(count_sql)
                    .bind(business_id)
                    .bind(params.employee_id)
                    .fetch_one(&self.pool)
                    .await
            }
            (false, true) => {
                sqlx::query(count_sql)
                    .bind(business_id)
                    .bind(&params.status)
                    .fetch_one(&self.pool)
                    .await
            }
            (false, false) => {
                sqlx::query(count_sql)
                    .bind(business_id)
                    .fetch_one(&self.pool)
                    .await
            }
        }
        .map_err(|error| EquipmentError::Other(error.to_string()))?;
        let total = count_row
            .try_get::<i64, _>(0)
            .map_err(|e| EquipmentError::Other(e.to_string()))?;
        Ok((records, total))
    }

    async fn update_equipment_request_status(
        &self,
        business_id: i64,
        id: i64,
        expected_level: i32,
        status: &str,
        level: i32,
        approved_by: i64,
        reason: &str,
    ) -> Result<(), EquipmentError> {
        let result = sqlx::query(
            "UPDATE hr_equipment_requests \
             SET status = ?, current_approval_level = ?, approved_by = ?, rejection_reason = ? \
             WHERE business_id = ? AND id = ? AND status = 'pending' \
               AND current_approval_level = ?",
        )
        .bind(status)
        .bind(level)
        .bind(if approved_by == 0 {
            None
        } else {
            Some(approved_by)
        })
        .bind(optional(reason))
        .bind(business_id)
        .bind(id)
        .bind(expected_level)
        .execute(&self.pool)
        .await
        .map_err(|error| EquipmentError::Other(error.to_string()))?;
        if result.rows_affected() == 0 {
            return Err(EquipmentError::RequestNotPending);
        }
        Ok(())
    }

    async fn create_asset(
        &self,
        business_id: i64,
        params: &CreateAssetParams,
    ) -> Result<AssetRecord, EquipmentError> {
        let mut condition = params.condition.trim().to_string();
        if condition.is_empty() {
            condition = ASSET_CONDITION_GOOD.to_string();
        }
        if !is_valid_asset_condition(&condition) {
            return Err(EquipmentError::InvalidAssetCondition);
        }
        let purchase_date = parse_date_opt(&params.purchase_date);
        let purchase_price = if params.purchase_price_minor_units == 0 {
            None
        } else {
            Some(format!(
                "{:.2}",
                params.purchase_price_minor_units as f64 / 100.0
            ))
        };
        let result = sqlx::query(
            "INSERT INTO hr_assets \
               (owner_id, business_id, name, category, serial_number, location_id, status, \
                `condition`, purchase_date, purchase_price, notes) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(business_id)
        .bind(business_id)
        .bind(&params.name)
        .bind(&params.category)
        .bind(optional(&params.serial_number))
        .bind(if params.location_id == 0 {
            None
        } else {
            Some(params.location_id)
        })
        .bind(ASSET_STATUS_AVAILABLE)
        .bind(&condition)
        .bind(purchase_date)
        .bind(purchase_price.as_deref())
        .bind(optional(&params.notes))
        .execute(&self.pool)
        .await
        .map_err(|error| EquipmentError::Other(error.to_string()))?;
        let id = result.last_insert_id() as i64;
        self.get_asset(business_id, id).await
    }

    async fn get_asset(&self, business_id: i64, id: i64) -> Result<AssetRecord, EquipmentError> {
        let query =
            format!("SELECT {ASSET_COLUMNS} FROM hr_assets WHERE business_id = ? AND id = ?");
        let row = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(business_id)
            .bind(id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|error| EquipmentError::Other(error.to_string()))?;
        let Some(row) = row else {
            return Err(EquipmentError::AssetNotFound);
        };
        asset_from_row(&row)
    }

    async fn list_assets(
        &self,
        business_id: i64,
        params: &ListAssetsParams,
    ) -> Result<(Vec<AssetRecord>, i64), EquipmentError> {
        let location_id = params.location_id.filter(|value| *value != 0);
        let status = params.status.as_deref().filter(|value| !value.is_empty());
        let condition = params
            .condition
            .as_deref()
            .filter(|value| !value.is_empty());
        let assigned_to = params.assigned_to.filter(|value| *value != 0);

        let query = format!(
            "SELECT {ASSET_COLUMNS} FROM hr_assets \
             WHERE business_id = ? \
               AND (? IS NULL OR location_id = ?) \
               AND (? IS NULL OR status = ?) \
               AND (? IS NULL OR `condition` = ?) \
               AND (? IS NULL OR assigned_to = ?) \
             ORDER BY name ASC, id ASC LIMIT ? OFFSET ?"
        );
        let rows = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(business_id)
            .bind(location_id)
            .bind(location_id)
            .bind(status)
            .bind(status)
            .bind(condition)
            .bind(condition)
            .bind(assigned_to)
            .bind(assigned_to)
            .bind(params.limit)
            .bind(params.offset)
            .fetch_all(&self.pool)
            .await
            .map_err(|error| EquipmentError::Other(error.to_string()))?;

        let mut records = Vec::with_capacity(rows.len());
        for row in &rows {
            records.push(asset_from_row(row)?);
        }
        if let Some(total) = total_from_page(records.len(), params.limit, params.offset) {
            return Ok((records, total));
        }
        let count_row = sqlx::query(
            "SELECT COUNT(*) AS total FROM hr_assets \
             WHERE business_id = ? \
               AND (? IS NULL OR location_id = ?) \
               AND (? IS NULL OR status = ?) \
               AND (? IS NULL OR `condition` = ?) \
               AND (? IS NULL OR assigned_to = ?)",
        )
        .bind(business_id)
        .bind(location_id)
        .bind(location_id)
        .bind(status)
        .bind(status)
        .bind(condition)
        .bind(condition)
        .bind(assigned_to)
        .bind(assigned_to)
        .fetch_one(&self.pool)
        .await
        .map_err(|error| EquipmentError::Other(error.to_string()))?;
        let total = count_row
            .try_get::<i64, _>(0)
            .map_err(|e| EquipmentError::Other(e.to_string()))?;
        Ok((records, total))
    }

    async fn assign_asset_to_employee(
        &self,
        business_id: i64,
        asset_id: i64,
        employee_id: i64,
    ) -> Result<(), EquipmentError> {
        sqlx::query(
            "UPDATE hr_assets SET assigned_to = ?, status = 'assigned' \
             WHERE business_id = ? AND id = ?",
        )
        .bind(employee_id)
        .bind(business_id)
        .bind(asset_id)
        .execute(&self.pool)
        .await
        .map_err(|error| EquipmentError::Other(error.to_string()))?;
        Ok(())
    }

    async fn unassign_asset(&self, business_id: i64, asset_id: i64) -> Result<(), EquipmentError> {
        sqlx::query(
            "UPDATE hr_assets SET assigned_to = NULL, status = 'available' \
             WHERE business_id = ? AND id = ?",
        )
        .bind(business_id)
        .bind(asset_id)
        .execute(&self.pool)
        .await
        .map_err(|error| EquipmentError::Other(error.to_string()))?;
        Ok(())
    }

    async fn employee_belongs_to_business(
        &self,
        business_id: i64,
        employee_id: i64,
    ) -> Result<bool, EquipmentError> {
        let row = sqlx::query(
            "SELECT CAST(business_id AS SIGNED) FROM hr_employees \
             WHERE business_id = ? AND id = ? LIMIT 1",
        )
        .bind(business_id)
        .bind(employee_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| EquipmentError::Other(error.to_string()))?;
        let Some(row) = row else {
            return Ok(false);
        };
        let target_business_id = row
            .try_get::<i64, _>(0)
            .map_err(|e| EquipmentError::Other(e.to_string()))?;
        Ok(target_business_id == business_id)
    }

    async fn employee_id_by_user_id(
        &self,
        business_id: i64,
        user_id: i64,
    ) -> Result<i64, EquipmentError> {
        let row = sqlx::query(
            "SELECT CAST(id AS SIGNED) FROM hr_employees \
             WHERE business_id = ? AND user_id = ? ORDER BY id ASC LIMIT 1",
        )
        .bind(business_id)
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| EquipmentError::Other(error.to_string()))?;
        let Some(row) = row else {
            return Err(EquipmentError::EmployeeNotFound);
        };
        row.try_get::<i64, _>(0)
            .map_err(|e| EquipmentError::Other(e.to_string()))
    }

    async fn employee_has_role(
        &self,
        business_id: i64,
        employee_id: i64,
        role_id: i64,
    ) -> Result<bool, EquipmentError> {
        let row = sqlx::query(
            "SELECT COUNT(*) FROM hr_employee_roles \
             WHERE business_id = ? AND employee_id = ? AND role_id = ?",
        )
        .bind(business_id)
        .bind(employee_id)
        .bind(role_id)
        .fetch_one(&self.pool)
        .await
        .map_err(|error| EquipmentError::Other(error.to_string()))?;
        let count = row
            .try_get::<i64, _>(0)
            .map_err(|e| EquipmentError::Other(e.to_string()))?;
        Ok(count > 0)
    }

    async fn get_approval_chain(
        &self,
        business_id: i64,
        request_type: &str,
    ) -> Result<Option<ApprovalChainInfo>, EquipmentError> {
        let chain_row = sqlx::query(
            "SELECT CAST(id AS SIGNED) FROM hr_approval_chains \
             WHERE business_id = ? AND request_type = ? LIMIT 1",
        )
        .bind(business_id)
        .bind(request_type)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| EquipmentError::Other(error.to_string()))?;
        let Some(chain_row) = chain_row else {
            return Ok(None);
        };
        let chain_id = chain_row
            .try_get::<i64, _>(0)
            .map_err(|e| EquipmentError::Other(e.to_string()))?;
        let rows = sqlx::query(
            "SELECT CAST(level_order AS SIGNED), approver_type, \
                    CAST(approver_role_id AS SIGNED), CAST(approver_employee_id AS SIGNED) \
             FROM hr_approval_chain_levels \
             WHERE business_id = ? AND approval_chain_id = ? \
             ORDER BY level_order ASC",
        )
        .bind(business_id)
        .bind(chain_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| EquipmentError::Other(error.to_string()))?;
        let mut levels = Vec::with_capacity(rows.len());
        for row in rows {
            levels.push(ApprovalLevelInfo {
                level_order: row
                    .try_get::<i64, _>(0)
                    .map_err(|e| EquipmentError::Other(e.to_string()))?
                    as i32,
                approver_type: row
                    .try_get::<Option<String>, _>(1)
                    .map_err(|e| EquipmentError::Other(e.to_string()))?
                    .unwrap_or_default(),
                approver_role_id: row
                    .try_get::<Option<i64>, _>(2)
                    .map_err(|e| EquipmentError::Other(e.to_string()))?
                    .unwrap_or(0),
                approver_employee_id: row
                    .try_get::<Option<i64>, _>(3)
                    .map_err(|e| EquipmentError::Other(e.to_string()))?
                    .unwrap_or(0),
            });
        }
        Ok(Some(ApprovalChainInfo {
            total_levels: levels.len() as i32,
            levels,
        }))
    }
}
