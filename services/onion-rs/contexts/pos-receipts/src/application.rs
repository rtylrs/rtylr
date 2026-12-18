use onion_platform::tenant::TenantResolver;
use std::sync::Arc;

use async_trait::async_trait;

use crate::domain::{Receipt, ReceiptError};

#[async_trait]
pub trait ReceiptRepository: Send + Sync {
    async fn list(
        &self,
        business_id: i64,
        date_from: &str,
        date_to: &str,
    ) -> Result<Vec<Receipt>, String>;
    async fn get(&self, business_id: i64, id: i64) -> Result<Option<Receipt>, String>;
}

#[derive(Debug, Clone)]
pub struct ReceiptEmail {
    pub to: String,
    pub subject: String,
    pub html: String,
    pub text: String,
}

/// Outbound receipt email port. The default implementation mirrors the
/// backend's best-effort delivery without making the HTTP response depend on
/// an external email provider.
#[async_trait]
pub trait ReceiptEmailSender: Send + Sync {
    async fn send_receipt_email(&self, email: ReceiptEmail) -> Result<(), String>;
}

pub struct ReceiptsService {
    repository: Arc<dyn ReceiptRepository>,
    tenant: Arc<dyn TenantResolver>,
    email_sender: Option<Arc<dyn ReceiptEmailSender>>,
}

impl ReceiptsService {
    pub fn new(repository: Arc<dyn ReceiptRepository>, tenant: Arc<dyn TenantResolver>) -> Self {
        Self {
            repository,
            tenant,
            email_sender: None,
        }
    }

    pub fn with_email_sender(mut self, email_sender: Arc<dyn ReceiptEmailSender>) -> Self {
        self.email_sender = Some(email_sender);
        self
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn list(
        &self,
        business_id: i64,
        date_from: &str,
        date_to: &str,
    ) -> Result<Vec<Receipt>, String> {
        self.repository.list(business_id, date_from, date_to).await
    }

    pub async fn get(&self, business_id: i64, id: i64) -> Result<Option<Receipt>, String> {
        self.repository.get(business_id, id).await
    }

    pub async fn email_receipt(
        &self,
        business_id: i64,
        id: i64,
        to_email: &str,
    ) -> Result<(), ReceiptError> {
        let receipt = match self.repository.get(business_id, id).await {
            Ok(Some(receipt)) => receipt,
            Ok(None) => return Err(ReceiptError::NotFound),
            Err(error) => return Err(ReceiptError::Other(error)),
        };
        let subject = format!("Your receipt for order {}", receipt.order_number);
        let paid_at = receipt
            .paid_at_or_zero()
            .format("%Y-%m-%d %H:%M")
            .to_string();
        let html = format!(
            "<p>Hello {},</p><p>Thank you for your order <strong>{}</strong>.</p>\
             <p>Total: <strong>{:.2}</strong></p>\
             <p>Paid on {} via {}.</p>",
            receipt.customer_name,
            receipt.order_number,
            receipt.total,
            paid_at,
            receipt.payment_method
        );
        let text = format!(
            "Receipt for order {}\nTotal: {:.2}\nPaid on {} via {}\n",
            receipt.order_number, receipt.total, paid_at, receipt.payment_method
        );
        self.email_sender
            .as_ref()
            .ok_or_else(|| ReceiptError::Other("receipt email sender is not configured".into()))?
            .send_receipt_email(ReceiptEmail {
                to: to_email.to_string(),
                subject,
                html,
                text,
            })
            .await
            .map_err(ReceiptError::Other)
    }
}
