pub mod flags;

use chrono::{DateTime, Duration, NaiveDateTime};
pub use onion_platform::cursor::encode;
use voxie_contracts::contracts::pos::audit::v1::types::{AuditLog, ListAuditRequest};

// Link claims are retry evidence, even when the History reader made the link.
pub(crate) fn history_event(mut event: AuditLog) -> AuditLog {
    if matches!(
        event.action.as_str(),
        "cash.legacy.linked" | "device.legacy.linked"
    ) {
        event.entity_id = None;
        event.details = None;
        event.reason = None;
        event.note = None;
        event.before_state = None;
        event.after_state = None;
    }
    event
}

pub struct Filter {
    pub from: NaiveDateTime,
    pub to: NaiveDateTime,
    pub cursor: Option<(NaiveDateTime, i64)>,
    pub req: ListAuditRequest,
}
impl Filter {
    pub fn parse(mut req: ListAuditRequest) -> Result<Self, &'static str> {
        let from = DateTime::parse_from_rfc3339(req.from.trim())
            .map_err(|_| "from must be an RFC 3339 time")?
            .naive_utc();
        let to = DateTime::parse_from_rfc3339(req.to.trim())
            .map_err(|_| "to must be an RFC 3339 time")?
            .naive_utc();
        if to <= from {
            return Err("to must be after from");
        }
        if !matches!(
            req.group.trim(),
            "" | "order"
                | "register"
                | "cash"
                | "customer"
                | "people"
                | "stock"
                | "device"
                | "print"
        ) {
            return Err("Unknown History group");
        }
        let cursor = onion_platform::cursor::decode(req.cursor.trim())?;
        req.limit = if req.limit <= 0 {
            50
        } else {
            req.limit.min(100)
        };
        Ok(Self {
            from,
            to,
            cursor,
            req,
        })
    }
    pub fn own(&mut self, employee: i64, now: NaiveDateTime) {
        self.req.employee_id = employee;
        self.from = self.from.max(now - Duration::hours(24));
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn own_history_replaces_employee_and_clamps_range_without_losing_cursor_precision() {
        let now = DateTime::parse_from_rfc3339("2026-12-18T10:00:00.123400Z")
            .unwrap()
            .naive_utc();
        let mut f = Filter::parse(ListAuditRequest {
            from: "2026-11-01T00:00:00Z".into(),
            to: "2026-12-19T00:00:00Z".into(),
            employee_id: 9,
            cursor: encode(now, 42),
            limit: 999,
            ..Default::default()
        })
        .unwrap();
        f.own(4, now);
        assert_eq!((f.req.employee_id, f.req.limit), (4, 100));
        assert_eq!(f.from, now - Duration::hours(24));
        assert_eq!(f.cursor, Some((now, 42)));
    }
}
