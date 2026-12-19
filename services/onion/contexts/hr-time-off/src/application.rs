use std::sync::Arc;

use async_trait::async_trait;
use onion_platform::tenant::TenantResolver;

use crate::domain::{
    type_label, TimeOffApprovalInput, TimeOffError, TimeOffInput, TimeOffNotice, TimeOffRef,
    TimeOffRequest, TIME_OFF_APPROVED, TIME_OFF_REJECTED, TIME_OFF_REQUESTED,
};

#[async_trait]
pub trait TimeOffRepository: Send + Sync {
    async fn list_time_off_requests(
        &self,
        business_id: i64,
    ) -> Result<Vec<TimeOffRequest>, TimeOffError>;
    async fn list_time_off_requests_for_user(
        &self,
        business_id: i64,
        user_id: i64,
    ) -> Result<Vec<TimeOffRequest>, TimeOffError>;
    async fn staff_belongs_to_user(
        &self,
        business_id: i64,
        user_id: i64,
        staff_id: i64,
    ) -> Result<bool, TimeOffError>;
    async fn create_time_off_request(&self, input: &TimeOffInput) -> Result<i64, TimeOffError>;
    async fn approve_time_off_request(
        &self,
        business_id: i64,
        input: &TimeOffApprovalInput,
    ) -> Result<(), TimeOffError>;
    async fn time_off_notice_ref(
        &self,
        business_id: i64,
        id: i64,
    ) -> Result<TimeOffRef, TimeOffError>;
}

#[async_trait]
pub trait TimeOffNotifier: Send + Sync {
    async fn notify(&self, notice: &TimeOffNotice) -> Result<(), String>;
    async fn resolve(&self, business_id: i64, request_id: i64) -> Result<(), String>;
    async fn approvers(&self, business_id: i64) -> Result<Vec<i64>, String>;
}

pub struct NoopTimeOffNotifier;

#[async_trait]
impl TimeOffNotifier for NoopTimeOffNotifier {
    async fn notify(&self, _notice: &TimeOffNotice) -> Result<(), String> {
        Ok(())
    }
    async fn resolve(&self, _business_id: i64, _request_id: i64) -> Result<(), String> {
        Ok(())
    }
    async fn approvers(&self, _business_id: i64) -> Result<Vec<i64>, String> {
        Ok(Vec::new())
    }
}

pub struct TimeOffService {
    repository: Arc<dyn TimeOffRepository>,
    tenant: Arc<dyn TenantResolver>,
    notifier: Arc<dyn TimeOffNotifier>,
}

impl TimeOffService {
    pub fn new(repository: Arc<dyn TimeOffRepository>, tenant: Arc<dyn TenantResolver>) -> Self {
        Self {
            repository,
            tenant,
            notifier: Arc::new(NoopTimeOffNotifier),
        }
    }

    pub fn with_notifier(mut self, notifier: Arc<dyn TimeOffNotifier>) -> Self {
        self.notifier = notifier;
        self
    }

    pub fn set_notifier(&mut self, notifier: Arc<dyn TimeOffNotifier>) {
        self.notifier = notifier;
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn list_time_off_requests(
        &self,
        business_id: i64,
    ) -> Result<Vec<TimeOffRequest>, TimeOffError> {
        self.repository.list_time_off_requests(business_id).await
    }

    pub async fn list_time_off_requests_for_user(
        &self,
        business_id: i64,
        user_id: i64,
    ) -> Result<Vec<TimeOffRequest>, TimeOffError> {
        self.repository
            .list_time_off_requests_for_user(business_id, user_id)
            .await
    }

    pub async fn staff_belongs_to_user(
        &self,
        business_id: i64,
        user_id: i64,
        staff_id: i64,
    ) -> Result<bool, TimeOffError> {
        self.repository
            .staff_belongs_to_user(business_id, user_id, staff_id)
            .await
    }

    pub async fn submit_time_off_request(&self, input: TimeOffInput) -> Result<i64, TimeOffError> {
        let id = self.repository.create_time_off_request(&input).await?;
        self.ask_approvers(input.business_id, input.owner_id, id)
            .await;
        Ok(id)
    }

    async fn ask_approvers(&self, business_id: i64, filed_by: i64, request_id: i64) {
        let Ok(reference) = self
            .repository
            .time_off_notice_ref(business_id, request_id)
            .await
        else {
            return;
        };
        let Ok(approvers) = self.notifier.approvers(business_id).await else {
            return;
        };
        let recipients: Vec<i64> = approvers
            .into_iter()
            .filter(|id| *id > 0 && *id != reference.staff_user_id && *id != filed_by)
            .collect();
        if recipients.is_empty() {
            return;
        }
        let actor = if reference.staff_user_id > 0 {
            reference.staff_user_id
        } else {
            filed_by
        };
        let notice = TimeOffNotice {
            business_id,
            event: TIME_OFF_REQUESTED.to_string(),
            request_id: reference.id,
            actor_id: actor,
            request_type: type_label(&reference.request_type),
            start_date: reference.start_date,
            end_date: reference.end_date,
            reason: reference.reason.trim().to_string(),
            needs_action: true,
            recipients,
        };
        let _ = self.notifier.notify(&notice).await;
    }

    pub async fn approve_time_off_request(
        &self,
        business_id: i64,
        input: TimeOffApprovalInput,
    ) -> Result<(), TimeOffError> {
        self.repository
            .approve_time_off_request(business_id, &input)
            .await?;
        self.announce_decision(business_id, &input).await;
        Ok(())
    }

    async fn announce_decision(&self, business_id: i64, input: &TimeOffApprovalInput) {
        let _ = self.notifier.resolve(business_id, input.id).await;
        let Ok(reference) = self
            .repository
            .time_off_notice_ref(business_id, input.id)
            .await
        else {
            return;
        };
        if reference.staff_user_id <= 0 || reference.staff_user_id == input.approved_by {
            return;
        }
        let (event, reason) = if input.status == "rejected" {
            (TIME_OFF_REJECTED, input.notes.trim().to_string())
        } else {
            (TIME_OFF_APPROVED, String::new())
        };
        let notice = TimeOffNotice {
            business_id,
            event: event.to_string(),
            request_id: reference.id,
            actor_id: input.approved_by,
            request_type: type_label(&reference.request_type),
            start_date: reference.start_date,
            end_date: reference.end_date,
            reason,
            needs_action: false,
            recipients: vec![reference.staff_user_id],
        };
        let _ = self.notifier.notify(&notice).await;
    }
}
