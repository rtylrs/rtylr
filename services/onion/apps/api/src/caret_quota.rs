use std::sync::Arc;

use onion_aiquota::application::{QuotaService, RESERVATION_ESTIMATE_TOKENS};
use onion_caret::chat::{AiQuota, Reservation};

pub struct CaretQuota(pub Arc<QuotaService>);

#[async_trait::async_trait]
impl AiQuota for CaretQuota {
    async fn reserve(&self, business_id: i64, user_id: i64) -> Result<Reservation, String> {
        let (allowed, status) = self.0.reserve(business_id, user_id).await?;
        Ok(if allowed {
            Reservation::Allowed {
                reserved: RESERVATION_ESTIMATE_TOKENS,
            }
        } else {
            Reservation::Exceeded {
                plan: status.plan_slug,
                allowance: status.allowance_tokens,
                used: status.used_tokens,
                remaining: status.remaining_tokens,
            }
        })
    }

    async fn reconcile(&self, business_id: i64, user_id: i64, actual: i64, reserved: i64) {
        self.0
            .reconcile(business_id, user_id, actual, reserved)
            .await;
    }
}
