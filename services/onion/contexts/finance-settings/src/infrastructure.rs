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
