use std::collections::HashMap;
use std::time::Duration;

use async_trait::async_trait;
use chrono::Timelike;
use percent_encoding::{utf8_percent_encode, NON_ALPHANUMERIC};
use reqwest::header::ACCEPT;
use serde::Deserialize;
use serde_json::value::RawValue;
use sqlx::MySqlPool;

use crate::application::RefreshStore;
use crate::domain::{canonical, AcceptedCurrency, CurrencyError, SOURCE_AUTO};

const OPEN_ER_API_ENDPOINT: &str = "https://open.er-api.com/v6/latest/";
const RESPONSE_LIMIT: usize = 1 << 20;
const DEADLOCK_ATTEMPTS: u32 = 5;
const MYSQL_DEADLOCK: u16 = 1213;

#[derive(Debug)]
enum FetchError {
    Transient(String),
    Other(String),
    BaseRefused(String),
}

impl FetchError {
    fn into_currency(self) -> CurrencyError {
        match self {
            Self::BaseRefused(base) => CurrencyError::BaseRefused(base),
            Self::Transient(message) | Self::Other(message) => CurrencyError::Other(message),
        }
    }
}

#[derive(Deserialize)]
struct ApiResponse {
    #[serde(default)]
    result: Option<String>,
    #[serde(default, rename = "error-type")]
    error_type: Option<String>,
    #[serde(default, rename = "base_code")]
    base_code: Option<String>,
    #[serde(default)]
    rates: Option<HashMap<String, Box<RawValue>>>,
}

pub struct OpenErApi {
    client: reqwest::Client,
    endpoint: String,
    retry_delay: Duration,
}

impl Default for OpenErApi {
    fn default() -> Self {
        Self::new()
    }
}

impl OpenErApi {
    pub fn new() -> Self {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(20))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self {
            client,
            endpoint: OPEN_ER_API_ENDPOINT.to_string(),
            retry_delay: Duration::from_secs(5),
        }
    }

    pub async fn latest(&self, base: &str) -> Result<HashMap<String, String>, CurrencyError> {
        match self.fetch(base).await {
            Ok(rates) => Ok(rates),
            Err(FetchError::Transient(message)) => {
                eprintln!("Exchange rate source temporary failure base={base} error={message}");
                tokio::time::sleep(self.retry_delay).await;
                match self.fetch(base).await {
                    Ok(rates) => Ok(rates),
                    Err(FetchError::Transient(message) | FetchError::Other(message)) => {
                        Err(CurrencyError::Other(message))
                    }
                    Err(FetchError::BaseRefused(base)) => Err(CurrencyError::BaseRefused(base)),
                }
            }
            Err(error) => Err(error.into_currency()),
        }
    }

    async fn fetch(&self, base: &str) -> Result<HashMap<String, String>, FetchError> {
        let encoded = utf8_percent_encode(base, NON_ALPHANUMERIC);
        let url = format!("{}{}", self.endpoint, encoded);
        let response = self
            .client
            .get(&url)
            .header(ACCEPT, "application/json")
            .send()
            .await
            .map_err(|error| FetchError::Transient(format!("rate source for {base}: {error}")))?;
        let status = response.status().as_u16();
        if status == 429 || status >= 500 {
            return Err(FetchError::Transient(format!(
                "rate source answered {status} for {base}"
            )));
        }
        if status != 200 {
            return Err(FetchError::Other(format!(
                "rate source answered {status} for {base}"
            )));
        }
        let bytes = response.bytes().await.map_err(|error| {
            FetchError::Transient(format!(
                "rate source sent an unreadable reply for {base}: {error}"
            ))
        })?;
        let limited = &bytes[..bytes.len().min(RESPONSE_LIMIT)];
        let body: ApiResponse = serde_json::from_slice(limited).map_err(|error| {
            FetchError::Transient(format!(
                "rate source sent an unreadable reply for {base}: {error}"
            ))
        })?;
        let result = body.result.unwrap_or_default();
        let error_type = body.error_type.unwrap_or_default();
        if result == "error" && error_type == "unsupported-code" {
            return Err(FetchError::BaseRefused(base.to_string()));
        }
        if result != "success" {
            return Err(FetchError::Other(format!(
                "rate source refused {base}: result {result:?}, error {error_type:?}"
            )));
        }
        let body_base = body.base_code.unwrap_or_default();
        if !body_base.trim().eq_ignore_ascii_case(base) {
            return Err(FetchError::Other(format!(
                "rate source answered for base {body_base:?} when asked for {base}"
            )));
        }
        let raw_rates = body.rates.unwrap_or_default();
        let mut out = HashMap::with_capacity(raw_rates.len());
        for (code, rate) in raw_rates {
            out.insert(code, rate.get().trim().to_string());
        }
        Ok(out)
    }
}

#[async_trait]
impl crate::application::RateSource for OpenErApi {
    async fn latest(&self, base: &str) -> Result<HashMap<String, String>, CurrencyError> {
        OpenErApi::latest(self, base).await
    }
}

#[derive(Clone)]
pub struct SqlxRefreshStore {
    pool: MySqlPool,
}

enum LockedError {
    Sql(sqlx::Error),
    Currency(CurrencyError),
}

impl From<sqlx::Error> for LockedError {
    fn from(error: sqlx::Error) -> Self {
        Self::Sql(error)
    }
}

fn other(error: sqlx::Error) -> CurrencyError {
    CurrencyError::Other(error.to_string())
}

fn is_deadlock(error: &sqlx::Error) -> bool {
    match error {
        sqlx::Error::Database(database_error) => database_error
            .try_downcast_ref::<sqlx::mysql::MySqlDatabaseError>()
            .is_some_and(|mysql_error| mysql_error.number() == MYSQL_DEADLOCK),
        _ => false,
    }
}

fn now_truncated() -> chrono::NaiveDateTime {
    let now = chrono::Utc::now().naive_utc();
    now.with_nanosecond(0).unwrap_or(now)
}

fn canonical_optional(value: Option<String>) -> String {
    value.map(|value| canonical(&value)).unwrap_or_default()
}

impl SqlxRefreshStore {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }

    /// Whether an accepted currency has no automatic rate, or one older than a day.
    pub async fn overdue(&self) -> Result<bool, CurrencyError> {
        sqlx::query_scalar::<_, i64>(
            "SELECT EXISTS( \
               SELECT 1 FROM business_currencies c \
               JOIN businesses b ON b.id = c.business_id AND b.is_active = TRUE \
               LEFT JOIN business_exchange_rates r \
                 ON r.business_id = c.business_id AND r.code = c.code \
               WHERE c.removed_at IS NULL \
                 AND c.code <> COALESCE(NULLIF(UPPER(TRIM(b.currency)), ''), 'USD') \
                 AND (r.auto_rate_at IS NULL OR r.auto_rate_at < ?))",
        )
        .bind(now_truncated() - chrono::Duration::days(1))
        .fetch_one(&self.pool)
        .await
        .map(|overdue| overdue == 1)
        .map_err(other)
    }

    async fn ensure_exchange_rate(
        &self,
        business_id: i64,
        code: &str,
    ) -> Result<(), CurrencyError> {
        let mut last_error: Option<sqlx::Error> = None;
        for attempt in 0..DEADLOCK_ATTEMPTS {
            match sqlx::query(
                "INSERT INTO business_exchange_rates (business_id, code) \
                 VALUES (?, ?) ON DUPLICATE KEY UPDATE id = id",
            )
            .bind(business_id)
            .bind(code)
            .execute(&self.pool)
            .await
            {
                Ok(_) => return Ok(()),
                Err(error) if is_deadlock(&error) => {
                    tokio::time::sleep(Duration::from_millis(u64::from(attempt + 1) * 5)).await;
                    last_error = Some(error);
                }
                Err(error) => return Err(other(error)),
            }
        }
        Err(last_error
            .map(other)
            .unwrap_or_else(|| CurrencyError::Other("deadlock retry exhausted".to_string())))
    }

    async fn set_auto_rate_once(
        &self,
        business_id: i64,
        code: &str,
        rate: &str,
    ) -> Result<bool, LockedError> {
        let mut tx = self.pool.begin().await?;
        let row = sqlx::query_as::<_, (Option<String>, Option<String>)>(
            "SELECT CAST(auto_rate AS CHAR), CAST(manual_rate AS CHAR) \
             FROM business_exchange_rates \
             WHERE business_id = ? AND code = ? FOR UPDATE",
        )
        .bind(business_id)
        .bind(code)
        .fetch_one(&mut *tx)
        .await?;
        let before_auto = canonical_optional(row.0);
        let before_manual = canonical_optional(row.1);
        let accepted = sqlx::query_scalar::<_, i64>(
            "SELECT CAST(removed_at IS NULL AS SIGNED) AS accepted \
             FROM business_currencies \
             WHERE business_id = ? AND code = ? FOR UPDATE",
        )
        .bind(business_id)
        .bind(code)
        .fetch_optional(&mut *tx)
        .await?;
        if accepted != Some(1) {
            return Err(LockedError::Currency(CurrencyError::NotAccepted));
        }
        let at = now_truncated();
        sqlx::query(
            "UPDATE business_exchange_rates \
             SET auto_rate = ?, auto_rate_at = ? \
             WHERE business_id = ? AND code = ?",
        )
        .bind(rate)
        .bind(at)
        .bind(business_id)
        .bind(code)
        .execute(&mut *tx)
        .await?;
        let changed = before_auto != rate;
        if changed && before_manual.is_empty() {
            let previous = if before_auto.is_empty() {
                None
            } else {
                Some(before_auto.as_str())
            };
            sqlx::query(
                "INSERT INTO business_exchange_rate_changes \
                 (business_id, code, previous_rate, rate, source, changed_by, changed_at) \
                 VALUES (?, ?, ?, ?, ?, NULL, ?)",
            )
            .bind(business_id)
            .bind(code)
            .bind(previous)
            .bind(rate)
            .bind(SOURCE_AUTO)
            .bind(at)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(changed)
    }
}

#[async_trait]
impl RefreshStore for SqlxRefreshStore {
    async fn businesses_accepting_currencies(
        &self,
        after_id: i64,
        limit: i64,
    ) -> Result<Vec<i64>, CurrencyError> {
        sqlx::query_scalar::<_, i64>(
            // MySQL refuses to order DISTINCT rows by a column that is only selected inside CAST.
            "SELECT DISTINCT c.business_id \
             FROM business_currencies c \
             JOIN businesses b ON b.id = c.business_id AND b.is_active = TRUE \
             WHERE c.removed_at IS NULL AND c.business_id > ? \
             ORDER BY c.business_id LIMIT ?",
        )
        .bind(after_id)
        .bind(limit)
        .fetch_all(&self.pool)
        .await
        .map_err(other)
    }

    async fn accepted_currencies(
        &self,
        business_id: i64,
    ) -> Result<Vec<AcceptedCurrency>, CurrencyError> {
        let base = sqlx::query_scalar::<_, String>(
            "SELECT COALESCE(NULLIF(UPPER(TRIM(currency)), ''), 'USD') \
             FROM businesses WHERE id = ? AND is_active = TRUE LIMIT 1",
        )
        .bind(business_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(other)?
        .ok_or_else(|| CurrencyError::Other("sql: no rows in result set".to_string()))?;
        let base = base.trim().to_uppercase();
        let rows = sqlx::query_scalar::<_, String>(
            "SELECT CAST(code AS CHAR) FROM business_currencies \
             WHERE business_id = ? AND removed_at IS NULL \
             ORDER BY position, id LIMIT 200",
        )
        .bind(business_id)
        .fetch_all(&self.pool)
        .await
        .map_err(other)?;
        let mut out = Vec::with_capacity(rows.len() + 1);
        out.push(AcceptedCurrency { code: base.clone() });
        for code in rows {
            if code == base {
                continue;
            }
            out.push(AcceptedCurrency { code });
        }
        Ok(out)
    }

    async fn set_auto_rate(
        &self,
        business_id: i64,
        code: &str,
        rate: &str,
    ) -> Result<bool, CurrencyError> {
        self.ensure_exchange_rate(business_id, code).await?;
        let mut last_error: Option<sqlx::Error> = None;
        for attempt in 0..DEADLOCK_ATTEMPTS {
            match self.set_auto_rate_once(business_id, code, rate).await {
                Ok(changed) => return Ok(changed),
                Err(LockedError::Currency(error)) => return Err(error),
                Err(LockedError::Sql(error)) if is_deadlock(&error) => {
                    tokio::time::sleep(Duration::from_millis(u64::from(attempt + 1) * 5)).await;
                    last_error = Some(error);
                }
                Err(LockedError::Sql(error)) => return Err(other(error)),
            }
        }
        Err(last_error
            .map(other)
            .unwrap_or_else(|| CurrencyError::Other("deadlock retry exhausted".to_string())))
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    use super::*;

    const USD_REPLY: &str = r#"{"result":"success","base_code":"USD","rates":{"USD":1,"LBP":89500,"KWD":0.307531,"VND":2.5385e4}}"#;

    struct TestServer {
        endpoint: String,
        calls: Arc<Mutex<Vec<String>>>,
        handle: tokio::task::JoinHandle<()>,
    }

    impl Drop for TestServer {
        fn drop(&mut self) {
            self.handle.abort();
        }
    }

    impl TestServer {
        fn source(&self) -> OpenErApi {
            OpenErApi {
                client: reqwest::Client::new(),
                endpoint: self.endpoint.clone(),
                retry_delay: Duration::ZERO,
            }
        }

        fn calls(&self) -> Vec<String> {
            self.calls.lock().unwrap().clone()
        }
    }

    async fn serve(replies: Vec<(u16, &'static str)>) -> TestServer {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let calls = Arc::new(Mutex::new(Vec::new()));
        let recorded = Arc::clone(&calls);
        let handle = tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = listener.accept().await else {
                    break;
                };
                let mut request = Vec::new();
                let mut buffer = [0u8; 1024];
                loop {
                    let Ok(read) = socket.read(&mut buffer).await else {
                        break;
                    };
                    if read == 0 {
                        break;
                    }
                    request.extend_from_slice(&buffer[..read]);
                    if request.windows(4).any(|window| window == b"\r\n\r\n") {
                        break;
                    }
                }
                let text = String::from_utf8_lossy(&request);
                let path = text
                    .lines()
                    .next()
                    .and_then(|line| line.split_whitespace().nth(1))
                    .unwrap_or("")
                    .to_string();
                let index = {
                    let mut calls = recorded.lock().unwrap();
                    calls.push(path);
                    calls.len() - 1
                };
                let (status, body) = replies[index.min(replies.len() - 1)];
                let reason = match status {
                    200 => "OK",
                    404 => "Not Found",
                    429 => "Too Many Requests",
                    _ => "Bad Gateway",
                };
                let response = format!(
                    "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = socket.write_all(response.as_bytes()).await;
                let _ = socket.shutdown().await;
            }
        });
        TestServer {
            endpoint: format!("http://{address}/"),
            calls,
            handle,
        }
    }

    #[tokio::test]
    async fn latest_keeps_the_rates_as_their_decimal_text() {
        let server = serve(vec![(200, USD_REPLY)]).await;
        let rates = server.source().latest("USD").await.unwrap();
        assert_eq!(rates.get("LBP").map(String::as_str), Some("89500"));
        assert_eq!(rates.get("KWD").map(String::as_str), Some("0.307531"));
        assert_eq!(rates.get("VND").map(String::as_str), Some("2.5385e4"));
        assert_eq!(server.calls(), vec!["/USD"]);
    }

    #[tokio::test]
    async fn latest_refuses_rates_quoted_against_another_base() {
        let server = serve(vec![(
            200,
            r#"{"result":"success","base_code":"EUR","rates":{"LBP":96557}}"#,
        )])
        .await;
        let error = server.source().latest("USD").await.unwrap_err();
        assert!(error.to_string().contains("EUR"));
    }

    #[tokio::test]
    async fn latest_tries_a_temporary_failure_once_more() {
        for first in [502, 429] {
            let server = serve(vec![(first, "busy"), (200, USD_REPLY)]).await;
            let rates = server.source().latest("USD").await.unwrap();
            assert_eq!(rates.get("LBP").map(String::as_str), Some("89500"));
            assert_eq!(server.calls().len(), 2);
        }
        let server = serve(vec![(502, "down")]).await;
        let error = server.source().latest("USD").await.unwrap_err();
        assert!(!matches!(error, CurrencyError::BaseRefused(_)));
        assert_eq!(server.calls().len(), 2);
    }

    #[tokio::test]
    async fn latest_reports_a_refused_base_without_retrying() {
        let server = serve(vec![(
            200,
            r#"{"result":"error","error-type":"unsupported-code"}"#,
        )])
        .await;
        let error = server.source().latest("USD").await.unwrap_err();
        assert!(matches!(error, CurrencyError::BaseRefused(_)));
        assert_eq!(server.calls().len(), 1);

        for reply in [
            r#"{"result":"error","error-type":"quota-reached"}"#,
            r#"{"rates":{"LBP":89500}}"#,
        ] {
            let server = serve(vec![(200, reply)]).await;
            let error = server.source().latest("USD").await.unwrap_err();
            assert!(!matches!(error, CurrencyError::BaseRefused(_)));
            assert_eq!(server.calls().len(), 1);
        }

        let server = serve(vec![(404, "no")]).await;
        assert!(server.source().latest("USD").await.is_err());
        assert_eq!(server.calls().len(), 1);
    }

    #[tokio::test]
    async fn latest_accepts_http_client_base_mismatch_case_insensitively() {
        let server = serve(vec![(
            200,
            r#"{"result":"success","base_code":" usd ","rates":{"LBP":89500}}"#,
        )])
        .await;
        let rates = server.source().latest("USD").await.unwrap();
        assert_eq!(
            rates,
            HashMap::from([("LBP".to_string(), "89500".to_string())])
        );
    }
}
