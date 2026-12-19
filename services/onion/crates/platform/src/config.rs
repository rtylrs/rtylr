use std::env;
use std::fs;
use std::sync::OnceLock;
use std::time::Duration;

pub const APP_ENV_ENV_VAR: &str = "APP_ENV";
pub const DEFAULT_JWT_DURATION: Duration = Duration::from_secs(24 * 60 * 60);
pub const AUTH_APP_URL: &str = "https://sso.rtylr.com";
pub const HUB_APP_URL: &str = "https://portal.rtylr.com";
pub const ERP_APP_URL: &str = "https://erp.rtylr.com";
pub const HR_APP_URL: &str = "https://hr.rtylr.com";
pub const CRM_APP_URL: &str = "https://crm.rtylr.com";
pub const FINANCE_APP_URL: &str = "https://finance.rtylr.com";
pub const FLOW_APP_URL: &str = "https://portal.rtylr.com/flow";
pub const INSIGHTS_APP_URL: &str = "https://portal.rtylr.com/insights";
pub const DEFAULT_API_URL: &str = "https://api.voxire.com";
pub const LANDING_URL: &str = "https://rtylr.com";
pub const AITOKENS_PER_CREDIT: i64 = 1000;
pub const DEFAULT_DB_HOST: &str = "localhost";
pub const DEFAULT_DB_PORT: &str = "3306";
pub const DEFAULT_DB_NAME: &str = "onion_dev";
pub const DEFAULT_DB_USER: &str = "onion_user";
pub const DEFAULT_DB_PASSWORD: &str = "onion_password";

#[derive(Debug, Clone)]
pub struct AppConfig {
    pub run_mode: String,
    pub database_url: String,
    pub logging_database_url: String,
    pub db_host: String,
    pub db_port: String,
    pub db_user: String,
    pub db_pass: String,
    pub db_name: String,
    pub db_max_open_conns: u32,
    pub db_max_idle_conns: u32,
    pub db_conn_max_lifetime: Duration,
    pub db_conn_max_idle_time: Duration,
    pub jwt_secret: String,
    pub jwt_duration: Duration,
    pub resend_key: String,
    pub app_env: String,
    pub app_release: String,
    pub port: String,
    pub hostname: String,
    pub auth_app_url: String,
    pub internal_token: String,
    pub metrics_user: String,
    pub metrics_pass: String,
    pub trino_enabled: bool,
    pub trino_host: String,
    pub trino_user: String,
    pub trino_catalog: String,
    pub trino_schema: String,
    pub trino_tls: bool,
}

static GLOBAL_CONFIG: OnceLock<AppConfig> = OnceLock::new();

pub fn init(config: AppConfig) {
    let _ = GLOBAL_CONFIG.set(config);
}

pub fn global() -> Option<&'static AppConfig> {
    GLOBAL_CONFIG.get()
}

pub fn env_or_default(key: &str, fallback: &str) -> String {
    match env::var(key) {
        Ok(value) if !value.is_empty() => value,
        _ => fallback.to_string(),
    }
}

pub fn env_trimmed(key: &str) -> String {
    env::var(key).unwrap_or_default().trim().to_string()
}

/// Mirrors config.LoadDotEnv: missing files are ignored, existing non-empty
/// environment variables win, and surrounding quotes are stripped.
pub fn load_dotenv() {
    let Ok(contents) = fs::read_to_string(".env") else {
        return;
    };
    for raw_line in contents.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((raw_key, raw_value)) = line.split_once('=') else {
            continue;
        };
        let key = raw_key.trim();
        let value = raw_value
            .trim()
            .trim_matches(|character| character == '"' || character == '\'');
        if key.is_empty() {
            continue;
        }
        if let Ok(existing) = env::var(key) {
            if !existing.is_empty() {
                continue;
            }
        }
        env::set_var(key, value);
    }
}

pub fn normalize_app_env(raw: &str) -> String {
    raw.trim().to_lowercase()
}

pub fn current_app_env() -> String {
    if let Some(config) = GLOBAL_CONFIG.get() {
        if !config.app_env.trim().is_empty() {
            return normalize_app_env(&config.app_env);
        }
    }
    normalize_app_env(&env::var(APP_ENV_ENV_VAR).unwrap_or_default())
}

pub fn is_non_production() -> bool {
    matches!(
        current_app_env().as_str(),
        "dev" | "development" | "local" | "test"
    )
}

pub fn is_production() -> bool {
    !is_non_production()
}

pub fn listen_port(fallback: &str) -> String {
    let port = env_trimmed("PORT");
    if port.is_empty() {
        fallback.to_string()
    } else {
        port
    }
}

pub fn parse_duration(raw: &str) -> Result<Duration, String> {
    let input = raw;
    if input.is_empty() {
        return Err("time: invalid duration \"\"".to_string());
    }
    let (negative, mut rest) = if let Some(stripped) = input.strip_prefix('-') {
        (true, stripped)
    } else if let Some(stripped) = input.strip_prefix('+') {
        (false, stripped)
    } else {
        (false, input)
    };
    if rest.is_empty() {
        return Err(format!("time: invalid duration \"{input}\""));
    }
    let mut total_nanos: f64 = 0.0;
    let mut any = false;
    while !rest.is_empty() {
        let digits_end = rest
            .find(|character: char| !(character.is_ascii_digit() || character == '.'))
            .unwrap_or(rest.len());
        if digits_end == 0 {
            return Err(format!("time: invalid duration \"{input}\""));
        }
        let number_part = &rest[..digits_end];
        if number_part.matches('.').count() > 1 {
            return Err(format!("time: invalid duration \"{input}\""));
        }
        let value: f64 = number_part
            .parse()
            .map_err(|_| format!("time: invalid duration \"{input}\""))?;
        rest = &rest[digits_end..];
        let unit_end = rest
            .find(|character: char| character.is_ascii_digit() || character == '.')
            .unwrap_or(rest.len());
        let unit = &rest[..unit_end];
        rest = &rest[unit_end..];
        let multiplier = match unit {
            "ns" => 1.0,
            "us" | "µs" | "μs" => 1_000.0,
            "ms" => 1_000_000.0,
            "s" => 1_000_000_000.0,
            "m" => 60.0 * 1_000_000_000.0,
            "h" => 3600.0 * 1_000_000_000.0,
            _ => {
                return Err(format!(
                    "time: unknown unit \"{unit}\" in duration \"{input}\""
                ))
            }
        };
        total_nanos += value * multiplier;
        any = true;
    }
    if !any || !total_nanos.is_finite() {
        return Err(format!("time: invalid duration \"{input}\""));
    }
    if negative {
        return Err("duration must not be negative".to_string());
    }
    if total_nanos == 0.0 {
        return Ok(Duration::ZERO);
    }
    if total_nanos > u64::MAX as f64 {
        return Err(format!("time: invalid duration \"{input}\""));
    }
    Ok(Duration::from_nanos(total_nanos.round() as u64))
}

fn parse_optional_u32(key: &str) -> Option<u32> {
    env::var(key)
        .ok()
        .and_then(|raw| raw.parse::<u32>().ok())
        .filter(|value| *value > 0)
}

fn parse_optional_duration(key: &str) -> Option<Duration> {
    let raw = env::var(key).ok()?;
    if raw.is_empty() {
        return None;
    }
    parse_duration(&raw).ok().filter(|value| !value.is_zero())
}

pub fn load_and_validate() -> Result<AppConfig, String> {
    let jwt_duration = match env::var("JWT_DURATION") {
        Ok(raw) if !raw.is_empty() => {
            let parsed = parse_duration(&raw)
                .map_err(|error| format!("invalid JWT_DURATION {raw:?}: {error}"))?;
            if parsed.is_zero() {
                return Err(format!(
                    "JWT_DURATION must be greater than zero, got {raw:?}"
                ));
            }
            parsed
        }
        _ => DEFAULT_JWT_DURATION,
    };

    let app_env = env::var(APP_ENV_ENV_VAR).unwrap_or_default();
    let auth_app_url = match (env_trimmed("AUTH_URL"), env_trimmed("AUTH_APP_URL")) {
        (url, _) if !url.is_empty() => url,
        (_, url) if !url.is_empty() => url,
        _ => AUTH_APP_URL.to_string(),
    };

    let config = AppConfig {
        run_mode: env_or_default("RUN_MODE", "api"),
        database_url: env::var("DATABASE_URL").unwrap_or_default(),
        logging_database_url: env::var("LOGGING_DATABASE_URL").unwrap_or_default(),
        db_host: env::var("DB_HOST").unwrap_or_default(),
        db_port: env::var("DB_PORT").unwrap_or_default(),
        db_user: env::var("DB_USER").unwrap_or_default(),
        db_pass: env::var("DB_PASSWORD").unwrap_or_default(),
        db_name: env::var("DB_NAME").unwrap_or_default(),
        db_max_open_conns: parse_optional_u32("DB_MAX_OPEN_CONNS").unwrap_or(0),
        db_max_idle_conns: parse_optional_u32("DB_MAX_IDLE_CONNS").unwrap_or(0),
        db_conn_max_lifetime: parse_optional_duration("DB_CONN_MAX_LIFETIME")
            .unwrap_or(Duration::from_secs(30 * 60)),
        db_conn_max_idle_time: parse_optional_duration("DB_CONN_MAX_IDLE_TIME")
            .unwrap_or(Duration::from_secs(10 * 60)),
        jwt_secret: env::var("JWT_SECRET").unwrap_or_default(),
        jwt_duration,
        resend_key: env::var("RESEND_API_KEY").unwrap_or_default(),
        app_env,
        app_release: env::var("APP_RELEASE").unwrap_or_default(),
        port: env::var("PORT").unwrap_or_default(),
        hostname: env::var("HOSTNAME").unwrap_or_default(),
        auth_app_url,
        internal_token: env::var("INTERNAL_TOKEN").unwrap_or_default(),
        metrics_user: env::var("METRICS_USER").unwrap_or_default(),
        metrics_pass: env::var("METRICS_PASS").unwrap_or_default(),
        trino_enabled: env_trimmed("TRINO_ENABLED").eq_ignore_ascii_case("true"),
        trino_host: env_trimmed("TRINO_HOST"),
        trino_user: env_trimmed("TRINO_USER"),
        trino_catalog: env_trimmed("TRINO_CATALOG"),
        trino_schema: env_trimmed("TRINO_SCHEMA"),
        trino_tls: env_trimmed("TRINO_TLS").eq_ignore_ascii_case("true"),
    };

    let mut missing = Vec::new();
    if config.database_url.is_empty()
        && (config.db_host.is_empty() || config.db_name.is_empty() || config.db_user.is_empty())
    {
        missing.push("DATABASE_URL (or DB_HOST, DB_NAME, DB_USER)");
    }
    if config.jwt_secret.is_empty() {
        missing.push("JWT_SECRET");
    }
    if !missing.is_empty() {
        return Err(format!(
            "missing critical environment variable(s): {}",
            missing.join(", ")
        ));
    }

    init(config.clone());
    Ok(config)
}

pub fn resolve_main_database_settings(config: &AppConfig) -> DatabaseSettings {
    if !config.database_url.is_empty() {
        return parse_mysql_dsn(&config.database_url).unwrap_or_else(|| DatabaseSettings {
            host: config.db_host.clone(),
            port: config.db_port.clone(),
            user: config.db_user.clone(),
            password: config.db_pass.clone(),
            database: config.db_name.clone(),
        });
    }
    DatabaseSettings {
        host: if config.db_host.is_empty() {
            DEFAULT_DB_HOST.to_string()
        } else {
            config.db_host.clone()
        },
        port: if config.db_port.is_empty() {
            DEFAULT_DB_PORT.to_string()
        } else {
            config.db_port.clone()
        },
        user: if config.db_user.is_empty() {
            DEFAULT_DB_USER.to_string()
        } else {
            config.db_user.clone()
        },
        password: if config.db_pass.is_empty() {
            DEFAULT_DB_PASSWORD.to_string()
        } else {
            config.db_pass.clone()
        },
        database: if config.db_name.is_empty() {
            DEFAULT_DB_NAME.to_string()
        } else {
            config.db_name.clone()
        },
    }
}

#[derive(Debug, Clone)]
pub struct DatabaseSettings {
    pub host: String,
    pub port: String,
    pub user: String,
    pub password: String,
    pub database: String,
}

pub fn parse_mysql_dsn(dsn: &str) -> Option<DatabaseSettings> {
    let trimmed = dsn.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_lowercase();
    if lower.starts_with("mysql://") {
        let parsed = url::Url::parse(trimmed).ok()?;
        if parsed.scheme() != "mysql" {
            return None;
        }
        let host = parsed.host_str()?.to_string();
        let port = parsed.port().unwrap_or(3306).to_string();
        let user = parsed.username().to_string();
        let password = parsed.password().unwrap_or("").to_string();
        let database = parsed.path().trim_start_matches('/').to_string();
        return Some(DatabaseSettings {
            host,
            port,
            user,
            password,
            database,
        });
    }

    let slash = trimmed.rfind('/')?;
    let head = &trimmed[..slash];
    let tail = &trimmed[slash + 1..];
    let database = tail.split('?').next().unwrap_or("").to_string();
    let (credentials, address) = match head.rsplit_once('@') {
        Some((credentials, address)) => (Some(credentials), address),
        None => (None, head),
    };
    let address = address
        .strip_prefix("tcp(")
        .and_then(|value| value.strip_suffix(')'))
        .unwrap_or(address);
    let (host, port) = match address.rsplit_once(':') {
        Some((host, port)) => (host.to_string(), port.to_string()),
        None => (address.to_string(), DEFAULT_DB_PORT.to_string()),
    };
    let (user, password) = match credentials {
        Some(credentials) => match credentials.split_once(':') {
            Some((user, password)) => (user.to_string(), password.to_string()),
            None => (credentials.to_string(), String::new()),
        },
        None => (String::new(), String::new()),
    };
    Some(DatabaseSettings {
        host,
        port,
        user,
        password,
        database,
    })
}
