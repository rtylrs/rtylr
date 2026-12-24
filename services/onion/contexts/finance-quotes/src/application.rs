use onion_platform::tenant::TenantResolver;
use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;

use crate::domain::{Quote, QuoteError, QuoteInput};

#[async_trait]
pub trait QuoteRepository: Send + Sync {
    async fn list(
        &self,
        business_id: i64,
        limit: i32,
        offset: i32,
    ) -> Result<Vec<Quote>, QuoteError>;
    async fn get(&self, business_id: i64, id: i64) -> Result<Quote, QuoteError>;
    async fn create(&self, business_id: i64, input: &QuoteInput) -> Result<i64, QuoteError>;
    async fn update(&self, business_id: i64, id: i64, input: &QuoteInput)
        -> Result<(), QuoteError>;
    async fn update_status(
        &self,
        business_id: i64,
        id: i64,
        status: &str,
    ) -> Result<(), QuoteError>;
    async fn delete(&self, business_id: i64, id: i64) -> Result<(), QuoteError>;
    async fn convert_to_invoice(&self, business_id: i64, quote_id: i64) -> Result<i64, QuoteError>;
    async fn count_by_status(&self, business_id: i64) -> Result<HashMap<String, i64>, QuoteError>;
}

pub struct QuotesService {
    repository: Arc<dyn QuoteRepository>,
    tenant: Arc<dyn TenantResolver>,
}

impl QuotesService {
    pub fn new(repository: Arc<dyn QuoteRepository>, tenant: Arc<dyn TenantResolver>) -> Self {
        Self { repository, tenant }
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn list(
        &self,
        business_id: i64,
        page: i64,
        page_size: i64,
    ) -> Result<(Vec<Quote>, bool), QuoteError> {
        let (limit, offset) = paginate(page, page_size);
        let mut rows = self
            .repository
            .list(business_id, (limit + 1) as i32, offset as i32)
            .await?;
        let has_more = rows.len() as i64 > limit;
        if has_more {
            rows.truncate(limit as usize);
        }
        Ok((rows, has_more))
    }

    pub async fn get_by_id(&self, business_id: i64, id: i64) -> Result<Quote, QuoteError> {
        self.repository.get(business_id, id).await
    }

    pub async fn create(&self, business_id: i64, input: &QuoteInput) -> Result<i64, QuoteError> {
        self.repository.create(business_id, input).await
    }

    pub async fn update(
        &self,
        business_id: i64,
        id: i64,
        input: &QuoteInput,
    ) -> Result<(), QuoteError> {
        self.repository.update(business_id, id, input).await
    }

    pub async fn update_status(
        &self,
        business_id: i64,
        id: i64,
        status: &str,
    ) -> Result<(), QuoteError> {
        self.repository.update_status(business_id, id, status).await
    }

    pub async fn delete(&self, business_id: i64, id: i64) -> Result<(), QuoteError> {
        self.repository.delete(business_id, id).await
    }

    pub async fn convert_to_invoice(
        &self,
        business_id: i64,
        quote_id: i64,
    ) -> Result<i64, QuoteError> {
        self.repository
            .convert_to_invoice(business_id, quote_id)
            .await
    }

    pub async fn count_by_status(
        &self,
        business_id: i64,
    ) -> Result<HashMap<String, i64>, QuoteError> {
        self.repository.count_by_status(business_id).await
    }
}

fn paginate(page: i64, page_size: i64) -> (i64, i64) {
    let mut page = page;
    let mut page_size = page_size;
    if page < 1 {
        page = 1;
    }
    if page_size < 1 {
        page_size = 50;
    }
    if page_size > 500 {
        page_size = 500;
    }
    let offset = if page > 1 {
        (page - 1).wrapping_mul(page_size)
    } else {
        0
    };
    (page_size, offset)
}
