use std::sync::Arc;

use async_trait::async_trait;

use crate::domain::{CreateReminderError, Reminder, ReminderInput};

#[async_trait]
pub trait ReminderRepository: Send + Sync {
    async fn list(&self, business_id: i64) -> Result<Vec<Reminder>, String>;
    async fn appointment_exists(
        &self,
        business_id: i64,
        appointment_id: i64,
    ) -> Result<bool, String>;
    async fn create(&self, business_id: i64, input: &ReminderInput) -> Result<i64, String>;
}

#[async_trait]
pub trait BookingRemindersTenantResolver: Send + Sync {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String>;
}

pub struct BookingRemindersService {
    repository: Arc<dyn ReminderRepository>,
    tenant: Arc<dyn BookingRemindersTenantResolver>,
}

impl BookingRemindersService {
    pub fn new(
        repository: Arc<dyn ReminderRepository>,
        tenant: Arc<dyn BookingRemindersTenantResolver>,
    ) -> Self {
        Self { repository, tenant }
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn list(&self, business_id: i64) -> Result<Vec<Reminder>, String> {
        self.repository.list(business_id).await
    }

    pub async fn create(
        &self,
        business_id: i64,
        input: &ReminderInput,
    ) -> Result<i64, CreateReminderError> {
        let exists = self
            .repository
            .appointment_exists(business_id, input.appointment_id)
            .await
            .map_err(|_| CreateReminderError::Invalid)?;
        if !exists {
            return Err(CreateReminderError::AppointmentNotFound);
        }
        self.repository
            .create(business_id, input)
            .await
            .map_err(|_| CreateReminderError::Invalid)
    }
}
