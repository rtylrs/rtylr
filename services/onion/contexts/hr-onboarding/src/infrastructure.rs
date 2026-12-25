use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{Duration, NaiveDate, NaiveDateTime};
use sqlx::mysql::{MySqlPool, MySqlRow};
use sqlx::{Executor, MySql, QueryBuilder, Row};

use crate::application::OnboardingRepository;
use crate::domain::{
    ChecklistItemRecord, ChecklistTemplateRecord, CreateTemplateItemParams, CreateTemplateParams,
    EmployeeChecklistItemRecord, EmployeeChecklistRecord, ListTemplatesParams, OnboardingError,
    UpdateTemplateParams, CHECKLIST_STATUS_COMPLETED,
};

const TEMPLATE_COLUMNS: &str = "CAST(id AS SIGNED), CAST(owner_id AS SIGNED), \
    CAST(business_id AS SIGNED), name, trigger_type, CAST(role_id AS SIGNED), \
    CAST(created_at AS DATETIME), CAST(updated_at AS DATETIME)";

const CHECKLIST_ITEM_COLUMNS: &str = "CAST(id AS SIGNED), CAST(owner_id AS SIGNED), \
    CAST(business_id AS SIGNED), CAST(template_id AS SIGNED), title, description, \
    assignee_role, CAST(due_offset_days AS SIGNED), CAST(requires_attachment AS SIGNED), \
    CAST(created_at AS DATETIME), CAST(updated_at AS DATETIME)";

const EMPLOYEE_CHECKLIST_COLUMNS: &str = "CAST(id AS SIGNED), CAST(owner_id AS SIGNED), \
    CAST(business_id AS SIGNED), CAST(employee_id AS SIGNED), CAST(template_id AS SIGNED), \
    status, CAST(triggered_at AS DATETIME), CAST(created_at AS DATETIME), \
    CAST(updated_at AS DATETIME)";

const EMPLOYEE_CHECKLIST_ITEM_COLUMNS: &str = "CAST(id AS SIGNED), CAST(owner_id AS SIGNED), \
    CAST(business_id AS SIGNED), CAST(employee_checklist_id AS SIGNED), \
    CAST(checklist_item_id AS SIGNED), CAST(assigned_to_employee_id AS SIGNED), \
    CAST(due_date AS CHAR), status, CAST(completed_at AS DATETIME), CAST(completed_by AS SIGNED), \
    attachment_url, CAST(created_at AS DATETIME), CAST(updated_at AS DATETIME)";

const LIST_TEMPLATE_ITEMS_SQL: &str =
    "SELECT CAST(id AS SIGNED), CAST(owner_id AS SIGNED), CAST(business_id AS SIGNED), \
            CAST(template_id AS SIGNED), title, description, assignee_role, \
            CAST(due_offset_days AS SIGNED), CAST(requires_attachment AS SIGNED), \
            CAST(created_at AS DATETIME) AS created_at, CAST(updated_at AS DATETIME) AS updated_at \
     FROM hr_onboarding_checklist_items \
     WHERE business_id = ? AND template_id = ? \
     ORDER BY due_offset_days ASC, id ASC";

const LIST_EMPLOYEE_CHECKLIST_ITEMS_SQL: &str =
    "SELECT CAST(id AS SIGNED), CAST(owner_id AS SIGNED), CAST(business_id AS SIGNED), \
            CAST(employee_checklist_id AS SIGNED), CAST(checklist_item_id AS SIGNED), \
            CAST(assigned_to_employee_id AS SIGNED), CAST(due_date AS CHAR), status, \
            CAST(completed_at AS DATETIME) AS completed_at, CAST(completed_by AS SIGNED), attachment_url, CAST(created_at AS DATETIME) AS created_at, CAST(updated_at AS DATETIME) AS updated_at \
     FROM hr_onboarding_employee_checklist_items \
     WHERE business_id = ? AND employee_checklist_id = ? \
     ORDER BY due_date ASC, id ASC";

const LIST_EMPLOYEE_CHECKLISTS_SQL: &str =
    "SELECT CAST(id AS SIGNED), CAST(owner_id AS SIGNED), CAST(business_id AS SIGNED), \
            CAST(employee_id AS SIGNED), CAST(template_id AS SIGNED), status, CAST(triggered_at AS DATETIME) AS triggered_at, \
            CAST(created_at AS DATETIME) AS created_at, CAST(updated_at AS DATETIME) AS updated_at \
     FROM hr_onboarding_employee_checklists \
     WHERE business_id = ? AND employee_id = ? \
     ORDER BY triggered_at DESC, id DESC \
     LIMIT ? OFFSET ?";

#[derive(Clone)]
pub struct SqlxOnboardingRepository {
    pool: MySqlPool,
}

impl SqlxOnboardingRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }
}

fn other(error: impl std::fmt::Display) -> OnboardingError {
    OnboardingError::Other(error.to_string())
}

fn optional_text(value: &str) -> Option<&str> {
    if value.is_empty() {
        None
    } else {
        Some(value)
    }
}

fn optional_id(value: i64) -> Option<i64> {
    if value == 0 {
        None
    } else {
        Some(value)
    }
}

fn template_from_row(row: &MySqlRow) -> Result<ChecklistTemplateRecord, OnboardingError> {
    Ok(ChecklistTemplateRecord {
        id: row.try_get::<i64, _>(0).map_err(other)?,
        owner_id: row.try_get::<i64, _>(1).map_err(other)?,
        business_id: row.try_get::<i64, _>(2).map_err(other)?,
        name: row
            .try_get::<Option<String>, _>(3)
            .map_err(other)?
            .unwrap_or_default(),
        trigger_type: row
            .try_get::<Option<String>, _>(4)
            .map_err(other)?
            .unwrap_or_default(),
        role_id: row
            .try_get::<Option<i64>, _>(5)
            .map_err(other)?
            .unwrap_or(0),
        items: Vec::new(),
        created_at: row.try_get::<Option<NaiveDateTime>, _>(6).map_err(other)?,
        updated_at: row.try_get::<Option<NaiveDateTime>, _>(7).map_err(other)?,
    })
}

fn checklist_item_from_row(row: &MySqlRow) -> Result<ChecklistItemRecord, OnboardingError> {
    Ok(ChecklistItemRecord {
        id: row.try_get::<i64, _>(0).map_err(other)?,
        owner_id: row.try_get::<i64, _>(1).map_err(other)?,
        business_id: row.try_get::<i64, _>(2).map_err(other)?,
        template_id: row.try_get::<i64, _>(3).map_err(other)?,
        title: row
            .try_get::<Option<String>, _>(4)
            .map_err(other)?
            .unwrap_or_default(),
        description: row
            .try_get::<Option<String>, _>(5)
            .map_err(other)?
            .unwrap_or_default(),
        assignee_role: row
            .try_get::<Option<String>, _>(6)
            .map_err(other)?
            .unwrap_or_default(),
        due_offset_days: row
            .try_get::<Option<i64>, _>(7)
            .map_err(other)?
            .unwrap_or(0) as i32,
        requires_attachment: row
            .try_get::<Option<i64>, _>(8)
            .map_err(other)?
            .unwrap_or(0)
            != 0,
        created_at: row.try_get::<Option<NaiveDateTime>, _>(9).map_err(other)?,
        updated_at: row.try_get::<Option<NaiveDateTime>, _>(10).map_err(other)?,
    })
}

fn employee_checklist_from_row(row: &MySqlRow) -> Result<EmployeeChecklistRecord, OnboardingError> {
    Ok(EmployeeChecklistRecord {
        id: row.try_get::<i64, _>(0).map_err(other)?,
        owner_id: row.try_get::<i64, _>(1).map_err(other)?,
        business_id: row.try_get::<i64, _>(2).map_err(other)?,
        employee_id: row.try_get::<i64, _>(3).map_err(other)?,
        template_id: row.try_get::<i64, _>(4).map_err(other)?,
        status: row
            .try_get::<Option<String>, _>(5)
            .map_err(other)?
            .unwrap_or_default(),
        triggered_at: row.try_get::<Option<NaiveDateTime>, _>(6).map_err(other)?,
        items: Vec::new(),
        created_at: row.try_get::<Option<NaiveDateTime>, _>(7).map_err(other)?,
        updated_at: row.try_get::<Option<NaiveDateTime>, _>(8).map_err(other)?,
    })
}

fn employee_checklist_item_from_row(
    row: &MySqlRow,
) -> Result<EmployeeChecklistItemRecord, OnboardingError> {
    Ok(EmployeeChecklistItemRecord {
        id: row.try_get::<i64, _>(0).map_err(other)?,
        owner_id: row.try_get::<i64, _>(1).map_err(other)?,
        business_id: row.try_get::<i64, _>(2).map_err(other)?,
        employee_checklist_id: row.try_get::<i64, _>(3).map_err(other)?,
        checklist_item_id: row.try_get::<i64, _>(4).map_err(other)?,
        assigned_to_employee_id: row.try_get::<i64, _>(5).map_err(other)?,
        due_date: row
            .try_get::<Option<String>, _>(6)
            .map_err(other)?
            .unwrap_or_default(),
        status: row
            .try_get::<Option<String>, _>(7)
            .map_err(other)?
            .unwrap_or_default(),
        completed_at: row.try_get::<Option<NaiveDateTime>, _>(8).map_err(other)?,
        completed_by: row
            .try_get::<Option<i64>, _>(9)
            .map_err(other)?
            .unwrap_or(0),
        attachment_url: row
            .try_get::<Option<String>, _>(10)
            .map_err(other)?
            .unwrap_or_default(),
        created_at: row.try_get::<Option<NaiveDateTime>, _>(11).map_err(other)?,
        updated_at: row.try_get::<Option<NaiveDateTime>, _>(12).map_err(other)?,
    })
}

async fn fetch_template_items<'e, E>(
    executor: E,
    business_id: i64,
    template_id: i64,
) -> Result<Vec<ChecklistItemRecord>, OnboardingError>
where
    E: Executor<'e, Database = sqlx::MySql>,
{
    let rows = sqlx::query(LIST_TEMPLATE_ITEMS_SQL)
        .bind(business_id)
        .bind(template_id)
        .fetch_all(executor)
        .await
        .map_err(other)?;
    let mut items = Vec::with_capacity(rows.len());
    for row in &rows {
        items.push(checklist_item_from_row(row)?);
    }
    Ok(items)
}

async fn fetch_employee_checklist_items<'e, E>(
    executor: E,
    business_id: i64,
    employee_checklist_id: i64,
) -> Result<Vec<EmployeeChecklistItemRecord>, OnboardingError>
where
    E: Executor<'e, Database = sqlx::MySql>,
{
    let rows = sqlx::query(LIST_EMPLOYEE_CHECKLIST_ITEMS_SQL)
        .bind(business_id)
        .bind(employee_checklist_id)
        .fetch_all(executor)
        .await
        .map_err(other)?;
    let mut items = Vec::with_capacity(rows.len());
    for row in &rows {
        items.push(employee_checklist_item_from_row(row)?);
    }
    Ok(items)
}

async fn fetch_items_by_template(
    pool: &MySqlPool,
    business_id: i64,
    template_ids: &[i64],
) -> Result<HashMap<i64, Vec<ChecklistItemRecord>>, OnboardingError> {
    let mut items: HashMap<i64, Vec<ChecklistItemRecord>> = HashMap::new();
    if template_ids.is_empty() {
        return Ok(items);
    }
    let placeholders = vec!["?"; template_ids.len()].join(",");
    let query = format!(
        "SELECT {CHECKLIST_ITEM_COLUMNS} FROM hr_onboarding_checklist_items \
         WHERE business_id = ? AND template_id IN ({placeholders}) \
         ORDER BY due_offset_days ASC, id ASC"
    );
    let mut statement = sqlx::query(sqlx::AssertSqlSafe(query.as_str())).bind(business_id);
    for id in template_ids {
        statement = statement.bind(*id);
    }
    for row in statement.fetch_all(pool).await.map_err(other)? {
        let item = checklist_item_from_row(&row)?;
        items.entry(item.template_id).or_default().push(item);
    }
    Ok(items)
}

async fn fetch_items_by_employee_checklist(
    pool: &MySqlPool,
    business_id: i64,
    checklist_ids: &[i64],
) -> Result<HashMap<i64, Vec<EmployeeChecklistItemRecord>>, OnboardingError> {
    let mut items: HashMap<i64, Vec<EmployeeChecklistItemRecord>> = HashMap::new();
    if checklist_ids.is_empty() {
        return Ok(items);
    }
    let placeholders = vec!["?"; checklist_ids.len()].join(",");
    let query = format!(
        "SELECT {EMPLOYEE_CHECKLIST_ITEM_COLUMNS} FROM hr_onboarding_employee_checklist_items \
         WHERE business_id = ? AND employee_checklist_id IN ({placeholders}) \
         ORDER BY due_date ASC, id ASC"
    );
    let mut statement = sqlx::query(sqlx::AssertSqlSafe(query.as_str())).bind(business_id);
    for id in checklist_ids {
        statement = statement.bind(*id);
    }
    for row in statement.fetch_all(pool).await.map_err(other)? {
        let item = employee_checklist_item_from_row(&row)?;
        items
            .entry(item.employee_checklist_id)
            .or_default()
            .push(item);
    }
    Ok(items)
}

/// The total when this page is the last one, so the count query can be skipped.
fn total_from_page(rows: usize, limit: i32, offset: i32) -> Option<i64> {
    let rows = rows as i64;
    let is_last = rows < i64::from(limit) && (rows > 0 || offset == 0);
    is_last.then(|| i64::from(offset) + rows)
}

#[async_trait]
impl OnboardingRepository for SqlxOnboardingRepository {
    async fn create_template(
        &self,
        business_id: i64,
        params: &CreateTemplateParams,
    ) -> Result<ChecklistTemplateRecord, OnboardingError> {
        let mut tx = self.pool.begin().await.map_err(other)?;
        let outcome: Result<ChecklistTemplateRecord, OnboardingError> = async {
            let result = sqlx::query(
                "INSERT INTO hr_onboarding_checklist_templates \
                   (owner_id, business_id, name, trigger_type, role_id) \
                 VALUES (?, ?, ?, ?, ?)",
            )
            .bind(business_id)
            .bind(business_id)
            .bind(&params.name)
            .bind(&params.trigger_type)
            .bind(optional_id(params.role_id))
            .execute(&mut *tx)
            .await
            .map_err(other)?;
            let id = result.last_insert_id() as i64;
            let query = format!(
                "SELECT {TEMPLATE_COLUMNS} FROM hr_onboarding_checklist_templates \
                 WHERE business_id = ? AND id = ?"
            );
            let row = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
                .bind(business_id)
                .bind(id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(other)?;
            let Some(row) = row else {
                return Err(OnboardingError::Other(
                    "checklist template not found".to_string(),
                ));
            };
            let mut record = template_from_row(&row)?;
            record.items = fetch_template_items(&mut *tx, business_id, id).await?;
            Ok(record)
        }
        .await;
        match outcome {
            Ok(record) => {
                tx.commit().await.map_err(other)?;
                Ok(record)
            }
            Err(error) => {
                let _ = tx.rollback().await;
                Err(error)
            }
        }
    }

    async fn get_template(
        &self,
        business_id: i64,
        id: i64,
    ) -> Result<ChecklistTemplateRecord, OnboardingError> {
        let query = format!(
            "SELECT {TEMPLATE_COLUMNS} FROM hr_onboarding_checklist_templates \
             WHERE business_id = ? AND id = ?"
        );
        let row = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(business_id)
            .bind(id)
            .fetch_optional(&self.pool)
            .await
            .map_err(other)?;
        let Some(row) = row else {
            return Err(OnboardingError::TemplateNotFound);
        };
        let mut record = template_from_row(&row)?;
        record.items = fetch_template_items(&self.pool, business_id, id).await?;
        Ok(record)
    }

    async fn list_templates(
        &self,
        business_id: i64,
        limit: i32,
        offset: i32,
    ) -> Result<(Vec<ChecklistTemplateRecord>, i64), OnboardingError> {
        self.list_templates_filtered(
            business_id,
            &ListTemplatesParams {
                limit,
                offset,
                trigger_type: None,
            },
        )
        .await
    }

    async fn list_templates_filtered(
        &self,
        business_id: i64,
        params: &ListTemplatesParams,
    ) -> Result<(Vec<ChecklistTemplateRecord>, i64), OnboardingError> {
        let trigger = params.trigger_type.as_deref();
        let query = format!(
            "SELECT {TEMPLATE_COLUMNS} FROM hr_onboarding_checklist_templates \
             WHERE business_id = ? AND (? IS NULL OR trigger_type = ?) \
             ORDER BY name ASC, id ASC LIMIT ? OFFSET ?"
        );
        let rows = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(business_id)
            .bind(trigger)
            .bind(trigger)
            .bind(params.limit)
            .bind(params.offset)
            .fetch_all(&self.pool)
            .await
            .map_err(other)?;
        let mut templates = Vec::with_capacity(rows.len());
        for row in &rows {
            templates.push(template_from_row(row)?);
        }
        let ids: Vec<i64> = templates.iter().map(|template| template.id).collect();
        let mut items = fetch_items_by_template(&self.pool, business_id, &ids).await?;
        for template in &mut templates {
            template.items = items.remove(&template.id).unwrap_or_default();
        }
        if let Some(total) = total_from_page(templates.len(), params.limit, params.offset) {
            return Ok((templates, total));
        }
        let count_row = sqlx::query(
            "SELECT COUNT(*) AS total FROM hr_onboarding_checklist_templates \
             WHERE business_id = ? AND (? IS NULL OR trigger_type = ?)",
        )
        .bind(business_id)
        .bind(trigger)
        .bind(trigger)
        .fetch_one(&self.pool)
        .await
        .map_err(other)?;
        let total = count_row.try_get::<i64, _>(0).map_err(other)?;
        Ok((templates, total))
    }

    async fn update_template(
        &self,
        business_id: i64,
        id: i64,
        params: &UpdateTemplateParams,
    ) -> Result<(), OnboardingError> {
        let result = sqlx::query(
            "UPDATE hr_onboarding_checklist_templates \
             SET name = ?, \
                 trigger_type = COALESCE(?, trigger_type), \
                 role_id = COALESCE(?, role_id) \
             WHERE business_id = ? AND id = ?",
        )
        .bind(&params.name)
        .bind(params.trigger_type.as_deref())
        .bind(params.role_id)
        .bind(business_id)
        .bind(id)
        .execute(&self.pool)
        .await
        .map_err(other)?;
        if result.rows_affected() == 0 {
            let probe = sqlx::query(
                "SELECT 1 FROM hr_onboarding_checklist_templates \
                 WHERE business_id = ? AND id = ?",
            )
            .bind(business_id)
            .bind(id)
            .fetch_optional(&self.pool)
            .await
            .map_err(other)?;
            if probe.is_none() {
                return Err(OnboardingError::TemplateNotFound);
            }
        }
        Ok(())
    }

    async fn create_template_item(
        &self,
        business_id: i64,
        template_id: i64,
        params: &CreateTemplateItemParams,
    ) -> Result<ChecklistItemRecord, OnboardingError> {
        let mut tx = self.pool.begin().await.map_err(other)?;
        let outcome: Result<ChecklistItemRecord, OnboardingError> = async {
            let result = sqlx::query(
                "INSERT INTO hr_onboarding_checklist_items \
                   (owner_id, business_id, template_id, title, description, assignee_role, \
                    due_offset_days, requires_attachment) \
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
            )
            .bind(business_id)
            .bind(business_id)
            .bind(template_id)
            .bind(&params.title)
            .bind(optional_text(&params.description))
            .bind(&params.assignee_role)
            .bind(params.due_offset_days)
            .bind(params.requires_attachment)
            .execute(&mut *tx)
            .await
            .map_err(other)?;
            let id = result.last_insert_id() as i64;
            let query = format!(
                "SELECT {CHECKLIST_ITEM_COLUMNS} FROM hr_onboarding_checklist_items \
                 WHERE business_id = ? AND id = ?"
            );
            let row = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
                .bind(business_id)
                .bind(id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(other)?;
            let Some(row) = row else {
                return Err(OnboardingError::Other(
                    "checklist item not found".to_string(),
                ));
            };
            checklist_item_from_row(&row)
        }
        .await;
        match outcome {
            Ok(item) => {
                tx.commit().await.map_err(other)?;
                Ok(item)
            }
            Err(error) => {
                let _ = tx.rollback().await;
                Err(error)
            }
        }
    }

    async fn list_template_items(
        &self,
        business_id: i64,
        template_id: i64,
    ) -> Result<Vec<ChecklistItemRecord>, OnboardingError> {
        fetch_template_items(&self.pool, business_id, template_id).await
    }

    async fn trigger_checklist(
        &self,
        business_id: i64,
        employee_id: i64,
        template_id: i64,
        trigger_date: NaiveDate,
    ) -> Result<EmployeeChecklistRecord, OnboardingError> {
        let triggered_at = trigger_date
            .and_hms_opt(0, 0, 0)
            .unwrap_or_else(|| NaiveDateTime::default());
        let mut tx = self.pool.begin().await.map_err(other)?;
        let outcome: Result<EmployeeChecklistRecord, OnboardingError> = async {
            let result = sqlx::query(
                "INSERT INTO hr_onboarding_employee_checklists \
                   (owner_id, business_id, employee_id, template_id, status, triggered_at) \
                 VALUES (?, ?, ?, ?, ?, ?)",
            )
            .bind(business_id)
            .bind(business_id)
            .bind(employee_id)
            .bind(template_id)
            .bind("in_progress")
            .bind(triggered_at)
            .execute(&mut *tx)
            .await
            .map_err(other)?;
            let checklist_id = result.last_insert_id() as i64;

            let template_items = fetch_template_items(&mut *tx, business_id, template_id).await?;
            if !template_items.is_empty() {
                let mut insert = QueryBuilder::<MySql>::new(
                    "INSERT INTO hr_onboarding_employee_checklist_items \
                       (owner_id, business_id, employee_checklist_id, checklist_item_id, \
                        assigned_to_employee_id, due_date, status) ",
                );
                insert.push_values(&template_items, |mut row, item| {
                    let due_date = trigger_date
                        .checked_add_signed(Duration::days(item.due_offset_days as i64))
                        .unwrap_or(trigger_date);
                    row.push_bind(business_id)
                        .push_bind(business_id)
                        .push_bind(checklist_id)
                        .push_bind(item.id)
                        .push_bind(employee_id)
                        .push_bind(due_date)
                        .push("'incomplete'");
                });
                insert.build().execute(&mut *tx).await.map_err(other)?;
            }

            let query = format!(
                "SELECT {EMPLOYEE_CHECKLIST_COLUMNS} FROM hr_onboarding_employee_checklists \
                 WHERE business_id = ? AND employee_id = ? AND id = ?"
            );
            let row = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
                .bind(business_id)
                .bind(employee_id)
                .bind(checklist_id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(other)?;
            let Some(row) = row else {
                return Err(OnboardingError::Other(
                    "employee checklist not found".to_string(),
                ));
            };
            let mut record = employee_checklist_from_row(&row)?;
            record.items =
                fetch_employee_checklist_items(&mut *tx, business_id, checklist_id).await?;
            Ok(record)
        }
        .await;
        match outcome {
            Ok(record) => {
                tx.commit().await.map_err(other)?;
                Ok(record)
            }
            Err(error) => {
                let _ = tx.rollback().await;
                Err(error)
            }
        }
    }

    async fn get_employee_checklist(
        &self,
        business_id: i64,
        employee_id: i64,
        checklist_id: i64,
    ) -> Result<EmployeeChecklistRecord, OnboardingError> {
        let query = format!(
            "SELECT {EMPLOYEE_CHECKLIST_COLUMNS} FROM hr_onboarding_employee_checklists \
             WHERE business_id = ? AND employee_id = ? AND id = ?"
        );
        let row = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(business_id)
            .bind(employee_id)
            .bind(checklist_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(other)?;
        let Some(row) = row else {
            return Err(OnboardingError::ChecklistNotFound);
        };
        let mut record = employee_checklist_from_row(&row)?;
        record.items =
            fetch_employee_checklist_items(&self.pool, business_id, checklist_id).await?;
        Ok(record)
    }

    async fn get_latest_employee_checklist(
        &self,
        business_id: i64,
        employee_id: i64,
    ) -> Result<EmployeeChecklistRecord, OnboardingError> {
        let query = format!(
            "SELECT {EMPLOYEE_CHECKLIST_COLUMNS} FROM hr_onboarding_employee_checklists \
             WHERE business_id = ? AND employee_id = ? \
             ORDER BY triggered_at DESC, id DESC LIMIT 1"
        );
        let row = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(business_id)
            .bind(employee_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(other)?;
        let Some(row) = row else {
            return Err(OnboardingError::ChecklistNotFound);
        };
        let mut record = employee_checklist_from_row(&row)?;
        record.items = fetch_employee_checklist_items(&self.pool, business_id, record.id).await?;
        Ok(record)
    }

    async fn list_employee_checklists(
        &self,
        business_id: i64,
        employee_id: i64,
        limit: i32,
        offset: i32,
    ) -> Result<(Vec<EmployeeChecklistRecord>, i64), OnboardingError> {
        let rows = sqlx::query(LIST_EMPLOYEE_CHECKLISTS_SQL)
            .bind(business_id)
            .bind(employee_id)
            .bind(limit)
            .bind(offset)
            .fetch_all(&self.pool)
            .await
            .map_err(other)?;
        let mut checklists = Vec::with_capacity(rows.len());
        for row in &rows {
            checklists.push(employee_checklist_from_row(row)?);
        }
        let ids: Vec<i64> = checklists.iter().map(|checklist| checklist.id).collect();
        let mut items = fetch_items_by_employee_checklist(&self.pool, business_id, &ids).await?;
        for checklist in &mut checklists {
            checklist.items = items.remove(&checklist.id).unwrap_or_default();
        }
        if let Some(total) = total_from_page(checklists.len(), limit, offset) {
            return Ok((checklists, total));
        }
        let total_row = sqlx::query(
            "SELECT COUNT(*) AS total FROM hr_onboarding_employee_checklists \
             WHERE business_id = ? AND employee_id = ?",
        )
        .bind(business_id)
        .bind(employee_id)
        .fetch_one(&self.pool)
        .await
        .map_err(other)?;
        let total = total_row.try_get::<i64, _>(0).map_err(other)?;
        Ok((checklists, total))
    }

    async fn update_employee_checklist_status(
        &self,
        business_id: i64,
        checklist_id: i64,
        status: &str,
    ) -> Result<(), OnboardingError> {
        sqlx::query(
            "UPDATE hr_onboarding_employee_checklists SET status = ? \
             WHERE business_id = ? AND id = ?",
        )
        .bind(status)
        .bind(business_id)
        .bind(checklist_id)
        .execute(&self.pool)
        .await
        .map_err(other)?;
        Ok(())
    }

    async fn create_employee_checklist_item(
        &self,
        business_id: i64,
        employee_checklist_id: i64,
        checklist_item_id: i64,
        assigned_to_employee_id: i64,
        due_date: &str,
    ) -> Result<(), OnboardingError> {
        let parsed = NaiveDate::parse_from_str(due_date, "%Y-%m-%d")
            .map_err(|error| other(format!("invalid due_date format: {error}")))?;
        sqlx::query(
            "INSERT INTO hr_onboarding_employee_checklist_items \
               (owner_id, business_id, employee_checklist_id, checklist_item_id, \
                assigned_to_employee_id, due_date, status) \
             VALUES (?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(business_id)
        .bind(business_id)
        .bind(employee_checklist_id)
        .bind(checklist_item_id)
        .bind(assigned_to_employee_id)
        .bind(parsed)
        .bind("incomplete")
        .execute(&self.pool)
        .await
        .map_err(other)?;
        Ok(())
    }

    async fn get_checklist_item(
        &self,
        business_id: i64,
        item_id: i64,
    ) -> Result<EmployeeChecklistItemRecord, OnboardingError> {
        let query = format!(
            "SELECT {EMPLOYEE_CHECKLIST_ITEM_COLUMNS} \
             FROM hr_onboarding_employee_checklist_items \
             WHERE business_id = ? AND id = ?"
        );
        let row = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(business_id)
            .bind(item_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(other)?;
        let Some(row) = row else {
            return Err(OnboardingError::ChecklistItemNotFound);
        };
        employee_checklist_item_from_row(&row)
    }

    async fn complete_checklist_item(
        &self,
        business_id: i64,
        item_id: i64,
        completed_by: i64,
    ) -> Result<(), OnboardingError> {
        self.complete_checklist_item_with_attachment(business_id, item_id, completed_by, None)
            .await
    }

    async fn complete_checklist_item_with_attachment(
        &self,
        business_id: i64,
        item_id: i64,
        completed_by: i64,
        attachment_url: Option<&str>,
    ) -> Result<(), OnboardingError> {
        let mut tx = self.pool.begin().await.map_err(other)?;
        let outcome: Result<(), OnboardingError> = async {
            let query = format!(
                "SELECT {EMPLOYEE_CHECKLIST_ITEM_COLUMNS} \
                 FROM hr_onboarding_employee_checklist_items \
                 WHERE business_id = ? AND id = ?"
            );
            let row = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
                .bind(business_id)
                .bind(item_id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(other)?;
            let Some(row) = row else {
                return Err(OnboardingError::ChecklistItemNotFound);
            };
            let item = employee_checklist_item_from_row(&row)?;

            let result = sqlx::query(
                "UPDATE hr_onboarding_employee_checklist_items \
                 SET status = 'complete', \
                     completed_at = NOW(), \
                     completed_by = ?, \
                     attachment_url = COALESCE(?, attachment_url) \
                 WHERE business_id = ? \
                   AND id = ? \
                   AND status NOT IN ('complete', 'completed')",
            )
            .bind(completed_by)
            .bind(attachment_url)
            .bind(business_id)
            .bind(item_id)
            .execute(&mut *tx)
            .await
            .map_err(other)?;
            if result.rows_affected() == 0 {
                return Err(OnboardingError::ChecklistAlreadyCompleted);
            }

            let total_row = sqlx::query(
                "SELECT COUNT(*) AS total FROM hr_onboarding_employee_checklist_items \
                 WHERE business_id = ? AND employee_checklist_id = ?",
            )
            .bind(business_id)
            .bind(item.employee_checklist_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(other)?;
            let total = total_row.try_get::<i64, _>(0).map_err(other)?;
            let completed_row = sqlx::query(
                "SELECT COUNT(*) AS total FROM hr_onboarding_employee_checklist_items \
                 WHERE business_id = ? AND employee_checklist_id = ? AND status = 'complete'",
            )
            .bind(business_id)
            .bind(item.employee_checklist_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(other)?;
            let completed = completed_row.try_get::<i64, _>(0).map_err(other)?;
            if total > 0 && total == completed {
                sqlx::query(
                    "UPDATE hr_onboarding_employee_checklists SET status = ? \
                     WHERE business_id = ? AND id = ?",
                )
                .bind(CHECKLIST_STATUS_COMPLETED)
                .bind(business_id)
                .bind(item.employee_checklist_id)
                .execute(&mut *tx)
                .await
                .map_err(other)?;
            }
            Ok(())
        }
        .await;
        match outcome {
            Ok(()) => tx.commit().await.map_err(other),
            Err(error) => {
                let _ = tx.rollback().await;
                Err(error)
            }
        }
    }

    async fn employee_belongs_to_business(
        &self,
        business_id: i64,
        employee_id: i64,
    ) -> Result<bool, OnboardingError> {
        let row = sqlx::query(
            "SELECT 1 FROM hr_employees \
             WHERE business_id = ? AND id = ? AND status <> 'terminated' LIMIT 1",
        )
        .bind(business_id)
        .bind(employee_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(other)?;
        Ok(row.is_some())
    }

    async fn get_employee_id_by_user_id(
        &self,
        business_id: i64,
        user_id: i64,
    ) -> Result<i64, OnboardingError> {
        let row = sqlx::query(
            "SELECT CAST(id AS SIGNED) FROM hr_employees \
             WHERE business_id = ? AND user_id = ? AND status <> 'terminated' \
             ORDER BY id ASC LIMIT 1",
        )
        .bind(business_id)
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(other)?;
        let Some(row) = row else {
            return Err(OnboardingError::EmployeeNotFound);
        };
        row.try_get::<i64, _>(0).map_err(other)
    }

    async fn get_checklist_completion_stats(
        &self,
        business_id: i64,
        checklist_id: i64,
    ) -> Result<(i32, i32), OnboardingError> {
        let total_row = sqlx::query(
            "SELECT COUNT(*) AS total FROM hr_onboarding_employee_checklist_items \
             WHERE business_id = ? AND employee_checklist_id = ?",
        )
        .bind(business_id)
        .bind(checklist_id)
        .fetch_one(&self.pool)
        .await
        .map_err(other)?;
        let total = total_row.try_get::<i64, _>(0).map_err(other)?;
        let completed_row = sqlx::query(
            "SELECT COUNT(*) AS total FROM hr_onboarding_employee_checklist_items \
             WHERE business_id = ? AND employee_checklist_id = ? AND status = 'complete'",
        )
        .bind(business_id)
        .bind(checklist_id)
        .fetch_one(&self.pool)
        .await
        .map_err(other)?;
        let completed = completed_row.try_get::<i64, _>(0).map_err(other)?;
        Ok((total as i32, completed as i32))
    }

    async fn list_employee_checklist_items(
        &self,
        business_id: i64,
        employee_checklist_id: i64,
    ) -> Result<Vec<EmployeeChecklistItemRecord>, OnboardingError> {
        fetch_employee_checklist_items(&self.pool, business_id, employee_checklist_id).await
    }
}

#[cfg(test)]
mod checklist_tests;
