use async_trait::async_trait;
use sqlx::mysql::MySqlPool;

use crate::application::SettingsRepository;
use crate::domain::{Saved, SettingsError, SettingsInput, Snapshot};

#[derive(Clone)]
pub struct SqlxSettingsRepository {
    pool: MySqlPool,
}

impl SqlxSettingsRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }
}

type SnapshotRow = (
    String,
    String,
    Option<f64>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
);

#[async_trait]
impl SettingsRepository for SqlxSettingsRepository {
    async fn snapshot(&self, business_id: i64) -> Result<Snapshot, SettingsError> {
        // The currency matches hub-currency's base currency, and the tax rate is
        // the default the Tax page keeps: neither is stored twice.
        let row = sqlx::query_as::<_, SnapshotRow>(
            "SELECT b.name, COALESCE(NULLIF(UPPER(TRIM(b.currency)), ''), 'USD'), \
                    (SELECT CAST(t.rate AS DOUBLE) FROM finance_tax_config t \
                      WHERE t.business_id = b.id AND t.is_default = TRUE \
                        AND COALESCE(t.is_active, TRUE) = TRUE \
                      ORDER BY t.id LIMIT 1), \
                    s.company_name, s.billing_email, s.brand_color, s.invoice_prefix, \
                    s.invoice_notes, DATE_FORMAT(s.updated_at, '%Y-%m-%dT%H:%i:%sZ') \
             FROM businesses b \
             LEFT JOIN finance_settings s ON s.business_id = b.id \
             WHERE b.id = ? AND b.is_active = TRUE LIMIT 1",
        )
        .bind(business_id)
        .fetch_optional(&self.pool)
        .await?
        .ok_or(SettingsError::NoBusiness)?;
        let (business_name, currency, default_tax_rate, company, email, color, prefix, notes, at) =
            row;
        let saved = match (company, email, color, prefix, notes, at) {
            (
                Some(company_name),
                Some(billing_email),
                Some(brand_color),
                Some(invoice_prefix),
                Some(invoice_notes),
                Some(updated_at),
            ) => Some(Saved {
                company_name,
                billing_email,
                brand_color,
                invoice_prefix,
                invoice_notes,
                updated_at,
            }),
            _ => None,
        };
        Ok(Snapshot {
            business_name,
            currency,
            default_tax_rate,
            saved,
        })
    }

    async fn save(
        &self,
        business_id: i64,
        actor_id: i64,
        input: &SettingsInput,
    ) -> Result<(), SettingsError> {
        sqlx::query(
            "INSERT INTO finance_settings \
               (business_id, company_name, billing_email, brand_color, invoice_prefix, \
                invoice_notes, updated_by) \
             VALUES (?, ?, ?, ?, ?, ?, ?) \
             ON DUPLICATE KEY UPDATE \
               company_name = VALUES(company_name), \
               billing_email = VALUES(billing_email), \
               brand_color = VALUES(brand_color), \
               invoice_prefix = VALUES(invoice_prefix), \
               invoice_notes = VALUES(invoice_notes), \
               updated_by = VALUES(updated_by), \
               updated_at = CURRENT_TIMESTAMP",
        )
        .bind(business_id)
        .bind(&input.company_name)
        .bind(&input.billing_email)
        .bind(&input.brand_color)
        .bind(&input.invoice_prefix)
        .bind(&input.invoice_notes)
        .bind(actor_id)
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}

#[cfg(test)]
pub(crate) mod fixture {
    use sqlx::mysql::{MySqlPool, MySqlPoolOptions};

    /// One connection whose temporary tables hide the real ones, so the test
    /// leaves nothing behind in the migrated database.
    pub async fn pool() -> MySqlPool {
        MySqlPoolOptions::new()
            .max_connections(1)
            .after_connect(|conn, _| {
                Box::pin(async move {
                    for table in ["businesses", "finance_settings", "finance_tax_config"] {
                        sqlx::Executor::execute(
                            &mut *conn,
                            format!(
                                "CREATE TEMPORARY TABLE fixture LIKE {table}; \
                                 ALTER TABLE fixture RENAME TO {table}"
                            )
                            .as_str(),
                        )
                        .await?;
                    }
                    Ok(())
                })
            })
            .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
            .await
            .unwrap()
    }

    pub async fn business(pool: &MySqlPool, id: i64, name: &str, currency: Option<&str>) {
        sqlx::query(
            "INSERT INTO businesses (id, name, owner_id, currency, is_active) VALUES (?, ?, ?, ?, TRUE)",
        )
        .bind(id)
        .bind(name)
        .bind(id * 10 + 1)
        .bind(currency)
        .execute(pool)
        .await
        .unwrap();
    }

    pub async fn tax(pool: &MySqlPool, business_id: i64, rate: &str, default: bool, active: bool) {
        sqlx::query(
            "INSERT INTO finance_tax_config \
               (owner_id, business_id, name, rate, type, is_default, is_active) \
             VALUES (?, ?, CONCAT('Tax ', ?), ?, 'vat', ?, ?)",
        )
        .bind(business_id)
        .bind(business_id)
        .bind(rate)
        .bind(rate)
        .bind(default)
        .bind(active)
        .execute(pool)
        .await
        .unwrap();
    }

    pub async fn saved_by(pool: &MySqlPool, business_id: i64) -> Option<i64> {
        sqlx::query_scalar("SELECT updated_by FROM finance_settings WHERE business_id = ?")
            .bind(business_id)
            .fetch_optional(pool)
            .await
            .unwrap()
    }
}
