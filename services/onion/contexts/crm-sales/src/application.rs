use crate::domain::deals::Board;
use crate::domain::work::Change;
use crate::domain::Chunk;
use crate::domain::Lead;
use crate::domain::SalesError;
use onion_platform::tenant::TenantResolver;
use std::sync::Arc;
use voxie_contracts::contracts::crm::sales::v1::types::{
    ConvertLeadBody, ConvertLeadResponse, GetSalesActivityResponse,
};
use voxie_contracts::contracts::crm::sales::v1::types::{Deal, DealFields, GetDealResponse};
use voxie_contracts::contracts::crm::sales::v1::types::{
    GetDealBoardResponse, GetDealStatsResponse, ListDealsRequest, ListDealsResponse,
};
use voxie_contracts::contracts::crm::sales::v1::types::{
    ImportLeadRowResult, LeadImport, UndoLeadImportResponse,
};
use voxie_contracts::contracts::crm::sales::v1::types::{
    LogActivityRequest, LogActivityResponse, SalesTask,
};
use voxie_contracts::contracts::crm::sales::v1::types::{Pipeline, PipelineFields};
#[async_trait::async_trait]
pub trait Repository: Send + Sync {
    async fn imports(&self, b: i64) -> Result<Vec<LeadImport>, SalesError>;
    async fn start(
        &self,
        b: i64,
        actor: i64,
        name: String,
        total: i32,
    ) -> Result<LeadImport, SalesError>;
    async fn chunk(
        &self,
        b: i64,
        actor: i64,
        id: i64,
        chunk: Chunk,
    ) -> Result<Vec<ImportLeadRowResult>, SalesError>;
    async fn finish(&self, b: i64, id: i64) -> Result<LeadImport, SalesError>;
    async fn shares(&self, b: i64, id: i64) -> sqlx::Result<Vec<(i64, i64)>>;
    async fn undo(&self, b: i64, id: i64) -> Result<UndoLeadImportResponse, SalesError>;
    async fn activity(
        &self,
        b: i64,
        rep: Option<i64>,
        days: i32,
        day: (chrono::NaiveDate, chrono::Duration),
    ) -> Result<GetSalesActivityResponse, SalesError>;
    async fn convert(
        &self,
        b: i64,
        actor: i64,
        id: i64,
        fields: Option<DealFields>,
    ) -> Result<(ConvertLeadResponse, String), SalesError>;
    async fn deals(&self, b: i64, f: ListDealsRequest) -> Result<ListDealsResponse, SalesError>;
    async fn board(
        &self,
        b: i64,
        f: Board,
        search: String,
    ) -> Result<GetDealBoardResponse, SalesError>;
    async fn deal_stats(
        &self,
        b: i64,
        f: Board,
        day: (chrono::NaiveDate, chrono::Duration),
    ) -> Result<GetDealStatsResponse, SalesError>;
    async fn transition(
        &self,
        b: i64,
        actor: i64,
        id: i64,
        change: crate::domain::deals::Transition,
    ) -> Result<crate::domain::deals::Moved, SalesError>;
    async fn deal(&self, b: i64, id: i64) -> Result<GetDealResponse, SalesError>;
    async fn save_deal(
        &self,
        b: i64,
        actor: i64,
        id: Option<i64>,
        fields: DealFields,
    ) -> Result<(Option<i64>, Deal, String), SalesError>;
    async fn delete_deal(&self, b: i64, id: i64) -> Result<(), SalesError>;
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
    /// The Work tasks of these follow-ups. `key` says whose IDs they are: `id` for the follow-ups
    /// themselves, `lead_id` or `deal_id` for all those of leads or deals.
    async fn work_tasks(&self, b: i64, key: &str, ids: &[i64]) -> sqlx::Result<Vec<i64>>;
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
    async fn imported(
        &self,
        b: i64,
        actor: i64,
        user: i64,
        id: i64,
        file: &str,
        count: i64,
    ) -> Result<(), String>;
    async fn moved(
        &self,
        b: i64,
        actor: i64,
        user: i64,
        m: &crate::domain::deals::Moved,
    ) -> Result<(), String>;
    async fn resolve(
        &self,
        business: i64,
        id: i64,
        user: Option<i64>,
        deal: bool,
    ) -> Result<(), String>;
    async fn assigned(
        &self,
        business: i64,
        actor: i64,
        id: i64,
        user: i64,
        title: String,
        pipeline: Option<String>,
    ) -> Result<(), String>;
    /// Tells one rep about each lead they were given. A lead that cannot be
    /// announced does not stop the rest.
    async fn leads_assigned(
        &self,
        business: i64,
        actor: i64,
        user: i64,
        leads: Vec<(i64, String)>,
    ) -> Result<(), String>;
    async fn resolve_lead(&self, business: i64, id: i64, user: Option<i64>) -> Result<(), String> {
        self.resolve(business, id, user, false).await
    }
    /// `resolve_lead` for many leads at once.
    async fn resolve_leads(
        &self,
        business: i64,
        leads: &[(i64, Option<i64>)],
    ) -> Result<(), String>;
    async fn captured(
        &self,
        business: i64,
        id: i64,
        title: String,
        source: String,
    ) -> Result<(), String>;
    /// Tells Work about the task it got for a new follow-up, given the ID of the CRM task.
    async fn follow_up_created(&self, business: i64, actor: i64, id: i64) -> Result<(), String>;
    /// Tells Work that follow-ups were finished or deleted, given the IDs of their Work tasks.
    async fn follow_ups_closed(&self, business: i64, work: &[i64]) -> Result<(), String>;
}
pub struct Sales {
    pub backplane: Arc<onion_platform::backplane::Backplane>,
    pub repo: Arc<dyn Repository>,
    pub tenant: Arc<dyn TenantResolver>,
    pub notices: Arc<dyn Notices>,
}
/// The change in CRM is saved by now, so it stays when nobody can be told, and whoever made it does
/// not wait long for that.
async fn tell_work(told: impl std::future::Future<Output = Result<(), String>>) {
    let told = tokio::time::timeout(std::time::Duration::from_secs(5), told).await;
    if let Err(e) = told.unwrap_or_else(|_| Err("timed out".into())) {
        eprintln!("crm sales: failed to tell Work about a follow-up: {e}")
    }
}
/// The Work tasks of deleted leads: all of them, without the ones that converted leads kept. None
/// when it is not known which were kept.
fn without(mut work: Vec<i64>, kept: sqlx::Result<Vec<i64>>) -> Vec<i64> {
    let kept = kept.unwrap_or_else(|_| work.clone());
    work.retain(|id| !kept.contains(id));
    work
}
impl Sales {
    pub async fn task(
        &self,
        b: i64,
        actor: i64,
        change: Change,
    ) -> Result<Option<SalesTask>, SalesError> {
        let created = matches!(change, Change::Create(_));
        let closes = match change {
            Change::Complete(id, true) | Change::Delete(id) => Some(id),
            _ => None,
        };
        let work = self.work_tasks(b, "id", closes.as_slice()).await;
        let task = self.repo.task(b, actor, change).await?;
        self.closed(b, work).await;
        self.announce(b, actor, task.as_ref().filter(|_| created))
            .await;
        Ok(task)
    }
    pub async fn log(
        &self,
        b: i64,
        actor: i64,
        input: LogActivityRequest,
        at: i64,
    ) -> Result<LogActivityResponse, SalesError> {
        let work = self.work_tasks(b, "id", input.task_id.as_slice()).await;
        let logged = self.repo.log(b, actor, input, at).await?;
        self.closed(b, work).await;
        self.announce(b, actor, logged.follow_up.as_deref()).await;
        Ok(logged)
    }
    async fn announce(&self, b: i64, actor: i64, follow_up: Option<&SalesTask>) {
        let Some(task) = follow_up else { return };
        tell_work(self.notices.follow_up_created(b, actor, task.id)).await;
    }
    /// Read this before a change that deletes follow-ups, because their links are gone afterwards.
    async fn work_tasks(&self, b: i64, key: &str, ids: &[i64]) -> Vec<i64> {
        if ids.is_empty() {
            return vec![];
        }
        // Without them the change is still right, and only the notifications stay.
        let work = self.repo.work_tasks(b, key, ids).await;
        work.unwrap_or_default()
    }
    async fn closed(&self, b: i64, work: Vec<i64>) {
        if !work.is_empty() {
            tell_work(self.notices.follow_ups_closed(b, &work)).await;
        }
    }
    pub async fn finish_import(&self, b: i64, id: i64) -> Result<LeadImport, SalesError> {
        let batch = self.repo.finish(b, id).await?;
        if batch.status == "completed" {
            match self.repo.shares(b, id).await {
                Ok(rows) => {
                    for (user, count) in rows {
                        if user != batch.created_by
                            && self
                                .notices
                                .imported(b, batch.created_by, user, id, &batch.file_name, count)
                                .await
                                .is_err()
                        {
                            eprintln!("crm sales: failed to send import summary")
                        }
                    }
                }
                Err(_) => eprintln!("crm sales: failed to count leads per rep"),
            }
        }
        Ok(batch)
    }
    pub async fn convert(
        &self,
        b: i64,
        actor: i64,
        id: i64,
        body: ConvertLeadBody,
    ) -> Result<ConvertLeadResponse, SalesError> {
        let mut f = *body.deal.unwrap_or_default();
        let cents = if f.value.trim().is_empty() {
            0
        } else {
            onion_platform::money::from_string(f.value.trim())
                .ok_or_else(|| SalesError::Invalid("value must be a decimal amount".into()))?
        };
        let lead = self.repo.lead(b, id).await?.ok_or(SalesError::Missing)?;
        if lead.status == "qualified" {
            return Err(SalesError::Converted);
        }
        if body.create_deal {
            if f.title.is_empty() {
                f.title = if lead.company_name.is_empty() {
                    format!("{} {}", lead.first_name, lead.last_name)
                        .trim()
                        .into()
                } else {
                    lead.company_name
                };
            }
            if let Some(value) = lead.value.filter(|_| cents == 0) {
                f.value = value;
                if f.billing.is_empty() {
                    f.billing = lead.billing;
                }
            }
            crate::domain::deals::normalize(&mut f)?;
        }
        let (result, pipeline) = self
            .repo
            .convert(b, actor, id, body.create_deal.then_some(f))
            .await?;
        if self.notices.resolve_lead(b, id, None).await.is_err() {
            eprintln!("crm sales: failed to clear converted lead notifications")
        }
        if let Some(deal) = &result.deal {
            if let Some(user) = deal.assigned_to.filter(|n| *n > 0 && *n != actor) {
                if self
                    .notices
                    .assigned(b, actor, deal.id, user, deal.title.clone(), Some(pipeline))
                    .await
                    .is_err()
                {
                    eprintln!("crm sales: failed to announce converted deal")
                }
            }
        }
        Ok(result)
    }
    pub async fn transition(
        &self,
        b: i64,
        actor: i64,
        id: i64,
        change: crate::domain::deals::Transition,
    ) -> Result<crate::domain::deals::Moved, SalesError> {
        use crate::domain::deals::Transition;
        if let Transition::Lose(reason) = &change {
            if reason.is_empty() {
                return Err(SalesError::Invalid("a lost deal needs a reason".into()));
            }
        }
        if let Transition::Win(Some(f)) = &change {
            if !f.value.trim().is_empty()
                && onion_platform::money::from_string(f.value.trim()).is_none()
            {
                return Err(SalesError::Invalid("value must be a decimal amount".into()));
            }
        }
        let moved = self.repo.transition(b, actor, id, change).await?;
        if moved.deal.status == "won" {
            self.backplane
                .invalidate(&[format!("cache:crm_sales:{b}:*")])
                .await;
        }
        if moved.deal.status != "open" && self.notices.resolve(b, id, None, true).await.is_err() {
            eprintln!("crm sales: failed to clear closed deal notifications")
        }
        if let Some(user) = moved.deal.assigned_to.filter(|v| *v > 0 && *v != actor) {
            if self.notices.moved(b, actor, user, &moved).await.is_err() {
                eprintln!("crm sales: failed to notify deal owner of stage change")
            }
        }
        Ok(moved)
    }
    pub async fn save_deal(
        &self,
        b: i64,
        actor: i64,
        id: Option<i64>,
        mut f: DealFields,
    ) -> Result<Deal, SalesError> {
        crate::domain::deals::normalize(&mut f)?;
        let (previous, deal, pipeline) = self.repo.save_deal(b, actor, id, f).await?;
        if previous != deal.assigned_to {
            let closed = id.is_some() && deal.status != "open";
            if (previous.is_some() || closed)
                && self
                    .notices
                    .resolve(b, deal.id, previous, true)
                    .await
                    .is_err()
            {
                eprintln!("crm sales: failed to resolve deal assignment")
            }
            if let Some(user) = deal.assigned_to.filter(|v| *v != actor && !closed) {
                if self
                    .notices
                    .assigned(b, actor, deal.id, user, deal.title.clone(), Some(pipeline))
                    .await
                    .is_err()
                {
                    eprintln!("crm sales: failed to notify deal owner")
                }
            }
        }
        Ok(deal)
    }
    pub async fn delete_deal(&self, b: i64, id: i64) -> Result<(), SalesError> {
        let work = self.work_tasks(b, "deal_id", &[id]).await;
        self.repo.delete_deal(b, id).await?;
        self.closed(b, work).await;
        if self.notices.resolve(b, id, None, true).await.is_err() {
            eprintln!("crm sales: failed to clear deal notifications")
        }
        Ok(())
    }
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
                let leads: Vec<_> = req.ids.iter().map(|id| (*id, None)).collect();
                if self.notices.resolve_leads(business, &leads).await.is_err() {
                    eprintln!("crm sales: failed to resolve disqualified leads")
                }
            }
            Bulk::Assign(next) => {
                let leads: Vec<_> = changes.iter().map(|c| (c.id, c.previous)).collect();
                if self.notices.resolve_leads(business, &leads).await.is_err() {
                    eprintln!("crm sales: failed to resolve reassigned leads")
                }
                if let Some(user) = next.filter(|v| *v != actor && !changes.is_empty()) {
                    let leads = changes.into_iter().take(200);
                    let leads = leads.map(|c| (c.id, c.title)).collect();
                    if self
                        .notices
                        .leads_assigned(business, actor, user, leads)
                        .await
                        .is_err()
                    {
                        eprintln!("crm sales: failed to announce assignments")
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
                    .assigned(business, actor, lead.id, user, title, None)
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
        let work = self.work_tasks(business, "lead_id", ids).await;
        let count = self.repo.remove(business, ids, single).await?;
        let left = self.repo.work_tasks(business, "lead_id", ids).await;
        self.closed(business, without(work, left)).await;
        let leads: Vec<_> = ids.iter().map(|id| (*id, None)).collect();
        if self.notices.resolve_leads(business, &leads).await.is_err() {
            eprintln!("crm sales: failed to clear notifications of deleted leads")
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
#[cfg(test)]
mod tests {
    #[test]
    fn nothing_is_cleared_when_it_is_not_known_which_leads_stayed() {
        let all = || vec![1, 2, 3];
        assert_eq!(super::without(all(), Ok(vec![])), all());
        assert_eq!(super::without(all(), Ok(vec![2])), [1, 3]);
        assert!(super::without(all(), Err(sqlx::Error::PoolTimedOut)).is_empty());
    }
}
