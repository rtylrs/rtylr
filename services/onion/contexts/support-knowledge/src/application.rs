use std::sync::Arc;

use async_trait::async_trait;

use crate::domain::{Article, ArticleError, ArticleInput};

#[async_trait]
pub trait ArticleRepository: Send + Sync {
    async fn list(
        &self,
        business_id: i64,
        page: i32,
        page_size: i32,
    ) -> Result<(Vec<Article>, i64), ArticleError>;
    async fn create(&self, input: &ArticleInput) -> Result<i64, ArticleError>;
    async fn update(
        &self,
        business_id: i64,
        id: i64,
        input: &ArticleInput,
    ) -> Result<(), ArticleError>;
    async fn delete(&self, business_id: i64, id: i64) -> Result<(), ArticleError>;
}

pub struct SupportKnowledgeService {
    repository: Arc<dyn ArticleRepository>,
}

impl SupportKnowledgeService {
    pub fn new(repository: Arc<dyn ArticleRepository>) -> Self {
        Self { repository }
    }

    pub async fn list(
        &self,
        business_id: i64,
        page: i32,
        page_size: i32,
    ) -> Result<(Vec<Article>, i64), ArticleError> {
        self.repository.list(business_id, page, page_size).await
    }

    pub async fn create(&self, input: &ArticleInput) -> Result<i64, ArticleError> {
        self.repository.create(input).await
    }

    pub async fn update(
        &self,
        business_id: i64,
        id: i64,
        input: &ArticleInput,
    ) -> Result<(), ArticleError> {
        self.repository.update(business_id, id, input).await
    }

    pub async fn delete(&self, business_id: i64, id: i64) -> Result<(), ArticleError> {
        self.repository.delete(business_id, id).await
    }
}
