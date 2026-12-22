use super::{close_count_from_row, insert_history_event, verify_event, SessionHistoryEvent};
use crate::application::ACTION_SESSION_CLOSE_COUNTED;
use crate::domain::is_cash_currency;
use chrono::NaiveDateTime;
use serde::Deserialize;
use sqlx::mysql::{MySqlConnectOptions, MySqlSslMode};
use sqlx::{Connection, MySqlConnection, Row};
use std::collections::BTreeMap;

pub const MAX_MANIFEST_BYTES: usize = 128 * 1024;
const PAGE: usize = 50;
const MAX_COUNTS: usize = 201;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    business_id: i64,
    session_id: i64,
    staff_id: i64,
    location_id: i64,
    closed_at: String,
    counts: Vec<Count>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Count {
    id: i64,
    created_at: String,
    currency: String,
    expected: String,
    // A deliberate null is evidence of an uncounted currency. An omitted field is not.
    #[serde(deserialize_with = "Option::<String>::deserialize")]
    counted: Option<String>,
    #[serde(deserialize_with = "Option::<String>::deserialize")]
    difference: Option<String>,
}

fn parse(business: i64, bytes: &[u8]) -> Result<Manifest, String> {
    if bytes.len() > MAX_MANIFEST_BYTES {
        return Err("manifest exceeds size limit".into());
    }
    let manifest: Manifest = serde_json::from_slice(bytes).map_err(|e| {
        format!(
            "invalid manifest at line {}, column {}",
            e.line(),
            e.column()
        )
    })?;
    if business <= 0
        || manifest.business_id != business
        || manifest.staff_id <= 0
        || manifest.session_id <= 0
        || manifest.location_id <= 0
        || !(1..=MAX_COUNTS).contains(&manifest.counts.len())
    {
        return Err("missing or mismatched close evidence".into());
    }
    Ok(manifest)
}

fn database_error(error: sqlx::Error) -> String {
    if let Some(db) = error.as_database_error() {
        format!(
            "history repair database error (SQLSTATE {})",
            db.code().as_deref().unwrap_or("unknown")
        )
    } else {
        match error {
            sqlx::Error::Io(e) => format!("history repair connection failed: {}", e.kind()),
            sqlx::Error::Tls(_) => "history repair TLS connection failed".into(),
            sqlx::Error::ColumnDecode { index, .. } => {
                format!("history repair could not decode column {index}")
            }
            _ => "history repair database operation failed".into(),
        }
    }
}

pub async fn repair_legacy_history(business: i64, bytes: &[u8]) -> Result<usize, String> {
    let manifest = parse(business, bytes)?;
    let principal = format!("posrepair_{business}");
    let url = std::env::var("POS_HISTORY_REPAIR_DATABASE_URL")
        .map_err(|_| "dedicated repair database URL required")?;
    let mut options = url
        .parse::<MySqlConnectOptions>()
        .map_err(|_| "invalid repair database URL")?;
    if options.get_username() != principal || options.get_database().is_none() {
        return Err("expected a dedicated repair account and database for this business".into());
    }
    if !matches!(options.get_host(), "127.0.0.1" | "::1") {
        options = options.ssl_mode(MySqlSslMode::VerifyIdentity);
    }
    let mut conn = MySqlConnection::connect_with(&options)
        .await
        .map_err(database_error)?;
    let active: String = sqlx::query_scalar("SELECT CURRENT_USER()")
        .fetch_one(&mut conn)
        .await
        .map_err(database_error)?;
    if active.rsplit_once('@').map(|(user, _)| user) != Some(principal.as_str()) {
        return Err("database operator is not authorized for this business".into());
    }
    apply(&mut conn, &manifest).await
}

async fn apply(conn: &mut MySqlConnection, manifest: &Manifest) -> Result<usize, String> {
    sqlx::query("SET time_zone = '+00:00'")
        .execute(&mut *conn)
        .await
        .map_err(database_error)?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL SERIALIZABLE")
        .execute(&mut *conn)
        .await
        .map_err(database_error)?;
    let mut tx = conn.begin().await.map_err(database_error)?;
    let occurred: NaiveDateTime = sqlx::query_scalar(
        "SELECT CAST(closed_at AS DATETIME) FROM pos_sessions
         WHERE business_id=? AND id=? AND staff_id=? AND location_id=?
           AND status='closed' AND closed_at <= NOW() FOR SHARE",
    )
    .bind(manifest.business_id)
    .bind(manifest.session_id)
    .bind(manifest.staff_id)
    .bind(manifest.location_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(database_error)?
    .ok_or("missing or reassigned closed drawer")?;
    if timestamp(occurred) != manifest.closed_at {
        return Err("closed time differs from approved evidence".into());
    }
    let mut missing = locked_counts(&mut tx, manifest).await?;
    verify_existing(&mut tx, manifest, occurred, &mut missing).await?;
    for event in missing.values() {
        insert_history_event(&mut tx, event, occurred, false).await?;
        let recorded = verify_event(&mut tx, event, occurred, false).await?;
        if recorded != occurred {
            return Err("new event time differs from the original close".into());
        }
    }
    tx.commit().await.map_err(database_error)?;
    Ok(missing.len())
}

fn timestamp(time: NaiveDateTime) -> String {
    time.format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

async fn locked_counts(
    conn: &mut MySqlConnection,
    manifest: &Manifest,
) -> Result<BTreeMap<String, SessionHistoryEvent>, String> {
    let mut events = BTreeMap::new();
    let mut cursor = i64::MIN;
    loop {
        let rows = sqlx::query(
            "SELECT currency, CAST(expected AS CHAR), CAST(counted AS CHAR), CAST(difference AS CHAR),
                    id,CAST(created_at AS DATETIME),
                    history_actor_id IS NULL AND history_branch_id IS NULL AND history_due_at IS NULL AND created_at <= NOW()
             FROM pos_session_close_counts WHERE business_id=? AND session_id=? AND id>?
             ORDER BY id LIMIT ? FOR SHARE",
        )
            .bind(manifest.business_id)
            .bind(manifest.session_id)
            .bind(cursor)
            .bind(PAGE as i64)
            .fetch_all(&mut *conn)
            .await
            .map_err(database_error)?;
        for row in &rows {
            cursor = row.try_get(4).map_err(database_error)?;
            let created: NaiveDateTime = row.try_get(5).map_err(database_error)?;
            let legacy: bool = row.try_get(6).map_err(database_error)?;
            let evidence = manifest
                .counts
                .get(events.len())
                .ok_or("missing count evidence")?;
            let count = close_count_from_row(row).map_err(|e| e.to_string())?;
            let event = SessionHistoryEvent::close_count(
                manifest.business_id,
                manifest.location_id,
                manifest.session_id,
                manifest.staff_id,
                &count,
            );
            if !legacy
                || cursor <= 0
                || cursor != evidence.id
                || timestamp(created) != evidence.created_at
                || !is_cash_currency(&count.currency)
                || !count.currency.bytes().all(|c| c.is_ascii_uppercase())
                || !count.expected.fits(count.minor_units)
                || count
                    .counted
                    .is_some_and(|v| v.0 < 0 || !v.fits(count.minor_units))
                || count.counted.map(|v| v.0 - count.expected.0) != count.difference.map(|v| v.0)
                || event.after.currency != evidence.currency
                || event.after.expected != evidence.expected
                || event.after.counted != evidence.counted
                || event.after.difference != evidence.difference
            {
                return Err("invalid, changed or nonlegacy close count".into());
            }
            if events.insert(event.key.clone(), event).is_some() {
                return Err("duplicate currency".into());
            }
        }
        if rows.len() < PAGE {
            break;
        }
    }
    if events.len() != manifest.counts.len() {
        return Err("count evidence does not match the saved set".into());
    }
    Ok(events)
}

async fn verify_existing(
    conn: &mut MySqlConnection,
    manifest: &Manifest,
    occurred: NaiveDateTime,
    missing: &mut BTreeMap<String, SessionHistoryEvent>,
) -> Result<(), String> {
    let mut cursor = i64::MIN;
    let prefix = format!("{ACTION_SESSION_CLOSE_COUNTED}:{}:%", manifest.session_id);
    loop {
        let rows = sqlx::query_as::<_, (i64, Option<String>)>(
            "SELECT id,history_key FROM pos_audit_log
             WHERE business_id=? AND id>? AND (history_key LIKE ? OR
                    (action=? AND (session_id=? OR (entity_type='session' AND entity_id=?))))
             ORDER BY id LIMIT ? FOR SHARE",
        )
        .bind(manifest.business_id)
        .bind(cursor)
        .bind(&prefix)
        .bind(ACTION_SESSION_CLOSE_COUNTED)
        .bind(manifest.session_id)
        .bind(manifest.session_id)
        .bind(PAGE as i64)
        .fetch_all(&mut *conn)
        .await
        .map_err(database_error)?;
        let done = rows.len() < PAGE;
        for (id, key) in rows {
            cursor = id;
            let event = key
                .and_then(|key| missing.remove(&key))
                .ok_or("unexpected or ambiguous close history")?;
            verify_event(conn, &event, occurred, true).await?;
        }
        if done {
            return Ok(());
        }
    }
}

#[cfg(test)]
mod tests;
