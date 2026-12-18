use crate::domain::Lead;
use crate::domain::SalesError;
use onion_platform::tenant::TenantResolver;
use std::sync::Arc;
use voxie_contracts::contracts::crm::sales::v1::types::{Pipeline, PipelineFields};
#[async_trait::async_trait]
pub trait Repository: Send + Sync {
    async fn contracts(
        &self,
        b: i64,
        signed: Option<bool>,
        limit: i32,
        offset: i32,
    ) -> Result<voxie_contracts::contracts::crm::sales::v1::types::ListContractsResponse, SalesError>;
    async fn contract(
        &self,
        b: i64,
        id: i64,
    ) -> Result<voxie_contracts::contracts::crm::sales::v1::types::Contract, SalesError>;
    async fn save_contract(
        &self,
        b: i64,
        actor: i64,
        id: Option<i64>,
        terms: crate::domain::contracts::Terms,
    ) -> Result<voxie_contracts::contracts::crm::sales::v1::types::Contract, SalesError>;
    async fn pipelines(&self, b: i64) -> Result<Vec<Pipeline>, SalesError>;
    async fn save_pipeline(
        &self,
        b: i64,
        id: Option<i64>,
        p: PipelineFields,
    ) -> Result<Pipeline, SalesError>;
    async fn delete_pipeline(&self, b: i64, id: i64) -> Result<(), SalesError>;
    async fn leads(
        &self,
        b: i64,
        f: crate::domain::search::Filter,
    ) -> Result<voxie_contracts::contracts::crm::sales::v1::types::ListLeadsResponse, SalesError>;
    async fn stats(
        &self,
        b: i64,
        f: crate::domain::search::Filter,
    ) -> Result<voxie_contracts::contracts::crm::sales::v1::types::GetLeadStatsResponse, SalesError>;
    async fn counts(
        &self,
        b: i64,
        assigned: Option<i64>,
        today: chrono::NaiveDate,
    ) -> Result<
        voxie_contracts::contracts::crm::sales::v1::types::GetSalesTaskCountsResponse,
        SalesError,
    >;
    async fn tasks(
        &self,
        b: i64,
        f: voxie_contracts::contracts::crm::sales::v1::types::ListSalesTasksRequest,
    ) -> Result<voxie_contracts::contracts::crm::sales::v1::types::ListSalesTasksResponse, SalesError>;
    async fn task(
        &self,
        business: i64,
        actor: i64,
        change: crate::domain::work::Change,
    ) -> Result<Option<voxie_contracts::contracts::crm::sales::v1::types::SalesTask>, SalesError>;
    async fn log(
        &self,
        business: i64,
        actor: i64,
        input: voxie_contracts::contracts::crm::sales::v1::types::LogActivityRequest,
        at: i64,
    ) -> Result<voxie_contracts::contracts::crm::sales::v1::types::LogActivityResponse, SalesError>;
    async fn timeline(
        &self,
        business: i64,
        deal: bool,
        id: i64,
        cursor: String,
        limit: i32,
    ) -> Result<voxie_contracts::contracts::crm::sales::v1::types::ListActivitiesResponse, SalesError>;
    async fn delete_activity(&self, business: i64, id: i64) -> Result<(), SalesError>;
    async fn bulk(
        &self,
        business: i64,
        ids: &[i64],
        change: &crate::domain::Bulk,
    ) -> Result<(i64, Vec<crate::domain::Handover>), SalesError>;
    async fn save(
        &self,
        business: i64,
        actor: i64,
        id: Option<i64>,
        lead: Lead,
    ) -> Result<
        (
            Option<i64>,
            voxie_contracts::contracts::crm::sales::v1::types::Lead,
        ),
        SalesError,
    >;
    async fn remove(&self, business: i64, ids: &[i64], single: bool) -> Result<i64, SalesError>;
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
    async fn assigned(
        &self,
        business: i64,
        actor: i64,
        id: i64,
        user: i64,
        title: String,
    ) -> Result<(), String>;
    async fn resolve_lead(&self, business: i64, id: i64, user: Option<i64>) -> Result<(), String>;
    async fn captured(
        &self,
        business: i64,
        id: i64,
        title: String,
        source: String,
    ) -> Result<(), String>;
}
pub struct Sales {
    pub backplane: Arc<onion_platform::backplane::Backplane>,
    pub repo: Arc<dyn Repository>,
    pub tenant: Arc<dyn TenantResolver>,
    pub notices: Arc<dyn Notices>,
}
impl Sales {
    pub async fn save_contract(
        &self,
        b: i64,
        actor: i64,
        id: Option<i64>,
        terms: crate::domain::contracts::Terms,
    ) -> Result<voxie_contracts::contracts::crm::sales::v1::types::Contract, SalesError> {
        let contract = self.repo.save_contract(b, actor, id, terms).await?;
        self.backplane
            .invalidate(&[format!("cache:crm_sales:{b}:*")])
            .await;
        Ok(contract)
    }
    pub async fn save_pipeline(
        &self,
        b: i64,
        id: Option<i64>,
        mut p: PipelineFields,
    ) -> Result<Pipeline, SalesError> {
        crate::domain::pipelines::normalize(&mut p)?;
        if id.is_none() {
            self.repo.pipelines(b).await?;
        }
        self.repo.save_pipeline(b, id, p).await
    }
    pub async fn bulk(
        &self,
        business: i64,
        actor: i64,
        req: voxie_contracts::contracts::crm::sales::v1::types::UpdateLeadsRequest,
    ) -> Result<i64, SalesError> {
        use crate::domain::Bulk;
        let change = Bulk::parse(&req)?;
        let (count, changes) = self.repo.bulk(business, &req.ids, &change).await?;
        match change {
            Bulk::Status(status, _) if status == "disqualified" => {
                for id in req.ids {
                    if self.notices.resolve_lead(business, id, None).await.is_err() {
                        eprintln!("crm sales: failed to resolve disqualified lead {id}")
                    }
                }
            }
            Bulk::Assign(next) => {
                for (index, change) in changes.into_iter().enumerate() {
                    if self
                        .notices
                        .resolve_lead(business, change.id, change.previous)
                        .await
                        .is_err()
                    {
                        eprintln!("crm sales: failed to resolve lead {}", change.id)
                    }
                    if let Some(user) = next.filter(|v| *v != actor && index < 200) {
                        if self
                            .notices
                            .assigned(business, actor, change.id, user, change.title)
                            .await
                            .is_err()
                        {
                            eprintln!("crm sales: failed to announce assignment")
                        }
                    }
                }
            }
            _ => {}
        }
        Ok(count)
    }
    pub async fn save(
        &self,
        business: i64,
        actor: i64,
        id: Option<i64>,
        mut input: Lead,
    ) -> Result<voxie_contracts::contracts::crm::sales::v1::types::Lead, SalesError> {
        if id.is_none() {
            input.normalize().map_err(SalesError::Invalid)?
        }
        let (before, lead) = self.repo.save(business, actor, id, input).await?;
        if before != lead.assigned_to {
            if id.is_some()
                && self
                    .notices
                    .resolve_lead(business, lead.id, before)
                    .await
                    .is_err()
            {
                eprintln!("crm sales: failed to clear previous lead assignment")
            }
            if let Some(user) = lead.assigned_to.filter(|v| *v != actor) {
                let title = if lead.company_name.is_empty() {
                    format!("{} {}", lead.first_name, lead.last_name)
                        .trim()
                        .into()
                } else {
                    lead.company_name.clone()
                };
                if self
                    .notices
                    .assigned(business, actor, lead.id, user, title)
                    .await
                    .is_err()
                {
                    eprintln!("crm sales: failed to notify new lead owner")
                }
            }
        }
        if matches!(lead.status.as_str(), "qualified" | "disqualified")
            && self
                .notices
                .resolve_lead(business, lead.id, None)
                .await
                .is_err()
        {
            eprintln!("crm sales: failed to clear closed lead notifications")
        }
        Ok(lead)
    }
    pub async fn remove(
        &self,
        business: i64,
        ids: &[i64],
        single: bool,
    ) -> Result<i64, SalesError> {
        if ids.is_empty() || ids.len() > 1000 {
            return Err(SalesError::Invalid(
                "delete between 1 and 1000 leads at a time".into(),
            ));
        }
        let count = self.repo.remove(business, ids, single).await?;
        for &id in ids {
            if self.notices.resolve_lead(business, id, None).await.is_err() {
                eprintln!("crm sales: failed to clear lead notification {id}")
            }
        }
        Ok(count)
    }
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
