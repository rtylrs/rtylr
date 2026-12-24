use super::{trim, SalesError};
use voxie_contracts::contracts::crm::sales::v1::types::{LogActivityRequest, SalesTaskFields};

/// What the notes column of an activity holds.
const NOTES_BYTES: usize = 65_535;

pub enum Change {
    Create(SalesTaskFields),
    Edit(i64, SalesTaskFields),
    Complete(i64, bool),
    Delete(i64),
}
pub fn date(s: &str) -> Option<chrono::NaiveDate> {
    let d = chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()?;
    (s.len() == 10 && d.to_string() == s).then_some(d)
}
pub fn today(s: &str) -> chrono::NaiveDate {
    date(s).unwrap_or_else(|| chrono::Utc::now().date_naive())
}
pub fn filter(
    f: &mut voxie_contracts::contracts::crm::sales::v1::types::ListSalesTasksRequest,
) -> Result<(), SalesError> {
    if f.scope.is_empty() {
        f.scope = "open".into()
    }
    if !matches!(f.scope.as_str(), "open" | "completed") {
        return Err(invalid("unknown task scope"));
    }
    if !matches!(
        f.due.as_str(),
        "" | "today" | "overdue" | "upcoming" | "due" | "none" | "scheduled"
    ) {
        return Err(invalid("unknown due window"));
    }
    f.limit = if f.limit <= 0 { 50 } else { f.limit.min(200) };
    Ok(())
}
fn invalid(s: &str) -> SalesError {
    SalesError::Invalid(s.into())
}
pub fn task(t: &mut SalesTaskFields) -> Result<(), SalesError> {
    t.lead_id = t.lead_id.filter(|n| *n > 0);
    t.deal_id = t.deal_id.filter(|n| *n > 0);
    t.assigned_to = t.assigned_to.filter(|n| *n > 0);
    if t.r#type.is_empty() {
        t.r#type = "todo".into()
    }
    let default = match t.r#type.as_str() {
        "todo" => "Follow up",
        "meeting" => "Meeting",
        "call" => "Call",
        "email" => "Email",
        other => return Err(invalid(&format!("unknown task type {other:?}"))),
    };
    t.title = trim(&t.title, 255);
    if t.title.is_empty() {
        t.title = default.into()
    }
    if date(&t.due_date).is_none() {
        return Err(invalid("a task needs a due date (YYYY-MM-DD)"));
    }
    Ok(())
}
pub fn activity(a: &mut LogActivityRequest, now: i64) -> Result<i64, SalesError> {
    a.lead_id = a.lead_id.filter(|n| *n > 0);
    a.deal_id = a.deal_id.filter(|n| *n > 0);
    if a.lead_id.is_some() == a.deal_id.is_some() {
        return Err(invalid("log the activity on either a lead or a deal"));
    }
    match a.r#type.as_str() {
        "call" => {
            if !matches!(
                a.outcome.as_str(),
                "connected"
                    | "no_answer"
                    | "voicemail"
                    | "busy"
                    | "wrong_number"
                    | "callback"
                    | "meeting_booked"
                    | "not_interested"
            ) {
                return Err(invalid("a call needs an outcome"));
            }
            if a.duration_seconds
                .is_some_and(|s| !(0..=86400).contains(&s))
            {
                return Err(invalid("call duration must be between 0 and 24 hours"));
            }
        }
        "email" | "meeting" | "sms" | "note" => {
            a.outcome.clear();
            a.duration_seconds = None;
        }
        other => return Err(invalid(&format!("unknown activity type {other:?}"))),
    }
    a.task_id = a.task_id.filter(|n| *n > 0);
    if a.task_id.is_some() && a.r#type != "call" {
        return Err(invalid("only a call finishes a call task"));
    }
    a.notes = trim(&a.notes, 10000);
    if a.r#type == "note" && a.notes.is_empty() {
        return Err(invalid("a note needs text"));
    }
    if let Some(t) = &mut a.follow_up {
        t.lead_id = a.lead_id;
        t.deal_id = a.deal_id;
        task(t)?;
    }
    Ok(a.occurred_at
        .filter(|v| *v > 0 && *v <= now + 300)
        .unwrap_or(now))
}
/// The notes of a call with new ones added below, or nothing when there is nothing to add: the form
/// was empty, or the same lines are already there. What somebody wrote before always stays.
pub fn add_notes(old: &str, new: &str) -> Result<Option<String>, SalesError> {
    // Whole lines, whatever their line endings and the spaces around them.
    let lines = |notes: &str| {
        let lines: Vec<&str> = notes.trim().split('\n').map(str::trim).collect();
        format!("\n{}\n", lines.join("\n"))
    };
    let (old, new) = (old.trim_end(), new.trim());
    if new.is_empty() || lines(old).contains(&lines(new)) {
        return Ok(None);
    }
    if old.is_empty() {
        return Ok(Some(new.into()));
    }
    let both = format!("{old}\n{new}");
    if both.len() > NOTES_BYTES {
        return Err(invalid("the notes of this call are full"));
    }
    Ok(Some(both))
}
pub fn next<'a>(current: &'a str, a: &LogActivityRequest) -> &'a str {
    if !matches!(current, "new" | "attempting" | "connected" | "nurture") {
        return current;
    }
    match a.r#type.as_str() {
        "meeting" => "connected",
        "call"
            if matches!(
                a.outcome.as_str(),
                "connected" | "callback" | "meeting_booked" | "not_interested"
            ) =>
        {
            "connected"
        }
        "call" | "email" | "sms" if current == "new" && a.outcome != "wrong_number" => "attempting",
        _ => current,
    }
}
