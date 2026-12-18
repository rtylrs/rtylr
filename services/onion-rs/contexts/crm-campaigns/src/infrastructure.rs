use async_trait::async_trait;
use chrono::NaiveDateTime;
use sqlx::mysql::MySqlPool;
use sqlx::Row;

use crate::application::CampaignRepository;
use crate::domain::{Campaign, CampaignError, CampaignInput, CampaignUpdateInput};

const CAMPAIGN_COLUMNS: &str = "CAST(id AS SIGNED), CAST(owner_id AS SIGNED), \
    CAST(business_id AS SIGNED), name, description, CAST(channel AS CHAR), \
    CAST(status AS CHAR), segment_id, subject, content, CAST(scheduled_at AS DATETIME), CAST(sent_at AS DATETIME), \
    CAST(audience_count AS SIGNED), CAST(sent_count AS SIGNED), \
    CAST(delivered_count AS SIGNED), CAST(opened_count AS SIGNED), \
    CAST(clicked_count AS SIGNED), CAST(created_at AS DATETIME), CAST(updated_at AS DATETIME)";

#[derive(Clone)]
pub struct SqlxCampaignRepository {
    pool: MySqlPool,
}

impl SqlxCampaignRepository {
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

fn campaign_from_row(row: &sqlx::mysql::MySqlRow) -> Result<Campaign, CampaignError> {
    Ok(Campaign {
        id: row
            .try_get::<i64, _>(0)
            .map_err(|e| CampaignError::Other(e.to_string()))?,
        owner_id: row
            .try_get::<i64, _>(1)
            .map_err(|e| CampaignError::Other(e.to_string()))?,
        business_id: row
            .try_get::<i64, _>(2)
            .map_err(|e| CampaignError::Other(e.to_string()))?,
        name: row
            .try_get::<Option<String>, _>(3)
            .map_err(|e| CampaignError::Other(e.to_string()))?
            .unwrap_or_default(),
        description: row
            .try_get::<Option<String>, _>(4)
            .map_err(|e| CampaignError::Other(e.to_string()))?
            .unwrap_or_default(),
        campaign_type: row
            .try_get::<Option<String>, _>(5)
            .map_err(|e| CampaignError::Other(e.to_string()))?
            .unwrap_or_default(),
        status: row
            .try_get::<Option<String>, _>(6)
            .map_err(|e| CampaignError::Other(e.to_string()))?
            .unwrap_or_default(),
        audience_segment_id: row
            .try_get::<Option<i64>, _>(7)
            .map_err(|e| CampaignError::Other(e.to_string()))?,
        subject: row
            .try_get::<Option<String>, _>(8)
            .map_err(|e| CampaignError::Other(e.to_string()))?
            .unwrap_or_default(),
        body: row
            .try_get::<Option<String>, _>(9)
            .map_err(|e| CampaignError::Other(e.to_string()))?
            .unwrap_or_default(),
        scheduled_at: row
            .try_get::<Option<NaiveDateTime>, _>(10)
            .map_err(|e| CampaignError::Other(e.to_string()))?,
        sent_at: row
            .try_get::<Option<NaiveDateTime>, _>(11)
            .map_err(|e| CampaignError::Other(e.to_string()))?,
        audience_count: row
            .try_get::<Option<i64>, _>(12)
            .map_err(|e| CampaignError::Other(e.to_string()))?
            .unwrap_or(0),
        sent_count: row
            .try_get::<Option<i64>, _>(13)
            .map_err(|e| CampaignError::Other(e.to_string()))?
            .unwrap_or(0),
        delivered_count: row
            .try_get::<Option<i64>, _>(14)
            .map_err(|e| CampaignError::Other(e.to_string()))?
            .unwrap_or(0),
        open_count: row
            .try_get::<Option<i64>, _>(15)
            .map_err(|e| CampaignError::Other(e.to_string()))?
            .unwrap_or(0),
        clicked_count: row
            .try_get::<Option<i64>, _>(16)
            .map_err(|e| CampaignError::Other(e.to_string()))?
            .unwrap_or(0),
        created_at: row
            .try_get::<Option<NaiveDateTime>, _>(17)
            .map_err(|e| CampaignError::Other(e.to_string()))?,
        updated_at: row
            .try_get::<Option<NaiveDateTime>, _>(18)
            .map_err(|e| CampaignError::Other(e.to_string()))?,
    })
}

async fn fetch_campaigns(
    pool: &MySqlPool,
    query: &str,
    bind_business: i64,
) -> Result<Vec<Campaign>, CampaignError> {
    let rows = sqlx::query(query)
        .bind(bind_business)
        .fetch_all(pool)
        .await
        .map_err(|error| CampaignError::Other(error.to_string()))?;
    let mut campaigns = Vec::with_capacity(rows.len());
    for row in &rows {
        campaigns.push(campaign_from_row(row)?);
    }
    Ok(campaigns)
}

#[async_trait]
impl CampaignRepository for SqlxCampaignRepository {
    async fn failures(&self, b: i64, id: i64) -> sqlx::Result<(i64, i64)> {
        sqlx::query_as("SELECT COUNT(IF(status='bounced',1,NULL)),COUNT(IF(status='failed',1,NULL)) FROM crm_campaign_sends WHERE business_id=? AND campaign_id=?").bind(b).bind(id).fetch_one(&self.pool).await
    }
    async fn list(&self, business_id: i64) -> Result<Vec<Campaign>, CampaignError> {
        let query = format!(
            "SELECT {CAMPAIGN_COLUMNS} FROM crm_campaigns WHERE business_id = ? \
             ORDER BY created_at DESC LIMIT 100"
        );
        fetch_campaigns(&self.pool, &query, business_id).await
    }

    async fn list_by_status(
        &self,
        business_id: i64,
        status: &str,
    ) -> Result<Vec<Campaign>, CampaignError> {
        let query = format!(
            "SELECT {CAMPAIGN_COLUMNS} FROM crm_campaigns \
             WHERE business_id = ? AND status = ? ORDER BY created_at DESC LIMIT 100"
        );
        let rows = sqlx::query(&query)
            .bind(business_id)
            .bind(status)
            .fetch_all(&self.pool)
            .await
            .map_err(|error| CampaignError::Other(error.to_string()))?;
        let mut campaigns = Vec::with_capacity(rows.len());
        for row in &rows {
            campaigns.push(campaign_from_row(row)?);
        }
        Ok(campaigns)
    }

    async fn list_paginated(
        &self,
        business_id: i64,
        limit: i32,
        offset: i32,
    ) -> Result<Vec<Campaign>, CampaignError> {
        let query = format!(
            "SELECT {CAMPAIGN_COLUMNS} FROM crm_campaigns WHERE business_id = ? \
             ORDER BY created_at DESC LIMIT ? OFFSET ?"
        );
        let rows = sqlx::query(&query)
            .bind(business_id)
            .bind(limit)
            .bind(offset)
            .fetch_all(&self.pool)
            .await
            .map_err(|error| CampaignError::Other(error.to_string()))?;
        let mut campaigns = Vec::with_capacity(rows.len());
        for row in &rows {
            campaigns.push(campaign_from_row(row)?);
        }
        Ok(campaigns)
    }

    async fn count(&self, business_id: i64) -> Result<i64, CampaignError> {
        let row = sqlx::query("SELECT COUNT(*) FROM crm_campaigns WHERE business_id = ?")
            .bind(business_id)
            .fetch_one(&self.pool)
            .await
            .map_err(|error| CampaignError::Other(error.to_string()))?;
        row.try_get::<i64, _>(0)
            .map_err(|e| CampaignError::Other(e.to_string()))
    }

    async fn get_by_id(&self, business_id: i64, id: i64) -> Result<Campaign, CampaignError> {
        let query = format!(
            "SELECT {CAMPAIGN_COLUMNS} FROM crm_campaigns WHERE id = ? AND business_id = ?"
        );
        let row = sqlx::query(&query)
            .bind(id)
            .bind(business_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|error| CampaignError::Other(error.to_string()))?;
        match row {
            Some(row) => campaign_from_row(&row),
            None => Err(CampaignError::NotFound),
        }
    }

    async fn create(&self, input: &CampaignInput) -> Result<i64, CampaignError> {
        let result = sqlx::query(
            "INSERT INTO crm_campaigns \
               (owner_id, business_id, name, description, channel, segment_id, subject, content, scheduled_at) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(input.owner_id)
        .bind(input.business_id)
        .bind(&input.name)
        .bind(optional(&input.description))
        .bind(&input.campaign_type)
        .bind(input.audience_segment_id)
        .bind(optional(&input.subject))
        .bind(&input.body)
        .bind(input.scheduled_at)
        .execute(&self.pool)
        .await
        .map_err(|error| CampaignError::Other(error.to_string()))?;
        Ok(result.last_insert_id() as i64)
    }

    async fn update(&self, input: &CampaignUpdateInput) -> Result<(), CampaignError> {
        let business_id = if input.business_id == 0 {
            input.owner_id
        } else {
            input.business_id
        };
        let result = sqlx::query(
            "UPDATE crm_campaigns \
             SET name = ?, description = ?, channel = ?, segment_id = ?, subject = ?, \
                 content = ?, scheduled_at = ? \
             WHERE id = ? AND business_id = ?",
        )
        .bind(&input.name)
        .bind(optional(&input.description))
        .bind(&input.campaign_type)
        .bind(input.audience_segment_id)
        .bind(optional(&input.subject))
        .bind(&input.body)
        .bind(input.scheduled_at)
        .bind(input.id)
        .bind(business_id)
        .execute(&self.pool)
        .await
        .map_err(|error| CampaignError::Other(error.to_string()))?;
        if result.rows_affected() == 0 {
            self.get_by_id(business_id, input.id).await?;
        }
        Ok(())
    }

    async fn update_status(
        &self,
        business_id: i64,
        id: i64,
        status: &str,
    ) -> Result<(), CampaignError> {
        let result =
            sqlx::query("UPDATE crm_campaigns SET status = ? WHERE id = ? AND business_id = ?")
                .bind(status)
                .bind(id)
                .bind(business_id)
                .execute(&self.pool)
                .await
                .map_err(|error| CampaignError::Other(error.to_string()))?;
        if result.rows_affected() == 0 {
            self.get_by_id(business_id, id).await?;
        }
        Ok(())
    }

    async fn delete(&self, business_id: i64, id: i64) -> Result<(), CampaignError> {
        let result = sqlx::query("DELETE FROM crm_campaigns WHERE id = ? AND business_id = ?")
            .bind(id)
            .bind(business_id)
            .execute(&self.pool)
            .await
            .map_err(|error| CampaignError::Other(error.to_string()))?;
        if result.rows_affected() == 0 {
            return Err(CampaignError::NotFound);
        }
        Ok(())
    }
}
