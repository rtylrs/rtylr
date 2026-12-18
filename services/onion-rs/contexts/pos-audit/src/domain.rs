use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use chrono::{DateTime, Duration, NaiveDateTime};
use voxie_contracts::contracts::pos::audit::v1::types::ListAuditRequest;

#[derive(serde::Deserialize, serde::Serialize)]
struct Cursor {
    created_at: String,
    id: i64,
}
pub fn encode(at: NaiveDateTime, id: i64) -> String {
    let created_at = at.format("%Y-%m-%dT%H:%M:%S").to_string();
    let nanos = at.and_utc().timestamp_subsec_nanos();
    let created_at = if nanos == 0 {
        format!("{created_at}Z")
    } else {
        format!(
            "{created_at}.{}Z",
            format!("{nanos:09}").trim_end_matches('0')
        )
    };
    URL_SAFE_NO_PAD.encode(
        serde_json::to_vec(&Cursor { created_at, id }).expect("cursor fields are serializable"),
    )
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
        let cursor = if req.cursor.trim().is_empty() {
            None
        } else {
            let bytes = URL_SAFE_NO_PAD
                .decode(req.cursor.trim())
                .map_err(|_| "Invalid cursor")?;
            let c: Cursor = serde_json::from_slice(&bytes).map_err(|_| "Invalid cursor")?;
            if c.id <= 0 {
                return Err("Invalid cursor");
            }
            Some((
                DateTime::parse_from_rfc3339(&c.created_at)
                    .map_err(|_| "Invalid cursor")?
                    .naive_utc(),
                c.id,
            ))
        };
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
