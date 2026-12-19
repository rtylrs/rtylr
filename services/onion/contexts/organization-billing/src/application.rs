use std::sync::Arc;

use async_trait::async_trait;

use crate::domain::{BillingSummary, Invoice};

#[async_trait]
pub trait BillingRepository: Send + Sync {
    async fn get_summary(&self, business_id: i64) -> Result<BillingSummary, String>;
    async fn list_invoices(&self, business_id: i64) -> Result<Vec<Invoice>, String>;
}

pub struct BillingService {
    repository: Arc<dyn BillingRepository>,
}

impl BillingService {
    pub fn new(repository: Arc<dyn BillingRepository>) -> Self {
        Self { repository }
    }

    pub async fn get_summary(&self, business_id: i64) -> Result<BillingSummary, String> {
        self.repository.get_summary(business_id).await
    }

    pub async fn list_invoices(&self, business_id: i64) -> Result<Vec<Invoice>, String> {
        self.repository.list_invoices(business_id).await
    }
}
