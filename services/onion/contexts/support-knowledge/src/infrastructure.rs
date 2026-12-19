use async_trait::async_trait;
use chrono::NaiveDateTime;
use sqlx::mysql::MySqlPool;
use sqlx::Row;

use crate::application::ArticleRepository;
use crate::domain::{Article, ArticleError, ArticleInput};

#[derive(Clone)]
pub struct SqlxArticleRepository {
    pool: MySqlPool,
}

impl SqlxArticleRepository {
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

fn article_from_row(row: &sqlx::mysql::MySqlRow) -> Result<Article, ArticleError> {
    Ok(Article {
        id: row
            .try_get::<i64, _>(0)
            .map_err(|e| ArticleError::Other(e.to_string()))?,
        business_id: row
            .try_get::<i64, _>(1)
            .map_err(|e| ArticleError::Other(e.to_string()))?,
        title: row
            .try_get::<String, _>(2)
            .map_err(|e| ArticleError::Other(e.to_string()))?,
        slug: row
            .try_get::<String, _>(3)
            .map_err(|e| ArticleError::Other(e.to_string()))?,
        body: row
            .try_get::<String, _>(4)
            .map_err(|e| ArticleError::Other(e.to_string()))?,
        category: row
            .try_get::<Option<String>, _>(5)
            .map_err(|e| ArticleError::Other(e.to_string()))?
            .unwrap_or_default(),
        is_published: row
            .try_get::<Option<i64>, _>(6)
            .map_err(|e| ArticleError::Other(e.to_string()))?
            .map(|value| value != 0)
            .unwrap_or(false),
        views: row
            .try_get::<Option<i32>, _>(7)
            .map_err(|e| ArticleError::Other(e.to_string()))?
            .unwrap_or(0),
        created_at: row
            .try_get::<Option<NaiveDateTime>, _>(8)
            .map_err(|e| ArticleError::Other(e.to_string()))?,
        updated_at: row
            .try_get::<Option<NaiveDateTime>, _>(9)
            .map_err(|e| ArticleError::Other(e.to_string()))?,
    })
}

#[async_trait]
impl ArticleRepository for SqlxArticleRepository {
    async fn list(
        &self,
        business_id: i64,
        page: i32,
        page_size: i32,
    ) -> Result<(Vec<Article>, i64), ArticleError> {
        let page = if page < 1 { 1 } else { page };
        let page_size = if !(1..=100).contains(&page_size) {
            20
        } else {
            page_size
        };
        let offset = i64::from(page - 1) * i64::from(page_size);
        let total_row = sqlx::query("SELECT COUNT(*) FROM support_articles WHERE business_id = ?")
            .bind(business_id)
            .fetch_one(&self.pool)
            .await
            .map_err(|error| ArticleError::Other(error.to_string()))?;
        let total = total_row
            .try_get::<i64, _>(0)
            .map_err(|e| ArticleError::Other(e.to_string()))?;
        let rows = sqlx::query(
            "SELECT CAST(id AS SIGNED), CAST(business_id AS SIGNED), title, slug, body, category, \
                    CAST(is_published AS SIGNED), views, CAST(created_at AS DATETIME) AS created_at, CAST(updated_at AS DATETIME) AS updated_at \
             FROM support_articles WHERE business_id = ? \
             ORDER BY created_at DESC LIMIT ? OFFSET ?",
        )
        .bind(business_id)
        .bind(i64::from(page_size))
        .bind(offset)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| ArticleError::Other(error.to_string()))?;
        let mut items = Vec::with_capacity(rows.len());
        for row in &rows {
            items.push(article_from_row(row)?);
        }
        Ok((items, total))
    }

    async fn create(&self, input: &ArticleInput) -> Result<i64, ArticleError> {
        let result = sqlx::query(
            "INSERT INTO support_articles (business_id, title, slug, body, category, is_published) \
             VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(input.business_id)
        .bind(&input.title)
        .bind(&input.slug)
        .bind(&input.body)
        .bind(optional(&input.category))
        .bind(input.is_published)
        .execute(&self.pool)
        .await
        .map_err(|error| ArticleError::Other(error.to_string()))?;
        Ok(result.last_insert_id() as i64)
    }

    async fn update(
        &self,
        business_id: i64,
        id: i64,
        input: &ArticleInput,
    ) -> Result<(), ArticleError> {
        sqlx::query(
            "UPDATE support_articles SET title = ?, slug = ?, body = ?, category = ?, \
                    is_published = ? WHERE business_id = ? AND id = ?",
        )
        .bind(&input.title)
        .bind(&input.slug)
        .bind(&input.body)
        .bind(optional(&input.category))
        .bind(input.is_published)
        .bind(business_id)
        .bind(id)
        .execute(&self.pool)
        .await
        .map_err(|error| ArticleError::Other(error.to_string()))?;
        Ok(())
    }

    async fn delete(&self, business_id: i64, id: i64) -> Result<(), ArticleError> {
        sqlx::query("DELETE FROM support_articles WHERE business_id = ? AND id = ?")
            .bind(business_id)
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|error| ArticleError::Other(error.to_string()))?;
        Ok(())
    }
}
