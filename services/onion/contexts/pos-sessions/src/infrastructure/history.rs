use super::{close_count_from_row, insert_history_event, SessionHistoryEvent};
use chrono::NaiveDateTime;
use sqlx::{Connection, MySqlConnection, Row};

const PAGE: i64 = 100;
const MAX_PAGES: i64 = 10;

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
            if let Err(error) = deliver(conn, business, session, id, None).await {
                failures += 1;
                eprintln!("Session history repair failed for business {business} session {session} count {id}: {error}");
                sqlx::query(
                    "UPDATE pos_session_close_counts SET history_due_at = NOW() + INTERVAL 5 MINUTE
                     WHERE business_id = ? AND session_id = ? AND id = ? AND history_due_at = ?",
                )
                .bind(business)
                .bind(session)
                .bind(id)
                .bind(due)
                .execute(&mut *conn)
                .await
                .map_err(|e| format!("rescheduling history count {id}: {e}"))?;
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

async fn deliver(
    conn: &mut MySqlConnection,
    business: i64,
    session: i64,
    id: i64,
    replay_staff: Option<i64>,
) -> Result<(), String> {
    let mut tx = conn.begin().await.map_err(|e| e.to_string())?;
    // Only an explicit staff-authorized replay may use a pre-migration session.
    let row = sqlx::query(
        "SELECT c.currency, CAST(c.expected AS CHAR), CAST(c.counted AS CHAR), CAST(c.difference AS CHAR),
                IF(c.history_due_at IS NULL,s.location_id,c.history_branch_id),
                IF(c.history_due_at IS NULL,s.staff_id,c.history_actor_id),
                CAST(IF(c.history_due_at IS NULL,COALESCE(s.closed_at,c.created_at),c.created_at) AS DATETIME),
                s.status, c.history_due_at IS NULL
         FROM pos_session_close_counts c
         LEFT JOIN pos_sessions s ON s.business_id=c.business_id AND s.id=c.session_id
         WHERE c.business_id=? AND c.session_id=? AND c.id=? AND
           (c.history_due_at <= NOW() OR (s.staff_id=? AND c.history_actor_id IS NULL
             AND c.history_branch_id IS NULL AND c.history_due_at IS NULL AND s.location_id > 0))
         FOR UPDATE OF c FOR SHARE OF s",
    )
    .bind(business)
    .bind(session)
    .bind(id)
    .bind(replay_staff)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|e| e.to_string())?;
    let Some(row) = row else {
        return Ok(());
    };
    let status: String = row.try_get(7).map_err(|e| e.to_string())?;
    if status != "closed" {
        return Err("session is not closed".into());
    }
    let branch: i64 = row.try_get(4).map_err(|e| e.to_string())?;
    let actor: i64 = row.try_get(5).map_err(|e| e.to_string())?;
    let occurred: NaiveDateTime = row.try_get(6).map_err(|e| e.to_string())?;
    let count = close_count_from_row(&row).map_err(|e| e.to_string())?;
    let event = SessionHistoryEvent::close_count(business, branch, session, actor, &count);
    let legacy: bool = row.try_get(8).map_err(|e| e.to_string())?;
    insert_history_event(&mut tx, &event, occurred).await?;
    // An older writer may have timestamped the event at delivery instead of close.
    let recorded: NaiveDateTime = sqlx::query_scalar(
        "SELECT CAST(created_at AS DATETIME) FROM pos_audit_log
         WHERE business_id=? AND session_id=? AND history_key=CAST(? AS BINARY)
           AND branch_id=? AND employee_id=? AND recorded_by_user_id=?
           AND created_at BETWEEN ? AND NOW()
           AND action=CAST(? AS BINARY) AND entity_type=CAST(? AS BINARY)
           AND entity_id=? AND (after_state=CAST(? AS JSON) OR (? AND after_state IS NULL))
         FOR UPDATE",
    )
    .bind(business)
    .bind(session)
    .bind(&event.key)
    .bind(branch)
    .bind(actor)
    .bind(actor)
    .bind(occurred)
    .bind(&event.action)
    .bind(&event.entity_type)
    .bind(session)
    .bind(event.after.to_json())
    .bind(legacy)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|e| e.to_string())?
    .ok_or("history conflict: incomplete or mismatched close event")?;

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

pub(super) async fn deliver_session(
    conn: &mut MySqlConnection,
    business: i64,
    session: i64,
    staff: i64,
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
            if let Err(error) = deliver(conn, business, session, id, replay.then_some(staff)).await
            {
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
