pub mod legacy;
use super::{close_count_from_row, insert_history_event, SessionHistoryEvent};
use chrono::NaiveDateTime;
use sqlx::{Connection, MySqlConnection, Row};

const PAGE: i64 = 100;
const MAX_PAGES: i64 = 10;
const ER_LOCK_NOWAIT: u16 = 3572;

enum Delivery {
    Worker,
    Close,
    Replay { staff: i64, location: Option<i64> },
}

pub async fn repair_due_history(conn: &mut MySqlConnection) -> Result<(), String> {
    let cutoff: NaiveDateTime = sqlx::query_scalar("SELECT NOW()")
        .fetch_one(&mut *conn)
        .await
        .map_err(|e| e.to_string())?;
    let mut cursor: Option<NaiveDateTime> = None;
    let mut last_id = 0;
    let mut failures = 0;
    for page in 1..=MAX_PAGES {
        let rows = sqlx::query_as::<_, (NaiveDateTime, i64, i64, i64)>(
            "SELECT CAST(history_due_at AS DATETIME), id, business_id, session_id
             FROM pos_session_close_counts
             WHERE history_due_at <= ?
               AND (? IS NULL OR history_due_at > ? OR (history_due_at = ? AND id > ?))
             ORDER BY history_due_at, id LIMIT ?",
        )
        .bind(cutoff)
        .bind(cursor)
        .bind(cursor)
        .bind(cursor)
        .bind(last_id)
        .bind(PAGE)
        .fetch_all(&mut *conn)
        .await
        .map_err(|e| e.to_string())?;
        let done = rows.len() < PAGE as usize;
        for (due, id, business, session) in rows {
            cursor = Some(due);
            last_id = id;
            if let Err(error) = deliver(conn, business, session, id, Delivery::Worker).await {
                failures += 1;
                eprintln!("Session history repair failed for business {business} session {session} count {id}: {error}");
                defer_failure(conn, business, session, id, due).await?;
            }
        }
        if done {
            break;
        }
        if page == MAX_PAGES {
            eprintln!(
                "Session history repair reached the page limit after {} counts. More may be due",
                PAGE * MAX_PAGES
            );
        }
    }
    if failures > 0 {
        return Err(format!("{failures} session history events deferred"));
    }
    Ok(())
}

async fn defer_failure(
    conn: &mut MySqlConnection,
    business: i64,
    session: i64,
    id: i64,
    due: NaiveDateTime,
) -> Result<(), String> {
    // Another delivery may have taken the count since the failed transaction.
    let mut tx = conn.begin().await.map_err(|e| e.to_string())?;
    let available = sqlx::query(
        "SELECT id FROM pos_session_close_counts
         WHERE id=? AND business_id=? AND session_id=? AND history_due_at=?
         FOR UPDATE SKIP LOCKED",
    )
    .bind(id)
    .bind(business)
    .bind(session)
    .bind(due)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|e| format!("locking failed history count {id}: {e}"))?;
    if available.is_none() {
        return tx.rollback().await.map_err(|e| e.to_string());
    }
    sqlx::query(
        "UPDATE pos_session_close_counts SET history_due_at = NOW() + INTERVAL 5 MINUTE
         WHERE business_id = ? AND session_id = ? AND id = ? AND history_due_at = ?",
    )
    .bind(business)
    .bind(session)
    .bind(id)
    .bind(due)
    .execute(&mut *tx)
    .await
    .map_err(|e| format!("rescheduling history count {id}: {e}"))?;
    tx.commit().await.map_err(|e| e.to_string())
}

async fn deliver(
    conn: &mut MySqlConnection,
    business: i64,
    session: i64,
    id: i64,
    delivery: Delivery,
) -> Result<(), String> {
    let mut tx = conn.begin().await.map_err(|e| e.to_string())?;
    // Only an explicit staff-authorized replay may use a pre-migration session.
    let (locks, replay_staff, replay_location) = match delivery {
        Delivery::Worker => ("FOR UPDATE OF c NOWAIT FOR SHARE OF s NOWAIT", None, None),
        Delivery::Close => ("FOR UPDATE OF c FOR SHARE OF s", None, None),
        Delivery::Replay { staff, location } => {
            ("FOR UPDATE OF c FOR SHARE OF s", Some(staff), location)
        }
    };
    let statement = format!(
        "SELECT c.currency, CAST(c.expected AS CHAR), CAST(c.counted AS CHAR), CAST(c.difference AS CHAR),
                IF(c.history_due_at IS NULL,s.location_id,c.history_branch_id),
                IF(c.history_due_at IS NULL,s.staff_id,c.history_actor_id),
                CAST(IF(c.history_due_at IS NULL,COALESCE(s.closed_at,c.created_at),c.created_at) AS DATETIME),
                s.status, c.history_due_at IS NULL, c.history_terminal_id
         FROM pos_session_close_counts c
         LEFT JOIN pos_sessions s ON s.business_id=c.business_id AND s.id=c.session_id
         WHERE c.business_id=? AND c.session_id=? AND c.id=? AND
           (c.history_due_at <= NOW() OR (s.staff_id=? AND s.location_id <=> ?
             AND c.history_actor_id IS NULL
             AND c.history_branch_id IS NULL AND c.history_due_at IS NULL))
         {locks}",
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(statement.as_str()))
        .bind(business)
        .bind(session)
        .bind(id)
        .bind(replay_staff)
        .bind(replay_location)
        .fetch_optional(&mut *tx)
        .await;
    if matches!(delivery, Delivery::Worker)
        && matches!(&row, Err(sqlx::Error::Database(e))
            if e.try_downcast_ref::<sqlx::mysql::MySqlDatabaseError>()
                .is_some_and(|e| e.number() == ER_LOCK_NOWAIT))
    {
        eprintln!(
            "Skipped locked session history for business {business} session {session} count {id}"
        );
        return tx.rollback().await.map_err(|e| e.to_string());
    }
    let Some(row) = row.map_err(|e| e.to_string())? else {
        if matches!(delivery, Delivery::Replay { .. }) {
            return Err("legacy session changed before history delivery".into());
        }
        return Ok(());
    };
    let status: String = row.try_get(7).map_err(|e| e.to_string())?;
    if status != "closed" {
        return Err("session is not closed".into());
    }
    if matches!(delivery, Delivery::Replay { .. }) && replay_location.unwrap_or_default() <= 0 {
        return tx.commit().await.map_err(|e| e.to_string());
    }
    let branch: i64 = row.try_get(4).map_err(|e| e.to_string())?;
    let actor: i64 = row.try_get(5).map_err(|e| e.to_string())?;
    let occurred: NaiveDateTime = row.try_get(6).map_err(|e| e.to_string())?;
    let count = close_count_from_row(&row).map_err(|e| e.to_string())?;
    let mut event = SessionHistoryEvent::close_count(business, branch, session, actor, &count);
    event.terminal_id = row.try_get(9).map_err(|e| e.to_string())?;
    let legacy: bool = row.try_get(8).map_err(|e| e.to_string())?;
    insert_history_event(&mut tx, &event, occurred, true).await?;
    let recorded = verify_event(&mut tx, &event, occurred, legacy).await?;

    if legacy {
        return tx.commit().await.map_err(|e| e.to_string());
    }

    let result = sqlx::query(
        "UPDATE pos_session_close_counts SET history_due_at=NULL
         WHERE business_id=? AND session_id=? AND id=? AND history_due_at IS NOT NULL",
    )
    .bind(business)
    .bind(session)
    .bind(id)
    .execute(&mut *tx)
    .await
    .map_err(|e| e.to_string())?;
    if result.rows_affected() != 1 {
        return Err("could not clear pending session history".into());
    }
    tx.commit().await.map_err(|e| e.to_string())?;
    if recorded > occurred {
        eprintln!("Preserved later history timestamp for business {business} session {session} count {id}: closed {occurred}, recorded {recorded}");
    }
    Ok(())
}

async fn verify_event(
    conn: &mut MySqlConnection,
    event: &SessionHistoryEvent,
    occurred: NaiveDateTime,
    legacy: bool,
) -> Result<NaiveDateTime, String> {
    // An older writer may have timestamped the event at delivery instead of close.
    sqlx::query_scalar(
        "SELECT CAST(created_at AS DATETIME) FROM pos_audit_log
         WHERE business_id=? AND session_id=? AND history_key=CAST(? AS BINARY)
           AND branch_id=? AND employee_id=? AND recorded_by_user_id=?
           AND created_at BETWEEN ? AND NOW()
           AND action=CAST(? AS BINARY) AND entity_type=CAST(? AS BINARY)
           AND entity_id=? AND (after_state=CAST(? AS JSON) OR (? AND after_state IS NULL))
         FOR SHARE",
    )
    .bind(event.business_id)
    .bind(event.session_id)
    .bind(&event.key)
    .bind(event.branch_id)
    .bind(event.employee_id)
    .bind(event.recorded_by_user_id)
    .bind(occurred)
    .bind(&event.action)
    .bind(&event.entity_type)
    .bind(event.entity_id)
    .bind(event.after.to_json())
    .bind(legacy)
    .fetch_optional(conn)
    .await
    .map_err(|e| e.to_string())?
    .ok_or_else(|| "history conflict: incomplete or mismatched close event".into())
}

pub(super) async fn deliver_session(
    conn: &mut MySqlConnection,
    business: i64,
    session: i64,
    staff: i64,
    location: Option<i64>,
    replay: bool,
) -> Result<(), String> {
    let mut last_id = 0;
    let mut legacy_failures = 0;
    loop {
        let rows = sqlx::query_as::<_, (i64, bool)>(
            "SELECT id, history_due_at IS NULL FROM pos_session_close_counts
             WHERE business_id=? AND session_id=? AND id > ?
               AND (history_due_at <= NOW() OR (? AND history_actor_id IS NULL
                    AND history_branch_id IS NULL AND history_due_at IS NULL))
             ORDER BY id LIMIT ?",
        )
        .bind(business)
        .bind(session)
        .bind(last_id)
        .bind(replay)
        .bind(PAGE)
        .fetch_all(&mut *conn)
        .await
        .map_err(|e| e.to_string())?;
        let done = rows.len() < PAGE as usize;
        for (id, legacy) in rows {
            last_id = id;
            let delivery = if replay && legacy {
                Delivery::Replay { staff, location }
            } else {
                Delivery::Close
            };
            if let Err(error) = deliver(conn, business, session, id, delivery).await {
                if legacy {
                    legacy_failures += 1;
                }
                eprintln!("Session history failed for business {business} session {session} count {id}: {error}");
            }
        }
        if done {
            break;
        }
    }
    if legacy_failures > 0 {
        return Err(format!(
            "{legacy_failures} legacy close events not recorded"
        ));
    }
    Ok(())
}
