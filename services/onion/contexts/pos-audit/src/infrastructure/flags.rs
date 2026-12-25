use crate::domain::flags::{Breach, Line, COUNTED, REVIEWED, VOIDED};
use sqlx::{MySqlPool, Row};

pub const FLAGGED: &str = "history.flagged";
pub const PAGE: usize = 200;
/// Closes added to History long after the fact are not news to a reviewer.
const NEWS_DAYS: i64 = 7;

#[derive(Clone)]
pub struct FlagStore(pub MySqlPool);

pub struct Cursor {
    pub last: i64,
    pub seen: i64,
}

impl FlagStore {
    pub async fn register_enabled(&self, business: i64) -> sqlx::Result<bool> {
        let mut conn = self.0.acquire().await?;
        onion_platform::feature_flags::register_enabled(&mut conn, business, 0).await
    }

    pub async fn newest(&self) -> sqlx::Result<i64> {
        sqlx::query_scalar("SELECT COALESCE(MAX(id),0) FROM pos_audit_log")
            .fetch_one(&self.0)
            .await
    }

    pub async fn cursor(&self) -> sqlx::Result<Option<Cursor>> {
        Ok(sqlx::query_as::<_, (i64, i64)>(
            "SELECT last_id,seen_id FROM pos_history_flag_cursors WHERE business_id=0",
        )
        .fetch_optional(&self.0)
        .await?
        .map(|(last, seen)| Cursor { last, seen }))
    }

    pub async fn save_cursor(&self, last: i64, seen: i64) -> sqlx::Result<()> {
        sqlx::query(
            "INSERT INTO pos_history_flag_cursors(business_id,last_id,seen_id) VALUES(0,?,?)
             ON DUPLICATE KEY UPDATE last_id=?,seen_id=?",
        )
        .bind(last)
        .bind(seen)
        .bind(last)
        .bind(seen)
        .execute(&self.0)
        .await?;
        Ok(())
    }

    /// Businesses to check and the line each starts after.
    pub async fn due(&self, cursor: &Cursor) -> sqlx::Result<Vec<(i64, i64)>> {
        sqlx::query_as(
            "SELECT business_id,CAST(MIN(start) AS SIGNED) FROM (
               SELECT business_id,last_id start FROM pos_history_flag_cursors WHERE business_id>0
               UNION ALL
               SELECT DISTINCT business_id,CAST(? AS SIGNED) FROM pos_audit_log
               WHERE id>? AND id<=? AND action IN (?,?,?)
             ) due GROUP BY business_id ORDER BY business_id",
        )
        .bind(cursor.last)
        .bind(cursor.last)
        .bind(cursor.seen)
        .bind(VOIDED)
        .bind(COUNTED)
        .bind(REVIEWED)
        .fetch_all(&self.0)
        .await
    }

    pub async fn hold(&self, business: i64, last: i64) -> sqlx::Result<()> {
        sqlx::query(
            "INSERT INTO pos_history_flag_cursors(business_id,last_id,seen_id) VALUES(?,?,0)
             ON DUPLICATE KEY UPDATE last_id=?",
        )
        .bind(business)
        .bind(last)
        .bind(last)
        .execute(&self.0)
        .await?;
        Ok(())
    }

    pub async fn release(&self, business: i64) -> sqlx::Result<()> {
        sqlx::query("DELETE FROM pos_history_flag_cursors WHERE business_id=? AND business_id>0")
            .bind(business)
            .execute(&self.0)
            .await?;
        Ok(())
    }

    pub async fn lines(&self, business: i64, after: i64, seen: i64) -> sqlx::Result<Vec<Line>> {
        let rows = sqlx::query(
            "SELECT id,branch_id,terminal_id,session_id,employee_id,action,entity_type,entity_id,
                    CAST(before_state AS CHAR) before_state,CAST(after_state AS CHAR) after_state,
                    CAST(TIMESTAMPDIFF(HOUR,created_at,NOW()) AS SIGNED) age
             FROM pos_audit_log
             WHERE business_id=? AND id>? AND id<=? AND action IN (?,?,?)
               AND created_at>NOW()-INTERVAL ? DAY
             ORDER BY id LIMIT ?",
        )
        .bind(business)
        .bind(after)
        .bind(seen)
        .bind(VOIDED)
        .bind(COUNTED)
        .bind(REVIEWED)
        .bind(NEWS_DAYS)
        .bind(PAGE as i64)
        .fetch_all(&self.0)
        .await?;
        rows.iter()
            .map(|row| {
                let state = |column: &str| -> sqlx::Result<serde_json::Value> {
                    Ok(row
                        .try_get::<Option<String>, _>(column)?
                        .and_then(|raw| serde_json::from_str(&raw).ok())
                        .unwrap_or_default())
                };
                Ok(Line {
                    id: row.try_get("id")?,
                    branch: row.try_get("branch_id")?,
                    terminal: row.try_get("terminal_id")?,
                    session: row.try_get("session_id")?,
                    employee: row.try_get("employee_id")?,
                    action: row.try_get("action")?,
                    entity_type: row.try_get("entity_type")?,
                    entity: row.try_get("entity_id")?,
                    before: state("before_state")?,
                    after: state("after_state")?,
                    age: row.try_get::<Option<i64>, _>("age")?.unwrap_or_default(),
                })
            })
            .collect()
    }

    /// Orders one person voided in a shift. Every line of a shift was written
    /// after it opened, which keeps this to the recent end of the index.
    pub async fn voids(&self, business: i64, session: i64, employee: i64) -> sqlx::Result<i64> {
        sqlx::query_scalar(
            "SELECT COUNT(*) FROM pos_audit_log l
             WHERE l.business_id=? AND l.session_id=? AND l.employee_id=? AND l.action=?
               AND l.created_at>=COALESCE((SELECT s.opened_at FROM pos_sessions s
                   WHERE s.business_id=? AND s.id=?),'1970-01-02')",
        )
        .bind(business)
        .bind(session)
        .bind(employee)
        .bind(VOIDED)
        .bind(business)
        .bind(session)
        .fetch_one(&self.0)
        .await
    }

    /// The register and shift of a reviewed entry whose shift had closed by the
    /// time of the review. The line may be written later than that, so an older
    /// version takes its time from what Finance recorded.
    pub async fn closed_entry(
        &self,
        business: i64,
        line: &Line,
    ) -> sqlx::Result<Option<(Option<i64>, i64)>> {
        sqlx::query_as(
            "SELECT m.terminal_id,s.id FROM pos_audit_log l
             JOIN pos_cash_movements m ON m.business_id=l.business_id AND m.id=l.entity_id
             JOIN pos_sessions s ON s.business_id=m.business_id AND s.id=m.session_id
             WHERE l.business_id=? AND l.id=? AND s.status='closed'
               AND s.closed_at<=COALESCE(
                   IF(l.history_key=CONCAT(l.action,':',m.id,':v',m.review_version),
                      m.reviewed_at,NULL),
                   (SELECT o.occurred_at FROM finance_expenses e
                    JOIN finance_outbox o ON o.business_id=e.business_id AND o.subject_id=e.id
                      AND o.dedupe_key=CONCAT('register_expense_reviewed:',e.id,':v',
                          SUBSTRING_INDEX(l.history_key,':v',-1)) COLLATE utf8mb4_0900_ai_ci
                    WHERE e.business_id=m.business_id AND e.source_type='pos_register_entry'
                      AND e.source_id=m.id),
                   l.created_at)",
        )
        .bind(business)
        .bind(line.id)
        .fetch_optional(&self.0)
        .await
    }

    /// Writes the flag once, and says whether this line is the one that raised it.
    pub async fn flag(&self, business: i64, line: &Line, breach: &Breach) -> sqlx::Result<bool> {
        let key = breach.key(line);
        sqlx::query(
            "INSERT INTO pos_audit_log(business_id,branch_id,terminal_id,session_id,employee_id,
                action,entity_type,entity_id,details,reason,after_state,history_key)
             VALUES(?,?,?,?,?,?,?,?,'{}',?,?,?) ON DUPLICATE KEY UPDATE id=id",
        )
        .bind(business)
        .bind(line.branch)
        .bind(line.terminal)
        .bind(line.session)
        .bind(line.employee)
        .bind(FLAGGED)
        .bind(&line.entity_type)
        .bind(line.entity)
        .bind(breach.code())
        .bind(breach.record(line).to_string())
        .bind(&key)
        .execute(&self.0)
        .await?;
        let raised: Option<i64> = sqlx::query_scalar(
            "SELECT CAST(JSON_EXTRACT(after_state,'$.line_id') AS SIGNED) FROM pos_audit_log
             WHERE business_id=? AND history_key=?",
        )
        .bind(business)
        .bind(&key)
        .fetch_one(&self.0)
        .await?;
        Ok(raised == Some(line.id))
    }

    pub async fn place(&self, business: i64, branch: i64) -> sqlx::Result<String> {
        sqlx::query_scalar(
            "SELECT COALESCE((SELECT NULLIF(TRIM(l.name),'') FROM pos_locations l
                 WHERE l.business_id=b.id AND l.id=?),b.name)
             FROM businesses b WHERE b.id=?",
        )
        .bind(branch)
        .bind(business)
        .fetch_one(&self.0)
        .await
    }
}
