use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use onion_organization_currency::infrastructure::SqlxRefreshStore;
use onion_organization_currency::{CurrencyError, RateSource, RefreshResult, Refresher};
use sqlx::{ConnectOptions, MySqlPool};

struct UsdRates;

#[async_trait]
impl RateSource for UsdRates {
    async fn latest(&self, base: &str) -> Result<HashMap<String, String>, CurrencyError> {
        assert_eq!(base, "USD");
        Ok([("USD", "1"), ("LBP", "89500"), ("EUR", "0.934632")]
            .map(|(code, rate)| (code.to_string(), rate.to_string()))
            .into())
    }
}

/// The refresh walks every business, so each test gets a database of its own.
struct Fixture {
    admin: MySqlPool,
    schema: String,
    pool: MySqlPool,
}

impl Fixture {
    async fn new() -> Self {
        let admin = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
            .await
            .unwrap();
        let id: u64 = sqlx::query_scalar("SELECT UUID_SHORT()")
            .fetch_one(&admin)
            .await
            .unwrap();
        let schema = format!("currency_test_{id}");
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
        let pool = MySqlPool::connect_with(options.disable_statement_logging())
            .await
            .unwrap();
        execute(
            &pool,
            "INSERT INTO businesses (id, name, owner_id, currency) VALUES
               (1, 'Accepts more', 1, 'USD'), (2, 'Base only', 1, 'USD');
             INSERT INTO business_currencies (business_id, code, minor_units, position) VALUES
               (1, 'LBP', 2, 1), (1, 'EUR', 2, 2)",
        )
        .await;
        Self {
            admin,
            schema,
            pool,
        }
    }

    fn refresher(&self) -> Refresher {
        Refresher::new(
            Arc::new(SqlxRefreshStore::new(self.pool.clone())),
            Arc::new(UsdRates),
        )
    }

    async fn rates(&self) -> Vec<(i64, String, Option<String>, bool)> {
        sqlx::query_as(
            "SELECT business_id, CAST(code AS CHAR), CAST(auto_rate AS CHAR), \
                    auto_rate_at > UTC_TIMESTAMP() - INTERVAL 1 MINUTE \
             FROM business_exchange_rates ORDER BY business_id, code",
        )
        .fetch_all(&self.pool)
        .await
        .unwrap()
    }

    async fn changes(&self) -> Vec<(i64, String, Option<String>, String, String)> {
        sqlx::query_as(
            "SELECT business_id, CAST(code AS CHAR), CAST(previous_rate AS CHAR), \
                    CAST(rate AS CHAR), CAST(source AS CHAR) \
             FROM business_exchange_rate_changes ORDER BY business_id, code, id",
        )
        .fetch_all(&self.pool)
        .await
        .unwrap()
    }

    async fn drop(self) {
        execute(&self.admin, &format!("DROP DATABASE {}", self.schema)).await;
    }
}

async fn execute(pool: &MySqlPool, sql: &str) {
    sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
        .execute(pool)
        .await
        .unwrap();
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn a_run_stores_and_logs_the_rate_of_every_accepted_currency() {
    let fixture = Fixture::new().await;
    let refresher = fixture.refresher();
    refresher.run().await.unwrap();
    // Unchanged rates are stamped again but logged once.
    refresher.run().await.unwrap();

    let eur = "0.9346320000".to_string();
    let lbp = "89500.0000000000".to_string();
    assert_eq!(
        fixture.rates().await,
        [
            (1, "EUR".into(), Some(eur.clone()), true),
            (1, "LBP".into(), Some(lbp.clone()), true),
        ]
    );
    assert_eq!(
        fixture.changes().await,
        [
            (1, "EUR".into(), None, eur, "auto".into()),
            (1, "LBP".into(), None, lbp, "auto".into()),
        ]
    );
    fixture.drop().await;
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn a_run_is_overdue_until_every_accepted_currency_has_a_rate_from_the_last_day() {
    let fixture = Fixture::new().await;
    let overdue = || onion_organization_currency::overdue(&fixture.pool);
    assert!(overdue().await.unwrap());
    fixture.refresher().run().await.unwrap();
    assert!(!overdue().await.unwrap());

    // A business's own base currency never gets a rate, so it must not count.
    execute(
        &fixture.pool,
        "INSERT INTO business_currencies (business_id, code, minor_units, position)
         VALUES (2, 'USD', 2, 1)",
    )
    .await;
    assert!(!overdue().await.unwrap());

    execute(
        &fixture.pool,
        "UPDATE business_exchange_rates SET auto_rate_at = UTC_TIMESTAMP() - INTERVAL 25 HOUR
         WHERE code = 'LBP'",
    )
    .await;
    assert!(overdue().await.unwrap());

    // Closed businesses are neither refreshed nor waited for.
    execute(&fixture.pool, "UPDATE businesses SET is_active = FALSE").await;
    assert!(!overdue().await.unwrap());
    assert_eq!(
        fixture.refresher().refresh().await,
        RefreshResult::default()
    );
    fixture.drop().await;
}
