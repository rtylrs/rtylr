//! Marks finished shifts completed or no-show from clock-in times.
use chrono::{DateTime, Duration, LocalResult, NaiveDate, NaiveDateTime, NaiveTime, TimeZone, Utc};
use chrono_tz::Tz;
use sqlx::MySqlPool;

pub const JOB_NAME: &str = "hr_shifts.outcomes";

const COMPLETED: &str = "completed";
const NO_SHOW: &str = "no_show";
const SCHEDULED: &str = "scheduled";

/// A clock-in and, once made, its clock-out. Both UTC.
type Punch = (NaiveDateTime, Option<NaiveDateTime>);

struct Finished {
    id: i64,
    business_id: i64,
    status: String,
    date: NaiveDate,
    start_time: String,
    end_time: String,
    timezone: String,
    staff_id: i64,
    employee_id: i64,
}

fn utc(tz: Tz, local: NaiveDateTime) -> LocalResult<NaiveDateTime> {
    let at = match tz.from_local_datetime(&local) {
        // The clocks skipped this hour: the shift moves with them.
        LocalResult::None => tz.from_local_datetime(&(local + Duration::hours(1))),
        found => found,
    };
    at.map(|at| at.naive_utc())
}

/// The shift's start and end in UTC. An end before the start is the next morning. In an hour that
/// the clocks repeat, a shift starts the first time round and ends the second.
fn window(shift: &Finished) -> Option<(NaiveDateTime, NaiveDateTime)> {
    let tz: Tz = shift.timezone.parse().ok()?;
    let from: NaiveTime = shift.start_time.parse().ok()?;
    let to: NaiveTime = shift.end_time.parse().ok()?;
    if from == to {
        return None;
    }
    let overnight = Duration::days(i64::from(to < from));
    Some((
        utc(tz, shift.date.and_time(from)).earliest()?,
        utc(tz, (shift.date + overnight).and_time(to)).latest()?,
    ))
}

/// Judges a finished shift. `scheduled` means there is not enough to go on.
fn judge(start: NaiveDateTime, end: NaiveDateTime, punches: &[Punch]) -> &'static str {
    // Clocked in long before the shift and still clocked in well after it: they forgot to clock
    // out, even if they did later. Two shifts back to back on one clock-in are not that.
    let forgotten = |punch: &Punch| {
        let still_in = |at: NaiveDateTime| punch.1.is_none_or(|out| out > at);
        (punch.0 < start - Duration::hours(16) && still_in(start))
            || (punch.0 < start - Duration::hours(4) && still_in(end + Duration::hours(4)))
    };
    let worked =
        |punch: &Punch| !forgotten(punch) && punch.0 < end && punch.1.is_none_or(|out| out > start);
    if punches.iter().any(worked) {
        return COMPLETED;
    }
    let uses_clock = punches
        .iter()
        .any(|punch| punch.0 < start && punch.0 >= start - Duration::days(30));
    if uses_clock && !punches.iter().any(forgotten) {
        NO_SHOW
    } else {
        SCHEDULED
    }
}

/// Looks at published shifts that ended between an hour and seven days ago.
/// A manager's decision is never touched. A late clock-in or leave approved
/// afterwards corrects an earlier automatic no-show.
pub async fn run(pool: &MySqlPool, now: DateTime<Utc>) -> sqlx::Result<u64> {
    let now = now.naive_utc();
    type Row = (
        i64,
        i64,
        String,
        NaiveDate,
        String,
        String,
        String,
        i64,
        i64,
    );
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT a.id, a.business_id, a.status, a.date, \
           CAST(s.start_time AS CHAR) start_time, CAST(s.end_time AS CHAR) end_time, \
           COALESCE(NULLIF(l.timezone,''), NULLIF(b.timezone,''), '') timezone, \
           st.id staff_id, e.id employee_id \
         FROM businesses b \
         JOIN hr_shift_assignments a ON a.business_id = b.id \
         JOIN hr_shifts s ON s.id = a.shift_id AND s.business_id = a.business_id \
         JOIN hr_staff st ON st.id = a.employee_id AND st.business_id = a.business_id \
         JOIN hr_employees e ON e.business_id = st.business_id AND e.id = COALESCE(NULLIF(st.employee_id, 0), \
           (SELECT u.id FROM hr_employees u WHERE u.business_id = st.business_id AND u.user_id = st.user_id)) \
         LEFT JOIN hr_locations l ON l.id = s.location_id AND l.business_id = s.business_id \
         WHERE a.date BETWEEN ? AND ? AND a.published = TRUE AND a.status IN ('scheduled','no_show') \
           AND (a.outcome_source IS NULL OR a.outcome_source = 'auto') \
         ORDER BY a.id",
    )
    .bind((now - Duration::days(9)).date())
    .bind((now + Duration::days(1)).date())
    .fetch_all(pool)
    .await?;
    let mut changed = 0;
    for (id, business_id, status, date, start_time, end_time, timezone, staff_id, employee_id) in
        rows
    {
        let shift = Finished {
            id,
            business_id,
            status,
            date,
            start_time,
            end_time,
            timezone,
            staff_id,
            employee_id,
        };
        // One shift that cannot be judged never holds up the others.
        match settle(pool, &shift, now).await {
            Ok(rows) => changed += rows,
            Err(error) => eprintln!("hr_shifts.outcomes: assignment {}: {error}", shift.id),
        }
    }
    Ok(changed)
}

async fn settle(pool: &MySqlPool, shift: &Finished, now: NaiveDateTime) -> sqlx::Result<u64> {
    let Some((start, end)) = window(shift) else {
        return Ok(0);
    };
    if end > now - Duration::hours(1) || end < now - Duration::days(7) {
        return Ok(0);
    }
    let punches: Vec<Punch> = sqlx::query_as(
        "SELECT CAST(clock_in_at AS DATETIME), CAST(clock_out_at AS DATETIME) \
         FROM hr_attendance_records WHERE business_id = ? AND employee_id = ? \
           AND (clock_out_at IS NULL OR date >= ?)",
    )
    .bind(shift.business_id)
    .bind(shift.employee_id)
    .bind(shift.date - Duration::days(32))
    .fetch_all(pool)
    .await?;
    let mut status = judge(start, end, &punches);
    if status == NO_SHOW && on_leave(pool, shift).await? {
        status = SCHEDULED;
    }
    if status == shift.status {
        return Ok(0);
    }
    let updated = sqlx::query(
        "UPDATE hr_shift_assignments SET status = ?, outcome_source = IF(? = 'scheduled', NULL, 'auto'), \
           outcome_by = NULL, outcome_at = CURRENT_TIMESTAMP \
         WHERE id = ? AND business_id = ? AND status = ? \
           AND (outcome_source IS NULL OR outcome_source = 'auto')",
    )
    .bind(status)
    .bind(status)
    .bind(shift.id)
    .bind(shift.business_id)
    .bind(&shift.status)
    .execute(pool)
    .await?;
    Ok(updated.rows_affected())
}

/// Approved leave is saved by employee in one table and by staff member in the other.
async fn on_leave(pool: &MySqlPool, shift: &Finished) -> sqlx::Result<bool> {
    let found: i64 = sqlx::query_scalar(
        "SELECT CAST(EXISTS(SELECT 1 FROM hr_leave_requests WHERE business_id = ? AND employee_id = ? \
             AND status = 'approved' AND start_date <= ? AND end_date >= ?) \
           OR EXISTS(SELECT 1 FROM hr_time_off_requests WHERE business_id = ? AND staff_id = ? \
             AND status = 'approved' AND start_date <= ? AND end_date >= ?) AS SIGNED)",
    )
    .bind(shift.business_id)
    .bind(shift.employee_id)
    .bind(shift.date)
    .bind(shift.date)
    .bind(shift.business_id)
    .bind(shift.staff_id)
    .bind(shift.date)
    .bind(shift.date)
    .fetch_one(pool)
    .await?;
    Ok(found == 1)
}

#[cfg(test)]
mod tests;
