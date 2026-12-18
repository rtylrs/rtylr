use crate::domain::Lead;
use onion_platform::tenant::TenantResolver;
use std::sync::Arc;
#[async_trait::async_trait]
pub trait Repository: Send + Sync {
    async fn lead(
        &self,
        business: i64,
        id: i64,
    ) -> sqlx::Result<Option<voxie_contracts::contracts::crm::sales::v1::types::Lead>>;
    async fn facets(
        &self,
        business: i64,
    ) -> sqlx::Result<voxie_contracts::contracts::crm::sales::v1::types::ListLeadFacetsResponse>;
    async fn reps(&self, business: i64) -> sqlx::Result<Vec<(i64, String)>>;
    async fn capture(&self, venue: i64) -> sqlx::Result<Option<(i64, i64, Lead)>>;
}
#[async_trait::async_trait]
pub trait Notices: Send + Sync {
    async fn captured(
        &self,
        business: i64,
        id: i64,
        title: String,
        source: String,
    ) -> Result<(), String>;
}
pub struct Sales {
    pub repo: Arc<dyn Repository>,
    pub tenant: Arc<dyn TenantResolver>,
    pub notices: Arc<dyn Notices>,
}
impl Sales {
    pub async fn activate(&self, venue: i64) -> Result<(), String> {
        if let Some((business, id, lead)) = self
            .repo
            .capture(venue)
            .await
            .map_err(|_| "CRM lead storage failed")?
        {
            self.notices
                .captured(business, id, lead.display_name(), lead.source)
                .await?;
        }
        Ok(())
    }
}
