pub mod application;
pub mod domain;
pub mod infrastructure;

pub use application::{RateSource, RefreshResult, RefreshStore, Refresher};
pub use domain::{AcceptedCurrency, CurrencyError};

use std::sync::Arc;

pub fn refresher(pool: &sqlx::MySqlPool) -> Refresher {
    let store = Arc::new(infrastructure::SqlxRefreshStore::new(pool.clone()));
    let source = Arc::new(infrastructure::OpenErApi::new());
    Refresher::new(store, source)
}

pub async fn run(pool: &sqlx::MySqlPool) -> Result<(), CurrencyError> {
    refresher(pool).run().await
}

/// Whether the daily run was missed, so a worker that starts can catch up.
pub async fn overdue(pool: &sqlx::MySqlPool) -> Result<bool, CurrencyError> {
    infrastructure::SqlxRefreshStore::new(pool.clone())
        .overdue()
        .await
}
