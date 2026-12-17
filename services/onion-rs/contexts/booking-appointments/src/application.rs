use std::sync::Arc;

use async_trait::async_trait;

use crate::domain::{Appointment, AppointmentError, AppointmentInput};

#[async_trait]
pub trait AppointmentRepository: Send + Sync {
    async fn list(&self, business_id: i64) -> Result<Vec<Appointment>, AppointmentError>;
    async fn list_today(&self, business_id: i64) -> Result<Vec<Appointment>, AppointmentError>;
    async fn get_by_id(&self, business_id: i64, id: i64) -> Result<Appointment, AppointmentError>;
    async fn create(
        &self,
        business_id: i64,
        input: &AppointmentInput,
    ) -> Result<i64, AppointmentError>;
    async fn update(
        &self,
        business_id: i64,
        id: i64,
        input: &AppointmentInput,
    ) -> Result<(), AppointmentError>;
    async fn delete(&self, business_id: i64, id: i64) -> Result<(), AppointmentError>;
}

#[async_trait]
pub trait BookingAppointmentsTenantResolver: Send + Sync {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String>;
}

pub struct BookingAppointmentsService {
    repository: Arc<dyn AppointmentRepository>,
    tenant: Arc<dyn BookingAppointmentsTenantResolver>,
}

impl BookingAppointmentsService {
    pub fn new(
        repository: Arc<dyn AppointmentRepository>,
        tenant: Arc<dyn BookingAppointmentsTenantResolver>,
    ) -> Self {
        Self { repository, tenant }
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn list(&self, business_id: i64) -> Result<Vec<Appointment>, AppointmentError> {
        self.repository.list(business_id).await
    }

    pub async fn list_today(&self, business_id: i64) -> Result<Vec<Appointment>, AppointmentError> {
        self.repository.list_today(business_id).await
    }

    pub async fn get_by_id(
        &self,
        business_id: i64,
        id: i64,
    ) -> Result<Appointment, AppointmentError> {
        self.repository.get_by_id(business_id, id).await
    }

    pub async fn create(
        &self,
        business_id: i64,
        input: &AppointmentInput,
    ) -> Result<i64, AppointmentError> {
        self.repository.create(business_id, input).await
    }

    pub async fn update(
        &self,
        business_id: i64,
        id: i64,
        input: &AppointmentInput,
    ) -> Result<(), AppointmentError> {
        self.repository.update(business_id, id, input).await
    }

    pub async fn delete(&self, business_id: i64, id: i64) -> Result<(), AppointmentError> {
        self.repository.delete(business_id, id).await
    }
}
