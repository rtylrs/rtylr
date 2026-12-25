use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use async_trait::async_trait;
use onion_hub_currency::application::CurrencyService;
use onion_hub_currency::infrastructure::SqlxCurrencyRepository;
use onion_organization_currency::infrastructure::SqlxRefreshStore;
use onion_organization_currency::{CurrencyError, RateSource, Refresher};
use onion_platform::tenant::TenantResolver;
use sqlx::MySqlPool;

struct Source {
    up: bool,
    calls: Arc<AtomicUsize>,
}

#[async_trait]
impl RateSource for Source {
    async fn latest(&self, base: &str) -> Result<HashMap<String, String>, CurrencyError> {
        assert_eq!(base, "USD");
        self.calls.fetch_add(1, Ordering::Relaxed);
        if !self.up {
            return Err(CurrencyError::Other("source down".to_string()));
        }
        Ok([("LBP".to_string(), "89500".to_string())].into())
    }
}

struct Tenant;

#[async_trait]
impl TenantResolver for Tenant {
    async fn resolve_business_id(&self, business_id: i64, _user_id: i64) -> Result<i64, String> {
        Ok(business_id)
    }
}

fn refresher(pool: &MySqlPool, up: bool, calls: Arc<AtomicUsize>) -> Refresher {
    Refresher::new(
        Arc::new(SqlxRefreshStore::new(pool.clone())),
        Arc::new(Source { up, calls }),
    )
}

/// Adds LBP to a USD business and returns the rate it then shows, before and
/// after the next daily refresh. The refresh walks every business, so this runs
/// in a database of its own.
async fn add_lbp(up: bool) -> [(String, &'static str); 2] {
    let admin = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    let id: u64 = sqlx::query_scalar("SELECT UUID_SHORT()")
        .fetch_one(&admin)
        .await
        .unwrap();
    let schema = format!("add_currency_test_{id}");
    execute(&admin, &format!("CREATE DATABASE {schema}")).await;
    for table in [
        "businesses",
        "business_currencies",
        "business_exchange_rates",
        "business_exchange_rate_changes",
    ] {
        execute(
            &admin,
            &format!("CREATE TABLE {schema}.{table} LIKE {table}"),
        )
        .await;
    }
    let options = admin.connect_options().as_ref().clone().database(&schema);
    let pool = MySqlPool::connect_with(options).await.unwrap();
    execute(
        &pool,
        "INSERT INTO businesses (id, name, owner_id, currency) VALUES (1, 'Cafe', 1, 'USD')",
    )
    .await;
    let calls = Arc::new(AtomicUsize::new(0));
    let service = CurrencyService::new(
        Arc::new(SqlxCurrencyRepository::new(pool.clone())),
        Arc::new(Tenant),
        refresher(&pool, up, calls.clone()),
    );

    let added = service.add(1, 1, "LBP").await.unwrap();
    assert_eq!(added.code, "LBP");
    let shown = shown_rate(&service).await;
    refresher(&pool, true, Arc::default()).run().await.unwrap();
    let after_refresh = shown_rate(&service).await;
    // The currency has its rate now, so adding it again asks for nothing.
    service.add(1, 1, "LBP").await.unwrap();
    assert_eq!(calls.load(Ordering::Relaxed), 1);

    execute(&admin, &format!("DROP DATABASE {schema}")).await;
    [shown, after_refresh]
}

async fn execute(pool: &MySqlPool, sql: &str) {
    sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
        .execute(pool)
        .await
        .unwrap();
}

async fn shown_rate(service: &CurrencyService) -> (String, &'static str) {
    let (_, rates) = service.rates(1).await.unwrap();
    assert_eq!(rates.len(), 1);
    let (rate, source, _) = rates[0].in_use();
    (rate.to_string(), source)
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn an_added_currency_shows_its_automatic_rate_at_once() {
    let auto = ("89500".to_string(), "auto");
    assert_eq!(add_lbp(true).await, [auto.clone(), auto]);
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn a_currency_added_while_the_source_is_down_gets_its_rate_later() {
    assert_eq!(
        add_lbp(false).await,
        [(String::new(), "none"), ("89500".to_string(), "auto")]
    );
}
