use std::sync::Arc;

use async_trait::async_trait;

use crate::domain::{Message, MessageInput, Ticket, TicketError, TicketInput, TicketUpdateInput};

#[async_trait]
pub trait TicketRepository: Send + Sync {
    async fn list(
        &self,
        business_id: i64,
        status: &str,
        page: i32,
        page_size: i32,
    ) -> Result<(Vec<Ticket>, i64), TicketError>;
    async fn get_by_id(&self, business_id: i64, id: i64) -> Result<Ticket, TicketError>;
    async fn create(&self, input: &TicketInput) -> Result<i64, TicketError>;
    async fn update(&self, input: &TicketUpdateInput) -> Result<(), TicketError>;
    async fn list_messages(
        &self,
        business_id: i64,
        ticket_id: i64,
    ) -> Result<Vec<Message>, TicketError>;
    async fn create_message(&self, input: &MessageInput) -> Result<i64, TicketError>;
}

pub struct SupportTicketsService {
    repository: Arc<dyn TicketRepository>,
}

impl SupportTicketsService {
    pub fn new(repository: Arc<dyn TicketRepository>) -> Self {
        Self { repository }
    }

    pub async fn list(
        &self,
        business_id: i64,
        status: &str,
        page: i32,
        page_size: i32,
    ) -> Result<(Vec<Ticket>, i64), TicketError> {
        self.repository
            .list(business_id, status, page, page_size)
            .await
    }

    pub async fn get_by_id(&self, business_id: i64, id: i64) -> Result<Ticket, TicketError> {
        self.repository.get_by_id(business_id, id).await
    }

    pub async fn create(&self, input: &TicketInput) -> Result<i64, TicketError> {
        self.repository.create(input).await
    }

    pub async fn update(&self, input: &TicketUpdateInput) -> Result<(), TicketError> {
        self.repository.update(input).await
    }

    pub async fn list_messages(
        &self,
        business_id: i64,
        ticket_id: i64,
    ) -> Result<Vec<Message>, TicketError> {
        self.repository.list_messages(business_id, ticket_id).await
    }

    pub async fn create_message(&self, input: &MessageInput) -> Result<i64, TicketError> {
        self.repository.create_message(input).await
    }
}
