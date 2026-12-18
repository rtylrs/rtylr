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
    repository: Arc<dyn CampaignRepository>,
    tenant: Arc<dyn TenantResolver>,
}

pub type CampaignService = CampaignsService;

impl CampaignsService {
    pub async fn failures(&self, b: i64, id: i64) -> (i64, i64) {
        self.repository.failures(b, id).await.unwrap_or_else(|_| {
            eprintln!("crm: failed to get campaign send statistics");
            (0, 0)
        })
    }
    pub fn new(repository: Arc<dyn CampaignRepository>, tenant: Arc<dyn TenantResolver>) -> Self {
        Self { repository, tenant }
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
