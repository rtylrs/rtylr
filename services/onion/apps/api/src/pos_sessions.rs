use onion_hub_currency::application::Store;
use onion_platform::tenant::TenantResolver;
use onion_pos_sessions::application::{SessionBaseCurrencyReader, SessionsService};
use onion_pos_sessions::infrastructure::{SqlxSessionHistoryRecorder, SqlxSessionRepository};
use sqlx::MySqlPool;
use std::sync::Arc;

struct BusinessCurrency(Arc<dyn Store>);

#[async_trait::async_trait]
impl SessionBaseCurrencyReader for BusinessCurrency {
    async fn base_currency(&self, business_id: i64) -> Result<String, String> {
        self.0
            .base_currency(business_id)
            .await
            .map_err(|error| error.to_string())
    }
}

pub fn service(
    pool: MySqlPool,
    tenant: Arc<dyn TenantResolver>,
    currencies: Arc<dyn Store>,
) -> SessionsService {
    SessionsService::new(
        Arc::new(SqlxSessionRepository::new_with_base_currency(
            pool.clone(),
            Arc::new(BusinessCurrency(currencies)),
        )),
        tenant,
    )
    .with_history(Arc::new(SqlxSessionHistoryRecorder::new(pool)))
}

#[cfg(test)]
mod tests;
