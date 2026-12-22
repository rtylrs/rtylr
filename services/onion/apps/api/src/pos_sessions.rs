use onion_hub_currency::infrastructure::SqlxCurrencyRepository;
use onion_platform::tenant::TenantResolver;
use onion_pos_sessions::application::SessionsService;
use onion_pos_sessions::infrastructure::{
    SessionBaseCurrencyReader, SqlxSessionHistoryRecorder, SqlxSessionRepository,
};
use sqlx::MySqlPool;
use std::sync::Arc;

struct BusinessCurrency(Arc<SqlxCurrencyRepository>);

#[async_trait::async_trait]
impl SessionBaseCurrencyReader for BusinessCurrency {
    async fn base_currency(
        &self,
        connection: &mut sqlx::MySqlConnection,
        business_id: i64,
    ) -> Result<String, String> {
        self.0
            .base_currency_on(connection, business_id)
            .await
            .map_err(|error| error.to_string())
    }
}

pub fn service(
    pool: MySqlPool,
    tenant: Arc<dyn TenantResolver>,
    currencies: Arc<SqlxCurrencyRepository>,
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
