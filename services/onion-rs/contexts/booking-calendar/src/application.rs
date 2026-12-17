use std::sync::Arc;

use async_trait::async_trait;

use crate::domain::{CalendarAppointment, CalendarDay};

#[async_trait]
pub trait CalendarRepository: Send + Sync {
    async fn fetch_appointments(
        &self,
        business_id: i64,
        from: &str,
        to: &str,
    ) -> Result<Vec<CalendarAppointment>, String>;
}

#[async_trait]
pub trait BookingCalendarTenantResolver: Send + Sync {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String>;
}

pub struct BookingCalendarService {
    repository: Arc<dyn CalendarRepository>,
    tenant: Arc<dyn BookingCalendarTenantResolver>,
}

impl BookingCalendarService {
    pub fn new(
        repository: Arc<dyn CalendarRepository>,
        tenant: Arc<dyn BookingCalendarTenantResolver>,
    ) -> Self {
        Self { repository, tenant }
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn get_calendar(
        &self,
        business_id: i64,
        from: &str,
        to: &str,
    ) -> Result<Vec<CalendarDay>, String> {
        let appointments = self
            .repository
            .fetch_appointments(business_id, from, to)
            .await?;
        let mut days: Vec<CalendarDay> = Vec::new();
        for appointment in appointments {
            let date = if appointment.start_time.len() >= 10 {
                appointment.start_time[..10].to_string()
            } else {
                "unknown".to_string()
            };
            match days.iter_mut().find(|day| day.date == date) {
                Some(day) => day.appointments.push(appointment),
                None => days.push(CalendarDay {
                    date,
                    appointments: vec![appointment],
                }),
            }
        }
        Ok(days)
    }
}
