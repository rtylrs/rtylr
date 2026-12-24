use std::time::Duration;

use sqlx::mysql::{MySqlConnectOptions, MySqlPool, MySqlPoolOptions};
use sqlx::Connection;

use crate::config::{self, AppConfig};

/// Connections idle for less than this are handed out without a health check.
/// sqlx otherwise pings on every acquire, doubling the round trips of each query.
const PING_AFTER_IDLE: Duration = Duration::from_secs(5);

#[derive(Clone)]
pub struct Database {
    pool: MySqlPool,
}

impl Database {
    pub async fn connect(config: &AppConfig) -> Result<Self, String> {
        let settings = config::resolve_main_database_settings(config);
        let port = settings
            .port
            .parse::<u16>()
            .map_err(|_| format!("invalid database port {:?}", settings.port))?;
        let options = MySqlConnectOptions::new()
            .host(&settings.host)
            .port(port)
            .username(&settings.user)
            .password(&settings.password)
            .database(&settings.database)
            .charset("utf8mb4")
            .collation("utf8mb4_unicode_ci");

        let max_connections = if config.db_max_open_conns > 0 {
            config.db_max_open_conns
        } else {
            25
        };
        let min_connections = if config.db_max_idle_conns > 0 {
            config.db_max_idle_conns.min(max_connections)
        } else {
            10
        };

        let pool = MySqlPoolOptions::new()
            .max_connections(max_connections)
            .min_connections(min_connections)
            .acquire_timeout(Duration::from_secs(10))
            .idle_timeout(config.db_conn_max_idle_time)
            .max_lifetime(config.db_conn_max_lifetime)
            .test_before_acquire(false)
            .before_acquire(|conn, meta| {
                Box::pin(async move {
                    if meta.idle_for < PING_AFTER_IDLE {
                        return Ok(true);
                    }
                    Ok(conn.ping().await.is_ok())
                })
            })
            .connect_with(options)
            .await
            .map_err(|error| format!("failed to connect to main MySQL database: {error}"))?;

        Ok(Self { pool })
    }

    pub fn pool(&self) -> &MySqlPool {
        &self.pool
    }

    pub async fn ping(&self) -> bool {
        let ping = sqlx::query("SELECT 1").execute(&self.pool);
        matches!(
            tokio::time::timeout(Duration::from_secs(2), ping).await,
            Ok(Ok(_))
        )
    }
}

/// Starts a transaction that locks the rows it touches but not the gaps between them.
///
/// MySQL's default level also locks gaps, so two requests adding unrelated rows side by side can
/// deadlock. Here each statement sees everything committed before it, so lock the row the others
/// depend on (the order, the project) before reading them. A check that nothing exists yet needs
/// such a lock or a unique key.
pub async fn begin_read_committed(
    pool: &MySqlPool,
) -> sqlx::Result<sqlx::Transaction<'static, sqlx::MySql>> {
    pool.begin_with("SET TRANSACTION ISOLATION LEVEL READ COMMITTED; START TRANSACTION")
        .await
}

#[cfg(test)]
mod tests {
    #[tokio::test]
    #[ignore = "requires ONION_TEST_DATABASE_URL"]
    async fn read_committed_applies_to_one_transaction() {
        let pool = sqlx::mysql::MySqlPoolOptions::new()
            .max_connections(1)
            .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
            .await
            .unwrap();
        // The performance schema reports the level each open transaction really has.
        let level = "SELECT isolation_level FROM performance_schema.events_transactions_current t \
             JOIN performance_schema.threads h USING (thread_id) \
             WHERE h.processlist_id = CONNECTION_ID() AND t.state = 'ACTIVE'";
        let mut tx = super::begin_read_committed(&pool).await.unwrap();
        let used: String = sqlx::query_scalar(level).fetch_one(&mut *tx).await.unwrap();
        assert_eq!(used, "READ COMMITTED");
        tx.rollback().await.unwrap();
        let mut tx = pool.begin().await.unwrap();
        let used: String = sqlx::query_scalar(level).fetch_one(&mut *tx).await.unwrap();
        assert_eq!(used, "REPEATABLE READ");
    }
}
