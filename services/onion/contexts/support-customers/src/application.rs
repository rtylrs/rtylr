use std::sync::Arc;

use async_trait::async_trait;

use crate::domain::{Customer, CustomerError};

#[async_trait]
pub trait CustomerRepository: Send + Sync {
    async fn list(
        &self,
        business_id: i64,
        page: i32,
        page_size: i32,
    ) -> Result<(Vec<Customer>, i64), CustomerError>;
    async fn get_by_id(&self, business_id: i64, id: i64) -> Result<Customer, CustomerError>;
}

pub struct SupportCustomersService {
    repository: Arc<dyn CustomerRepository>,
}

impl SupportCustomersService {
    pub fn new(repository: Arc<dyn CustomerRepository>) -> Self {
        Self { repository }
    }

    pub async fn list(
        &self,
        business_id: i64,
        page: i32,
        page_size: i32,
    ) -> Result<(Vec<Customer>, i64), CustomerError> {
        self.repository.list(business_id, page, page_size).await
    }

    pub async fn get_by_id(&self, business_id: i64, id: i64) -> Result<Customer, CustomerError> {
        self.repository.get_by_id(business_id, id).await
    }
}
