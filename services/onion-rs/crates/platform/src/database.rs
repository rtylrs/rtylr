use std::time::Duration;

use sqlx::mysql::{MySqlConnectOptions, MySqlPool, MySqlPoolOptions};

use crate::config::{self, AppConfig};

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
