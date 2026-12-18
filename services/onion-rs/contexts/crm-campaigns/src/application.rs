use onion_platform::tenant::TenantResolver;
use std::sync::Arc;

use async_trait::async_trait;

use crate::domain::{
    validate_campaign_input, validate_campaign_status, validate_campaign_update_input, Campaign,
    CampaignError, CampaignInput, CampaignPage, CampaignUpdateInput,
};

const DEFAULT_LIST_LIMIT: i32 = 20;
const MAX_LIST_LIMIT: i32 = 100;

#[async_trait]
pub trait CampaignRepository: Send + Sync {
    async fn audience(&self, b: i64, segment: Option<i64>) -> Result<Audience, DeliveryError>;
    async fn sender(&self, b: i64) -> Result<Sender, DeliveryError>;
    async fn claim(&self, b: i64, id: i64) -> Result<Draft, DeliveryError>;
    async fn release(&self, b: i64, id: i64) -> sqlx::Result<()>;
    async fn enqueue(&self, message: &onion_platform::email::queue::Message) -> sqlx::Result<()>;
    async fn record(&self, b: i64, id: i64, total: i64, queued: &[i64]) -> sqlx::Result<()>;
    async fn unsubscribe(&self, b: i64, id: i64) -> sqlx::Result<()>;
    async fn failures(&self, b: i64, id: i64) -> sqlx::Result<(i64, i64)>;
    async fn list(&self, business_id: i64) -> Result<Vec<Campaign>, CampaignError>;
    async fn list_by_status(
        &self,
        business_id: i64,
        status: &str,
    ) -> Result<Vec<Campaign>, CampaignError>;
    async fn list_paginated(
        &self,
        business_id: i64,
        limit: i32,
        offset: i32,
    ) -> Result<Vec<Campaign>, CampaignError>;
    async fn count(&self, business_id: i64) -> Result<i64, CampaignError>;
    async fn get_by_id(&self, business_id: i64, id: i64) -> Result<Campaign, CampaignError>;
    async fn create(&self, input: &CampaignInput) -> Result<i64, CampaignError>;
    async fn update(&self, input: &CampaignUpdateInput) -> Result<(), CampaignError>;
    async fn update_status(
        &self,
        business_id: i64,
        id: i64,
        status: &str,
    ) -> Result<(), CampaignError>;
    async fn delete(&self, business_id: i64, id: i64) -> Result<(), CampaignError>;
}

pub struct CampaignsService {
    pub key: SigningKey,
    pub backplane: Arc<onion_platform::backplane::Backplane>,
    repository: Arc<dyn CampaignRepository>,
    tenant: Arc<dyn TenantResolver>,
}

pub type CampaignService = CampaignsService;
use crate::domain::delivery::*;

impl CampaignsService {
    pub async fn failures(&self, b: i64, id: i64) -> (i64, i64) {
        self.repository.failures(b, id).await.unwrap_or_else(|_| {
            eprintln!("crm: failed to get campaign send statistics");
            (0, 0)
        })
    }
    pub fn new(
        repository: Arc<dyn CampaignRepository>,
        tenant: Arc<dyn TenantResolver>,
        secret: &str,
        backplane: Arc<onion_platform::backplane::Backplane>,
    ) -> Self {
        Self {
            repository,
            tenant,
            key: SigningKey::new(secret),
            backplane,
        }
    }
    pub async fn audience(&self, b: i64, segment: Option<i64>) -> Result<Audience, DeliveryError> {
        self.repository.audience(b, segment).await
    }
    async fn invalidate(&self, b: i64) {
        self.backplane
            .invalidate(&[
                format!("cache:customer:{b}:*"),
                format!("crm:dashboard:{b}|domain=v2"),
            ])
            .await;
    }
    pub async fn unsubscribe(&self, b: i64, id: i64) -> sqlx::Result<()> {
        self.repository.unsubscribe(b, id).await?;
        self.invalidate(b).await;
        Ok(())
    }
    pub async fn send(&self, b: i64, id: i64) -> Result<usize, DeliveryError> {
        use onion_platform::config::{env_or_default, DEFAULT_API_URL};
        let sender = self.repository.sender(b).await?;
        if sender.address.trim().is_empty() {
            return Err(DeliveryError::Address);
        }
        let draft = self.repository.claim(b, id).await?;
        let prepare = async {
            if draft.subject.trim().is_empty() || draft.content.trim().is_empty() {
                return Err(DeliveryError::Incomplete);
            }
            let audience = self.audience(b, draft.segment).await?;
            let api = env_or_default("PUBLIC_API_URL", DEFAULT_API_URL);
            let mut queued = Vec::new();
            for m in audience.members {
                let link = format!("{api}/crm/public/unsubscribe?t={}", self.key.token(b, m.id));
                if self
                    .repository
                    .enqueue(&render(&draft, &sender, &m, &link))
                    .await
                    .is_err()
                {
                    if queued.is_empty() {
                        return Err(DeliveryError::Storage);
                    }
                    eprintln!(
                        "crm: campaign {id} stopped after {} queued recipients",
                        queued.len()
                    );
                    break;
                }
                queued.push(m.id);
            }
            Ok((audience.total, queued))
        }
        .await;
        let (total, queued) = match prepare {
            Ok(result) => result,
            Err(e) => {
                if self.repository.release(b, id).await.is_err() {
                    eprintln!("crm: failed to release campaign {id}")
                }
                return Err(e);
            }
        };
        self.repository.record(b, id, total, &queued).await?;
        self.invalidate(b).await;
        Ok(queued.len())
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn list(&self, business_id: i64) -> Result<Vec<Campaign>, CampaignError> {
        self.repository.list(business_id).await
    }

    pub async fn list_by_status(
        &self,
        business_id: i64,
        status: &str,
    ) -> Result<Vec<Campaign>, CampaignError> {
        if status.is_empty() {
            return self.list(business_id).await;
        }
        self.repository.list_by_status(business_id, status).await
    }

    pub async fn list_paginated(
        &self,
        business_id: i64,
        mut limit: i32,
        mut offset: i32,
    ) -> Result<CampaignPage, CampaignError> {
        if limit <= 0 {
            limit = DEFAULT_LIST_LIMIT;
        }
        if limit > MAX_LIST_LIMIT {
            limit = MAX_LIST_LIMIT;
        }
        if offset < 0 {
            offset = 0;
        }
        let campaigns = self
            .repository
            .list_paginated(business_id, limit, offset)
            .await?;
        let total = self.repository.count(business_id).await?;
        Ok(CampaignPage {
            campaigns,
            total,
            limit,
            offset,
        })
    }

    pub async fn get_by_id(&self, business_id: i64, id: i64) -> Result<Campaign, CampaignError> {
        self.repository.get_by_id(business_id, id).await
    }

    pub async fn create(&self, input: &CampaignInput) -> Result<i64, CampaignError> {
        validate_campaign_input(input)?;
        self.repository.create(input).await
    }

    pub async fn update(&self, input: &CampaignUpdateInput) -> Result<(), CampaignError> {
        validate_campaign_update_input(input)?;
        self.repository.update(input).await
    }

    pub async fn update_status(
        &self,
        business_id: i64,
        id: i64,
        status: &str,
    ) -> Result<(), CampaignError> {
        validate_campaign_status(status)?;
        self.repository.update_status(business_id, id, status).await
    }

    pub async fn delete(&self, business_id: i64, id: i64) -> Result<(), CampaignError> {
        self.repository.delete(business_id, id).await
    }
}
