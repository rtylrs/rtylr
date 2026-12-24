//! Finance expense consumers for POS Register facts.

use super::Store;
use crate::domain::{review::Failure, REGISTER};
use onion_platform::eventbus::{Event, EventSubscriber};
use onion_pos_sessions::domain::CurrencyAmount;
use sqlx::MySqlPool;
use std::sync::Arc;

#[derive(serde::Deserialize, Default, Clone)]
struct RecordedRegisterEntry {
    #[serde(default)]
    location_name: String,
    #[serde(default, rename = "type")]
    entry_type: String,
    #[serde(default)]
    amount: String,
    #[serde(default)]
    currency: String,
    #[serde(default)]
    occurred_on: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    base_amount: String,
    #[serde(default)]
    base_currency: String,
    #[serde(default)]
    exchange_rate: String,
    #[serde(default)]
    category_id: i64,
    #[serde(default)]
    reference_number: String,
    #[serde(default)]
    receipt_name: String,
    #[serde(default)]
    receipt_url: String,
    #[serde(default)]
    supplier_id: i64,
}

fn clip(value: &str, limit: usize) -> String {
    let mut chars = value.chars();
    let clipped: String = chars.by_ref().take(limit).collect();
    if chars.next().is_some() {
        clipped
    } else {
        value.to_string()
    }
}

fn first_text<'a>(values: &[&'a str]) -> &'a str {
    values
        .iter()
        .map(|value| value.trim())
        .find(|value| !value.is_empty())
        .unwrap_or("")
}

struct RegisterExpense {
    category_id: Option<i64>,
    supplier_id: Option<i64>,
    description: String,
    amount: String,
    currency: String,
    expense_date: chrono::NaiveDate,
    vendor: String,
    receipt_url: String,
    status: String,
    reference: String,
    original_amount: String,
    original_currency: String,
    exchange_rate: String,
}

async fn register_expense(
    pool: &MySqlPool,
    business_id: i64,
    entry_id: i64,
    entry: &RecordedRegisterEntry,
) -> Result<RegisterExpense, String> {
    if business_id <= 0 || entry_id <= 0 || entry.entry_type != "expense" {
        return Err(format!(
            "register entry {entry_id} of business {business_id} is not an expense"
        ));
    }
    let day = chrono::NaiveDate::parse_from_str(entry.occurred_on.trim(), "%Y-%m-%d").map_err(
        |error| {
            format!(
                "register entry {entry_id} date {:?}: {error}",
                entry.occurred_on
            )
        },
    )?;
    let paid = CurrencyAmount::parse(&entry.amount).map_err(|error| {
        format!(
            "register entry {entry_id} amount {:?}: {error}",
            entry.amount
        )
    })?;
    if paid.0 <= 0 {
        return Err(format!(
            "register entry {entry_id} amount {:?}: not positive",
            entry.amount
        ));
    }
    let mut category_name = String::new();
    let mut category_id = None;
    if entry.category_id > 0 {
        let category = sqlx::query_as::<_, (i64, String)>(
            "SELECT id, name FROM finance_expense_categories WHERE business_id = ? AND id = ?",
        )
        .bind(business_id)
        .bind(entry.category_id)
        .fetch_optional(pool)
        .await
        .map_err(|error| error.to_string())?;
        if let Some((id, name)) = category {
            category_id = Some(id);
            category_name = name;
        }
    }
    let mut supplier_id = None;
    let mut supplier_name = String::new();
    if entry.supplier_id > 0 {
        let mut conn = pool.acquire().await.map_err(|error| error.to_string())?;
        if let Some(name) =
            onion_erp_suppliers::named::name_of(&mut conn, business_id, entry.supplier_id)
                .await
                .map_err(|error| error.to_string())?
        {
            supplier_id = Some(entry.supplier_id);
            supplier_name = name;
        }
    }
    let vendor = first_text(&[entry.receipt_name.as_str(), supplier_name.as_str()]);
    let description = clip(
        first_text(&[
            entry.description.as_str(),
            category_name.as_str(),
            vendor,
            entry.location_name.as_str(),
        ]),
        500,
    );
    let mut expense = RegisterExpense {
        category_id,
        supplier_id,
        description,
        amount: paid.string(),
        currency: entry.currency.clone(),
        expense_date: day,
        vendor: clip(vendor, 255),
        receipt_url: entry.receipt_url.clone(),
        status: "approved".to_string(),
        reference: clip(entry.reference_number.trim(), 100),
        original_amount: String::new(),
        original_currency: String::new(),
        exchange_rate: String::new(),
    };
    if entry.base_currency == entry.currency {
        return Ok(expense);
    }
    expense.original_amount = paid.string();
    expense.original_currency = entry.currency.clone();
    if entry.base_amount.is_empty() || entry.base_currency.is_empty() {
        expense.status = "pending".to_string();
        return Ok(expense);
    }
    let base = CurrencyAmount::parse(&entry.base_amount).map_err(|error| {
        format!(
            "register entry {entry_id} base amount {:?}: {error}",
            entry.base_amount
        )
    })?;
    if base.0 < 0 {
        return Err(format!(
            "register entry {entry_id} base amount {:?}: not an amount",
            entry.base_amount
        ));
    }
    expense.amount = base.string();
    expense.currency = entry.base_currency.clone();
    expense.exchange_rate = entry.exchange_rate.clone();
    Ok(expense)
}

/// Creates the Finance expense of a Register entry once per entry. A repeat
/// that carries a receipt photo fills an empty one.
async fn record_register_expense(
    pool: &MySqlPool,
    business_id: i64,
    entry_id: i64,
    entry: &RecordedRegisterEntry,
) -> Result<(), String> {
    let expense = register_expense(pool, business_id, entry_id, entry).await?;
    let result = sqlx::query(
        "INSERT INTO finance_expenses \
           (owner_id, business_id, category_id, description, amount, currency, expense_date, \
            vendor, payment_method, receipt_url, is_tax_deductible, tax_amount, notes, status, \
            reference, source_type, source_id, review_status, original_amount, \
            original_currency, exchange_rate, supplier_id) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, 'cash', ?, FALSE, 0, NULL, ?, ?, ?, ?, 'pending', ?, ?, ?, ?)",
    )
    .bind(business_id)
    .bind(business_id)
    .bind(expense.category_id)
    .bind(&expense.description)
    .bind(&expense.amount)
    .bind((!expense.currency.is_empty()).then_some(expense.currency.as_str()))
    .bind(expense.expense_date)
    .bind((!expense.vendor.is_empty()).then_some(expense.vendor.as_str()))
    .bind((!expense.receipt_url.is_empty()).then_some(expense.receipt_url.as_str()))
    .bind(&expense.status)
    .bind((!expense.reference.is_empty()).then_some(expense.reference.as_str()))
    .bind(REGISTER)
    .bind(entry_id)
    .bind((!expense.original_amount.is_empty()).then_some(expense.original_amount.as_str()))
    .bind((!expense.original_currency.is_empty()).then_some(expense.original_currency.as_str()))
    .bind((!expense.exchange_rate.is_empty()).then_some(expense.exchange_rate.as_str()))
    .bind(expense.supplier_id)
    .execute(pool)
    .await;
    match result {
        Ok(_) => return Ok(()),
        Err(error)
            if error
                .as_database_error()
                .is_some_and(|db| db.is_unique_violation()) => {}
        Err(error) => return Err(error.to_string()),
    }
    if expense.receipt_url.is_empty() {
        return Ok(());
    }
    sqlx::query(
        "UPDATE finance_expenses SET receipt_url = ? \
         WHERE business_id = ? AND source_type = ? AND source_id = ? \
           AND (receipt_url IS NULL OR receipt_url = '')",
    )
    .bind(&expense.receipt_url)
    .bind(business_id)
    .bind(REGISTER)
    .bind(entry_id)
    .execute(pool)
    .await
    .map_err(|error| error.to_string())?;
    Ok(())
}

pub async fn record_register_expense_from_fact(
    pool: &MySqlPool,
    event: &Event,
) -> Result<(), String> {
    if event.event_type != "pos_register_entry_recorded" {
        return Ok(());
    }
    let entry: RecordedRegisterEntry = serde_json::from_str(&event.payload)
        .map_err(|error| format!("register entry fact {}: {error}", event.id))?;
    if entry.entry_type != "expense" {
        return Ok(());
    }
    record_register_expense(pool, event.business_id, event.subject_id, &entry).await
}

/// Delivers every review the Register entry has not received yet from the
/// review facts. An error leaves the fact undispatched for retry.
pub async fn deliver_reviews_from_fact(pool: &MySqlPool, event: &Event) -> Result<(), String> {
    if event.event_type != "finance_register_expense_reviewed" {
        return Ok(());
    }
    let store = Store(pool.clone());
    let row = match store.detail(event.business_id, event.subject_id).await {
        Ok(row) => row,
        Err(Failure::Missing) => return Ok(()),
        Err(error) => return Err(format!("{error:?}")),
    };
    let expense =
        crate::infrastructure::records::expense(&row).map_err(|error| error.to_string())?;
    if expense.source_type.as_deref() != Some(REGISTER)
        || expense.source_id.is_none()
        || expense.review_version.unwrap_or_default() == 0
    {
        return Ok(());
    }
    store
        .sync(event.business_id, &expense)
        .await
        .map_err(|error| error.to_string())
}

pub struct ExpensesSubscriber {
    pool: MySqlPool,
    backplane: Arc<onion_platform::backplane::Backplane>,
}

impl ExpensesSubscriber {
    pub fn new(pool: MySqlPool, backplane: Arc<onion_platform::backplane::Backplane>) -> Self {
        Self { pool, backplane }
    }
}

#[async_trait::async_trait]
impl EventSubscriber for ExpensesSubscriber {
    async fn dispatch_event(&self, event: &Event) -> Result<(), String> {
        match event.event_type.as_str() {
            "pos_register_entry_recorded" => {
                record_register_expense_from_fact(&self.pool, event).await?;
                self.backplane
                    .invalidate(&[
                        format!("cache:expenses:{}:*", event.business_id),
                        format!("cache:invoices:{}:*", event.business_id),
                    ])
                    .await;
            }
            "finance_register_expense_reviewed" => {
                deliver_reviews_from_fact(&self.pool, event).await?;
                self.backplane
                    .invalidate(&[
                        format!("cache:pos_cash_movements:{}:*", event.business_id),
                        format!("cache:expenses:{}:*", event.business_id),
                        format!("cache:invoices:{}:*", event.business_id),
                    ])
                    .await;
            }
            _ => {}
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn description_uses_first_non_empty_field_and_clips_columns() {
        assert_eq!(first_text(&[" ", " Taxi ", "receipt"]), "Taxi");
        assert_eq!(first_text(&["", " "]), "");
        assert_eq!(clip(&"é".repeat(501), 500).chars().count(), 500);
        assert_eq!(clip("Taxi", 500), "Taxi");
    }
}

#[cfg(test)]
mod db_tests {
    use super::*;

    async fn cleanup(pool: &MySqlPool, business: i64, entry_id: i64) {
        let _ = sqlx::query(
            "DELETE FROM finance_expenses \
             WHERE business_id = ? AND source_type = 'pos_register_entry' AND source_id = ?",
        )
        .bind(business)
        .bind(entry_id)
        .execute(pool)
        .await;
        let _ = sqlx::query(
            "DELETE FROM finance_expense_categories WHERE business_id = ? AND name = 'Till'",
        )
        .bind(business)
        .execute(pool)
        .await;
    }

    #[tokio::test]
    #[ignore = "isolated Finance schema"]
    async fn register_fact_creates_one_expense_and_fills_a_missing_receipt() -> sqlx::Result<()> {
        let pool = MySqlPool::connect("mysql://root:fixture@127.0.0.1:33306/expenses").await?;
        let business = 994_700_010_i64;
        let entry_id = 7001_i64;
        cleanup(&pool, business, entry_id).await;
        sqlx::query(
            "INSERT INTO finance_expense_categories (owner_id, business_id, name, color, icon) \
             VALUES (?, ?, 'Till', NULL, 'tag')",
        )
        .bind(business)
        .bind(business)
        .execute(&pool)
        .await?;
        let category_id: i64 = sqlx::query_scalar(
            "SELECT id FROM finance_expense_categories WHERE business_id = ? AND name = 'Till'",
        )
        .bind(business)
        .fetch_one(&pool)
        .await?;
        let entry = RecordedRegisterEntry {
            location_name: "Cafe".into(),
            entry_type: "expense".into(),
            amount: "4.125".into(),
            currency: "KWD".into(),
            occurred_on: "2026-01-01".into(),
            description: "Taxi".into(),
            base_amount: "11.000".into(),
            base_currency: "USD".into(),
            exchange_rate: "0.375".into(),
            category_id,
            reference_number: "R1".into(),
            receipt_name: "Supplier".into(),
            receipt_url: "/receipts/1".into(),
            ..Default::default()
        };
        record_register_expense(&pool, business, entry_id, &entry)
            .await
            .map_err(sqlx::Error::Protocol)?;
        // A second delivery with a receipt fills an expense that lost its photo.
        sqlx::query("UPDATE finance_expenses SET receipt_url = NULL WHERE business_id = ? AND source_id = ?")
            .bind(business)
            .bind(entry_id)
            .execute(&pool)
            .await?;
        let mut retry = entry.clone();
        retry.receipt_url = "/receipts/2".into();
        record_register_expense(&pool, business, entry_id, &retry)
            .await
            .map_err(sqlx::Error::Protocol)?;
        let row = sqlx::query_as::<_, (String, String, String, String, String)>(
            "SELECT CAST(amount AS CHAR), currency, COALESCE(receipt_url, ''), status, description \
             FROM finance_expenses WHERE business_id = ? AND source_type = 'pos_register_entry' \
               AND source_id = ?",
        )
        .bind(business)
        .bind(entry_id)
        .fetch_one(&pool)
        .await?;
        assert_eq!(
            row,
            (
                "11.000".into(),
                "USD".into(),
                "/receipts/2".into(),
                "approved".into(),
                "Taxi".into(),
            )
        );
        cleanup(&pool, business, entry_id).await;
        Ok(())
    }

    #[tokio::test]
    #[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
    async fn register_fact_names_only_the_business_own_supplier() -> sqlx::Result<()> {
        const NORTH: i64 = 99_341_101;
        const SOUTH: i64 = 99_341_102;
        let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap()).await?;
        let clear = || {
            sqlx::raw_sql(
                "DELETE FROM finance_expenses WHERE business_id IN (99341101, 99341102);
                 DELETE FROM erp_suppliers WHERE business_id IN (99341101, 99341102);",
            )
            .execute(&pool)
        };
        clear().await?;
        let supplier = |business: i64, name: &'static str| {
            sqlx::query("INSERT INTO erp_suppliers (owner_id, business_id, name) VALUES (?, ?, ?)")
                .bind(business)
                .bind(business)
                .bind(name)
                .execute(&pool)
        };
        let grain = supplier(NORTH, "Grain Mill").await?.last_insert_id() as i64;
        let beans = supplier(SOUTH, "Beans Co").await?.last_insert_id() as i64;
        let fact = |entry_id: i64, supplier: i64| Event {
            id: entry_id as u64,
            business_id: NORTH,
            event_type: "pos_register_entry_recorded".into(),
            subject_type: "pos_register_entry".into(),
            subject_id: entry_id,
            payload: serde_json::json!({
                "location_name": "Cafe", "type": "expense", "amount": "12.500",
                "currency": "USD", "base_amount": "12.500", "base_currency": "USD",
                "occurred_on": "2026-12-23", "description": "", "supplier_id": supplier,
            })
            .to_string(),
            occurred_at: chrono::NaiveDateTime::default(),
            dedupe_key: format!("pos_register_entry_recorded:pos_register_entry:{entry_id}"),
        };
        for (entry_id, supplier) in [(41, grain), (42, beans), (43, 0)] {
            record_register_expense_from_fact(&pool, &fact(entry_id, supplier))
                .await
                .map_err(sqlx::Error::Protocol)?;
        }
        let rows = sqlx::query_as::<_, (i64, Option<i64>, Option<String>, String)>(
            "SELECT source_id, supplier_id, vendor, description FROM finance_expenses \
             WHERE business_id = ? AND source_type = 'pos_register_entry' ORDER BY source_id",
        )
        .bind(NORTH)
        .fetch_all(&pool)
        .await?;
        clear().await?;
        assert_eq!(
            rows,
            [
                (
                    41,
                    Some(grain),
                    Some("Grain Mill".into()),
                    "Grain Mill".into()
                ),
                (42, None, None, "Cafe".into()),
                (43, None, None, "Cafe".into()),
            ]
        );
        Ok(())
    }
}
