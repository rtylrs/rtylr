use super::{close_count_from_row, insert_history_event, SessionHistoryEvent};
use chrono::NaiveDateTime;
use sqlx::{Connection, MySqlConnection, Row};

const PAGE: i64 = 100;

pub async fn repair_due_history(conn: &mut MySqlConnection) -> Result<(), String> {
    let cutoff: NaiveDateTime = sqlx::query_scalar("SELECT NOW()")
        .fetch_one(&mut *conn)
        .await
        .map_err(|e| e.to_string())?;
    let mut cursor: Option<NaiveDateTime> = None;
    let mut last_id = 0;
    let mut failures = 0;
    for _ in 0..10 {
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
            if let Err(error) = deliver(conn, business, session, id).await {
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
    }
    if failures > 0 {
        return Err(format!("{failures} session history events deferred"));
    }
    Ok(())
}

pub(super) async fn deliver(
    conn: &mut MySqlConnection,
    business: i64,
    session: i64,
    id: i64,
) -> Result<(), String> {
    let mut tx = conn.begin().await.map_err(|e| e.to_string())?;
    let row = sqlx::query(
        "SELECT c.currency, CAST(c.expected AS CHAR), CAST(c.counted AS CHAR), CAST(c.difference AS CHAR),
                c.history_branch_id, c.history_actor_id, CAST(c.created_at AS DATETIME), s.status
         FROM pos_session_close_counts c
         LEFT JOIN pos_sessions s ON s.business_id=c.business_id AND s.id=c.session_id
         WHERE c.business_id=? AND c.session_id=? AND c.id=? AND c.history_due_at <= NOW() FOR UPDATE",
    )
    .bind(business).bind(session).bind(id)
    .fetch_optional(&mut *tx).await.map_err(|e|e.to_string())?;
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
    insert_history_event(&mut *tx, &event, Some(occurred)).await?;
    let result = sqlx::query(
        "UPDATE pos_session_close_counts c
         JOIN pos_audit_log h ON h.business_id=c.business_id AND h.session_id=c.session_id
         SET c.history_due_at=NULL
         WHERE c.business_id=? AND c.session_id=? AND c.id=? AND h.history_key=?
           AND h.branch_id=c.history_branch_id AND h.employee_id=c.history_actor_id
           AND h.recorded_by_user_id=c.history_actor_id AND h.created_at=c.created_at
           AND h.action=? AND h.entity_type=? AND h.entity_id=c.session_id AND h.after_state=CAST(? AS JSON)",
    )
    .bind(business).bind(session).bind(id).bind(&event.key).bind(&event.action)
    .bind(&event.entity_type).bind(event.after.to_json())
    .execute(&mut *tx).await.map_err(|e|e.to_string())?;
    if result.rows_affected() != 1 {
        return Err("stored history does not match the close count".into());
    }
    tx.commit().await.map_err(|e| e.to_string())
}
