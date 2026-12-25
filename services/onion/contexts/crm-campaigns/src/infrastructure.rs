use async_trait::async_trait;
use chrono::NaiveDateTime;
use sqlx::mysql::MySqlPool;
use sqlx::Row;

use crate::application::CampaignRepository;
use crate::domain::delivery::*;
#[cfg(test)]
mod tests;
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
    let rows = sqlx::query(sqlx::AssertSqlSafe(query))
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
    async fn audience(&self, b: i64, segment: Option<i64>) -> Result<Audience, DeliveryError> {
        use onion_crm_segments::infrastructure::{segment_rule_filter, RuleArg};
        let mut conditions = "business_id=? AND is_active=TRUE".to_owned();
        let mut args = Vec::new();
        if let Some(id) = segment {
            let rules = sqlx::query_scalar::<_, Option<String>>(
                "SELECT CAST(rules AS CHAR) FROM crm_segments WHERE business_id=? AND id=?",
            )
            .bind(b)
            .bind(id)
            .fetch_optional(&self.pool)
            .await?
            .ok_or(DeliveryError::MissingSegment)?
            .unwrap_or_default();
            if let Some((sql, values)) = segment_rule_filter(rules.as_bytes()) {
                conditions.push_str(&format!(" AND ({sql})"));
                args = values;
            }
        }
        let count = format!("SELECT COUNT(*) FROM crm_customers WHERE {conditions}");
        let list=format!("SELECT id,first_name,last_name,email,CAST(loyalty_points AS SIGNED),CAST(loyalty_tier AS CHAR) FROM crm_customers WHERE {conditions} AND COALESCE(email,'')<>'' AND JSON_EXTRACT(consent,'$.marketing')=CAST('true' AS JSON) ORDER BY id");
        let mut count_query = sqlx::query(sqlx::AssertSqlSafe(count.as_str())).bind(b);
        let mut list_query = sqlx::query(sqlx::AssertSqlSafe(list.as_str())).bind(b);
        for arg in args {
            match arg {
                RuleArg::Int(n) => {
                    count_query = count_query.bind(n);
                    list_query = list_query.bind(n)
                }
                RuleArg::Text(v) => {
                    count_query = count_query.bind(v.clone());
                    list_query = list_query.bind(v)
                }
                RuleArg::Bool(v) => {
                    count_query = count_query.bind(v);
                    list_query = list_query.bind(v)
                }
            }
        }
        let (total, rows) = tokio::try_join!(
            count_query.fetch_one(&self.pool),
            list_query.fetch_all(&self.pool)
        )?;
        let total = total.try_get(0)?;
        let mut members = Vec::new();
        for r in rows {
            members.push(Member {
                id: r.try_get(0)?,
                first: r.try_get::<Option<String>, _>(1)?.unwrap_or_default(),
                last: r.try_get::<Option<String>, _>(2)?.unwrap_or_default(),
                email: r.try_get::<String, _>(3)?.trim().into(),
                points: r.try_get::<Option<i64>, _>(4)?.unwrap_or_default(),
                tier: r.try_get::<Option<String>, _>(5)?.unwrap_or_default(),
            });
        }
        Ok(Audience { total, members })
    }
    async fn sender(&self, b: i64) -> Result<Sender, DeliveryError> {
        let (name,site,business,address,reply,contact)=sqlx::query_as::<_,(String,String,String,String,String,String)>("SELECT COALESCE(c.sender_name,''),COALESCE(c.site_name,''),b.name,COALESCE(c.address,''),COALESCE(c.reply_to_email,''),COALESCE(c.contact_email,'') FROM businesses b LEFT JOIN config c ON c.business_id=b.id WHERE b.id=? LIMIT 1").bind(b).fetch_one(&self.pool).await?;
        let choose = |items: &[&str]| {
            items
                .iter()
                .map(|v| v.trim())
                .find(|v| !v.is_empty())
                .unwrap_or_default()
                .to_owned()
        };
        Ok(Sender {
            name: choose(&[&name, &site, &business]),
            address: address.trim().into(),
            reply: choose(&[&reply, &contact]),
        })
    }
    async fn claim(&self, b: i64, id: i64) -> Result<Draft, DeliveryError> {
        let claimed=sqlx::query("UPDATE crm_campaigns SET status='sent',sent_at=NOW() WHERE business_id=? AND id=? AND channel='email' AND status IN ('draft','scheduled','active','paused')").bind(b).bind(id).execute(&self.pool).await?.rows_affected();
        let (segment, subject, content) =
            sqlx::query_as::<_, (Option<i64>, Option<String>, String)>(
                "SELECT segment_id,subject,content FROM crm_campaigns WHERE business_id=? AND id=?",
            )
            .bind(b)
            .bind(id)
            .fetch_optional(&self.pool)
            .await?
            .ok_or(DeliveryError::Missing)?;
        if claimed == 0 {
            return Err(DeliveryError::Conflict);
        }
        Ok(Draft {
            id,
            segment,
            subject: subject.unwrap_or_default(),
            content,
        })
    }
    async fn release(&self, b: i64, id: i64) -> sqlx::Result<()> {
        sqlx::query("UPDATE crm_campaigns SET status='draft',sent_at=NULL WHERE business_id=? AND id=? AND status='sent'").bind(b).bind(id).execute(&self.pool).await?;
        Ok(())
    }
    async fn enqueue(
        &self,
        messages: &[onion_platform::email::queue::Message],
    ) -> sqlx::Result<()> {
        onion_platform::email::queue::enqueue_all(&self.pool, messages).await
    }
    async fn record(&self, b: i64, id: i64, total: i64, queued: &[i64]) -> sqlx::Result<()> {
        let mut tx = self.pool.begin().await?;
        for chunk in queued.chunks(500) {
            let mut q=sqlx::QueryBuilder::<sqlx::MySql>::new("INSERT INTO crm_campaign_sends(campaign_id,business_id,customer_id,status,sent_at) ");
            q.push_values(chunk, |mut row, customer| {
                row.push_bind(id)
                    .push_bind(b)
                    .push_bind(*customer)
                    .push("'queued'")
                    .push("NOW()");
            });
            q.build().execute(&mut *tx).await?;
        }
        sqlx::query(
            "UPDATE crm_campaigns SET audience_count=?,sent_count=? WHERE business_id=? AND id=?",
        )
        .bind(total)
        .bind(queued.len() as i64)
        .bind(b)
        .bind(id)
        .execute(&mut *tx)
        .await?;
        tx.commit().await
    }
    async fn unsubscribe(&self, b: i64, id: i64) -> sqlx::Result<()> {
        sqlx::query("UPDATE crm_customers SET consent=JSON_SET(COALESCE(consent,JSON_OBJECT()),'$.marketing',CAST('false' AS JSON)) WHERE business_id=? AND id=?").bind(b).bind(id).execute(&self.pool).await?;
        Ok(())
    }
    async fn failures(&self, b: i64, id: i64) -> sqlx::Result<(i64, i64)> {
        sqlx::query_as("SELECT COUNT(IF(status='bounced',1,NULL)),COUNT(IF(status='failed',1,NULL)) FROM crm_campaign_sends WHERE business_id=? AND campaign_id=?").bind(b).bind(id).fetch_one(&self.pool).await
    }
    async fn list(&self, business_id: i64) -> Result<Vec<Campaign>, CampaignError> {
        let query = format!(
            "SELECT {CAMPAIGN_COLUMNS} FROM crm_campaigns WHERE business_id = ? \
             ORDER BY created_at DESC, id DESC LIMIT 100"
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
             WHERE business_id = ? AND status = ? ORDER BY created_at DESC, id DESC LIMIT 100"
        );
        let rows = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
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
             ORDER BY created_at DESC, id DESC LIMIT ? OFFSET ?"
        );
        let rows = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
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
        let row = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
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
