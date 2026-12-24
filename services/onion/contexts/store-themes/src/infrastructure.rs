use async_trait::async_trait;
use chrono::NaiveDateTime;
use sqlx::mysql::MySqlPool;
use sqlx::Row;

use crate::application::ThemeRepository;
use crate::domain::{Theme, ThemeInput};

#[derive(Clone)]
pub struct SqlxThemeRepository {
    pool: MySqlPool,
}

impl SqlxThemeRepository {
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

#[async_trait]
impl ThemeRepository for SqlxThemeRepository {
    async fn list(&self, business_id: i64) -> Result<Vec<Theme>, String> {
        let rows = sqlx::query(
            "SELECT CAST(id AS SIGNED), CAST(owner_id AS SIGNED), CAST(business_id AS SIGNED), \
                    name, primary_color, font, header_style, footer_style, custom_css, \
                    CAST(created_at AS DATETIME) AS created_at, CAST(updated_at AS DATETIME) AS updated_at \
             FROM store_themes WHERE business_id = ? ORDER BY name ASC, id ASC LIMIT 200",
        )
        .bind(business_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        let mut items = Vec::with_capacity(rows.len());
        for row in rows {
            items.push(Theme {
                id: row.try_get::<i64, _>(0).map_err(|e| e.to_string())?,
                owner_id: row.try_get::<i64, _>(1).map_err(|e| e.to_string())?,
                business_id: row.try_get::<i64, _>(2).map_err(|e| e.to_string())?,
                name: row.try_get::<String, _>(3).map_err(|e| e.to_string())?,
                primary_color: row
                    .try_get::<Option<String>, _>(4)
                    .map_err(|e| e.to_string())?
                    .unwrap_or_default(),
                font: row
                    .try_get::<Option<String>, _>(5)
                    .map_err(|e| e.to_string())?
                    .unwrap_or_default(),
                header_style: row
                    .try_get::<Option<String>, _>(6)
                    .map_err(|e| e.to_string())?
                    .unwrap_or_default(),
                footer_style: row
                    .try_get::<Option<String>, _>(7)
                    .map_err(|e| e.to_string())?
                    .unwrap_or_default(),
                custom_css: row
                    .try_get::<Option<String>, _>(8)
                    .map_err(|e| e.to_string())?
                    .unwrap_or_default(),
                created_at: row
                    .try_get::<Option<NaiveDateTime>, _>(9)
                    .map_err(|e| e.to_string())?,
                updated_at: row
                    .try_get::<Option<NaiveDateTime>, _>(10)
                    .map_err(|e| e.to_string())?,
            });
        }
        Ok(items)
    }

    async fn create(
        &self,
        creator_id: i64,
        business_id: i64,
        input: &ThemeInput,
    ) -> Result<i64, String> {
        let result = sqlx::query(
            "INSERT INTO store_themes \
               (owner_id, business_id, name, primary_color, font, header_style, footer_style, custom_css) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(creator_id)
        .bind(business_id)
        .bind(&input.name)
        .bind(optional(&input.primary_color))
        .bind(optional(&input.font))
        .bind(optional(&input.header_style))
        .bind(optional(&input.footer_style))
        .bind(optional(&input.custom_css))
        .execute(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(result.last_insert_id() as i64)
    }

    async fn update(&self, business_id: i64, id: i64, input: &ThemeInput) -> Result<(), String> {
        sqlx::query(
            "UPDATE store_themes SET name = ?, primary_color = ?, font = ?, header_style = ?, \
                    footer_style = ?, custom_css = ? WHERE business_id = ? AND id = ?",
        )
        .bind(&input.name)
        .bind(optional(&input.primary_color))
        .bind(optional(&input.font))
        .bind(optional(&input.header_style))
        .bind(optional(&input.footer_style))
        .bind(optional(&input.custom_css))
        .bind(business_id)
        .bind(id)
        .execute(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(())
    }
}
