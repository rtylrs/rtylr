mod history;

use async_trait::async_trait;
use chrono::NaiveDateTime;
use sqlx::mysql::MySqlPool;
use sqlx::types::Json;
use sqlx::Row;

use crate::application::SettingsRepository;
use crate::domain::{
    default_features, normalize_profile, normalize_settings, Author, FeatureSettings, Settings,
    SettingsError, StoredFlagLimits,
};

#[derive(Clone)]
pub struct SqlxSettingsRepository {
    pool: MySqlPool,
}

impl SqlxSettingsRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }
}

pub fn encode_features(features: &FeatureSettings) -> String {
    serde_json::to_string(features).unwrap_or_else(|_| "{}".to_string())
}

fn other(error: sqlx::Error) -> SettingsError {
    SettingsError::Other(error.to_string())
}

fn decode_features(raw: Option<String>, profile: &str) -> FeatureSettings {
    let mut features = default_features(&normalize_profile(profile));
    let Some(raw) = raw else {
        return features;
    };
    if raw.is_empty() {
        return features;
    }
    let value: serde_json::Value = match serde_json::from_str(&raw) {
        Ok(value) => value,
        Err(_) => return features,
    };
    let Some(object) = value.as_object() else {
        return features;
    };
    let read = |key: &str, current: bool| {
        object
            .get(key)
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(current)
    };
    features.tables = read("tables", features.tables);
    features.kitchen_display = read("kitchen_display", features.kitchen_display);
    features.modifiers = read("modifiers", features.modifiers);
    features.combos = read("combos", features.combos);
    features.tips = read("tips", features.tips);
    features.gift_cards = read("gift_cards", features.gift_cards);
    features.customers = read("customers", features.customers);
    features.inventory = read("inventory", features.inventory);
    features.cash_drawer = read("cash_drawer", features.cash_drawer);
    features
}

#[async_trait]
impl SettingsRepository for SqlxSettingsRepository {
    async fn register_types(&self, business_id: i64) -> Result<Option<Vec<String>>, SettingsError> {
        let row = sqlx::query_scalar::<_, Option<Json<Vec<String>>>>(
            "SELECT register_types FROM pos_business_settings WHERE business_id = ? LIMIT 1",
        )
        .bind(business_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| SettingsError::Other(error.to_string()))?;
        Ok(row.flatten().map(|Json(ids)| ids))
    }

    async fn save_register_types(
        &self,
        business_id: i64,
        author: Author,
        ids: &[String],
    ) -> Result<(), SettingsError> {
        let mut tx = self.pool.begin().await.map_err(other)?;
        let before = history::lock(&mut tx, business_id).await.map_err(other)?;
        sqlx::query(
            "INSERT INTO pos_business_settings (business_id, features, register_types) \
             VALUES (?, ?, ?) ON DUPLICATE KEY UPDATE register_types = ?",
        )
        .bind(business_id)
        .bind(Json(default_features("retail")))
        .bind(Json(ids))
        .bind(Json(ids))
        .execute(&mut *tx)
        .await
        .map_err(other)?;
        history::record(&mut tx, business_id, author, before)
            .await
            .map_err(other)?;
        tx.commit().await.map_err(other)
    }

    async fn tab_term_days(&self, business_id: i64) -> Result<Option<u16>, SettingsError> {
        let row = sqlx::query_scalar::<_, Option<u16>>(
            "SELECT tab_term_days FROM pos_business_settings WHERE business_id = ? LIMIT 1",
        )
        .bind(business_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| SettingsError::Other(error.to_string()))?;
        Ok(row.flatten())
    }

    async fn save_tab_term_days(
        &self,
        business_id: i64,
        author: Author,
        days: u16,
    ) -> Result<(), SettingsError> {
        let mut tx = self.pool.begin().await.map_err(other)?;
        let before = history::lock(&mut tx, business_id).await.map_err(other)?;
        sqlx::query(
            "INSERT INTO pos_business_settings (business_id, features, tab_term_days)
             VALUES (?, ?, ?) ON DUPLICATE KEY UPDATE tab_term_days = ?",
        )
        .bind(business_id)
        .bind(Json(default_features("retail")))
        .bind(days)
        .bind(days)
        .execute(&mut *tx)
        .await
        .map_err(other)?;
        history::record(&mut tx, business_id, author, before)
            .await
            .map_err(other)?;
        tx.commit().await.map_err(other)
    }

    async fn register_reviewers(&self, business_id: i64) -> Result<Vec<i64>, SettingsError> {
        let row = sqlx::query_scalar::<_, Option<Json<Vec<i64>>>>(
            "SELECT register_reviewers FROM pos_business_settings WHERE business_id = ? LIMIT 1",
        )
        .bind(business_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| SettingsError::Other(error.to_string()))?;
        Ok(row.flatten().map(|Json(ids)| ids).unwrap_or_default())
    }

    async fn save_register_reviewers(
        &self,
        business_id: i64,
        author: Author,
        ids: &[i64],
    ) -> Result<(), SettingsError> {
        let mut tx = self.pool.begin().await.map_err(other)?;
        let before = history::lock(&mut tx, business_id).await.map_err(other)?;
        let ids = (!ids.is_empty()).then_some(Json(ids));
        sqlx::query(
            "INSERT INTO pos_business_settings (business_id, features, register_reviewers) \
             VALUES (?, ?, ?) ON DUPLICATE KEY UPDATE register_reviewers = ?",
        )
        .bind(business_id)
        .bind(Json(default_features("retail")))
        .bind(ids)
        .bind(ids)
        .execute(&mut *tx)
        .await
        .map_err(other)?;
        history::record(&mut tx, business_id, author, before)
            .await
            .map_err(other)?;
        tx.commit().await.map_err(other)
    }

    async fn flag_limits(
        &self,
        business_id: i64,
    ) -> Result<(String, Option<StoredFlagLimits>), SettingsError> {
        let (currency, limits) = sqlx::query_as::<_, (String, Option<Json<StoredFlagLimits>>)>(
            "SELECT COALESCE(NULLIF(UPPER(TRIM(b.currency)), ''), 'USD'), s.register_flag_limits \
             FROM businesses b LEFT JOIN pos_business_settings s ON s.business_id = b.id \
             WHERE b.id = ?",
        )
        .bind(business_id)
        .fetch_one(&self.pool)
        .await
        .map_err(|error| SettingsError::Other(error.to_string()))?;
        Ok((currency, limits.map(|Json(limits)| limits)))
    }

    async fn save_flag_limits(
        &self,
        business_id: i64,
        author: Author,
        limits: &StoredFlagLimits,
    ) -> Result<(), SettingsError> {
        let mut tx = self.pool.begin().await.map_err(other)?;
        let before = history::lock(&mut tx, business_id).await.map_err(other)?;
        sqlx::query(
            "INSERT INTO pos_business_settings (business_id, features, register_flag_limits) \
             VALUES (?, ?, ?) ON DUPLICATE KEY UPDATE register_flag_limits = ?",
        )
        .bind(business_id)
        .bind(Json(default_features("retail")))
        .bind(Json(limits))
        .bind(Json(limits))
        .execute(&mut *tx)
        .await
        .map_err(other)?;
        history::record(&mut tx, business_id, author, before)
            .await
            .map_err(other)?;
        tx.commit().await.map_err(other)
    }

    async fn get_settings(&self, business_id: i64) -> Result<Settings, SettingsError> {
        let row = sqlx::query(
            "SELECT CAST(id AS SIGNED), CAST(business_id AS SIGNED), business_profile, theme, \
                    CAST(features AS CHAR), receipt_footer, CAST(created_at AS DATETIME) AS created_at, CAST(updated_at AS DATETIME) AS updated_at \
             FROM pos_business_settings WHERE business_id = ? LIMIT 1",
        )
        .bind(business_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| SettingsError::Other(error.to_string()))?;
        let Some(row) = row else {
            return Err(SettingsError::NotFound);
        };
        let profile: String = row
            .try_get(2)
            .map_err(|e| SettingsError::Other(e.to_string()))?;
        let theme: String = row
            .try_get(3)
            .map_err(|e| SettingsError::Other(e.to_string()))?;
        let features = decode_features(
            row.try_get::<Option<String>, _>(4)
                .map_err(|e| SettingsError::Other(e.to_string()))?,
            &profile,
        );
        let settings = Settings {
            id: row
                .try_get(0)
                .map_err(|e| SettingsError::Other(e.to_string()))?,
            business_id: row
                .try_get(1)
                .map_err(|e| SettingsError::Other(e.to_string()))?,
            profile,
            theme,
            features,
            receipt_footer: row
                .try_get::<Option<String>, _>(5)
                .map_err(|e| SettingsError::Other(e.to_string()))?
                .unwrap_or_default(),
            created_at: row
                .try_get::<Option<NaiveDateTime>, _>(6)
                .map_err(|e| SettingsError::Other(e.to_string()))?,
            updated_at: row
                .try_get::<Option<NaiveDateTime>, _>(7)
                .map_err(|e| SettingsError::Other(e.to_string()))?,
        };
        Ok(normalize_settings(settings))
    }

    async fn upsert_settings(
        &self,
        settings: &Settings,
        author: Author,
    ) -> Result<(), SettingsError> {
        let mut tx = self.pool.begin().await.map_err(other)?;
        let before = history::lock(&mut tx, settings.business_id)
            .await
            .map_err(other)?;
        let features_json = encode_features(&settings.features);
        let receipt_footer = if settings.receipt_footer.is_empty() {
            None
        } else {
            Some(settings.receipt_footer.as_str())
        };
        sqlx::query(
            "INSERT INTO pos_business_settings \
               (business_id, business_profile, theme, features, receipt_footer) \
             VALUES (?, ?, ?, ?, ?) \
             ON DUPLICATE KEY UPDATE \
               business_profile = VALUES(business_profile), \
               theme = VALUES(theme), \
               features = VALUES(features), \
               receipt_footer = VALUES(receipt_footer), \
               updated_at = CURRENT_TIMESTAMP",
        )
        .bind(settings.business_id)
        .bind(&settings.profile)
        .bind(&settings.theme)
        .bind(features_json)
        .bind(receipt_footer)
        .execute(&mut *tx)
        .await
        .map_err(other)?;
        history::record(&mut tx, settings.business_id, author, before)
            .await
            .map_err(other)?;
        tx.commit().await.map_err(other)
    }
}

#[cfg(test)]
pub(crate) async fn settings_test_pool() -> MySqlPool {
    sqlx::mysql::MySqlPoolOptions::new()
        .max_connections(1)
        .after_connect(|conn, _| {
            Box::pin(async move {
                sqlx::Executor::execute(
                    conn,
                    "CREATE TEMPORARY TABLE fixture LIKE pos_business_settings;
                     ALTER TABLE fixture RENAME TO pos_business_settings;
                     CREATE TEMPORARY TABLE fixture LIKE pos_audit_log;
                     ALTER TABLE fixture RENAME TO pos_audit_log;
                     CREATE TEMPORARY TABLE fixture LIKE businesses;
                     ALTER TABLE fixture RENAME TO businesses;
                     INSERT INTO businesses (id, name, owner_id, currency) VALUES
                       (1, 'One', 7, 'USD'), (2, 'Two', 8, ' lbp ');",
                )
                .await?;
                Ok(())
            })
        })
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap()
}
