use chrono::{Duration, NaiveDateTime};

#[derive(Default, Clone)]
pub struct Ticket {
    pub accepted: Option<NaiveDateTime>,
    pub token: String,
    pub id: i64,
    pub business: i64,
    pub label: String,
    pub kind: String,
    pub code: String,
    pub status: String,
    pub created: NaiveDateTime,
    pub ready: Option<NaiveDateTime>,
    pub reminded: Option<NaiveDateTime>,
    pub acknowledged: Option<NaiveDateTime>,
    pub expected: Option<NaiveDateTime>,
    pub seen: Option<NaiveDateTime>,
    pub push: bool,
    pub order: Option<i64>,
    pub order_status: String,
    pub source: String,
    pub alert: Option<NaiveDateTime>,
    pub cancel_reason: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ringing_stops_only_after_the_applicable_deadline() {
        let now = chrono::DateTime::UNIX_EPOCH.naive_utc();
        for (label, order, minutes) in [
            ("", None, 15),
            ("number", None, 60),
            ("number", Some(4), 360),
        ] {
            let mut ticket = Ticket {
                status: if order.is_some() { "waiting" } else { "ready" }.into(),
                kind: label.into(),
                order,
                created: now - Duration::minutes(minutes),
                alert: Some(now),
                ..Default::default()
            };
            ticket.expire(now);
            assert!(ticket.ringing());
            ticket.expire(now + Duration::milliseconds(1));
            assert!(!ticket.ringing());
            assert!(!ticket.needs_touch(now));
        }
    }
}

impl Ticket {
    pub fn shown_code(&self) -> String {
        if self.kind.is_empty() {
            self.code.to_uppercase()
        } else {
            String::new()
        }
    }
    pub fn since(&self, now: NaiveDateTime) -> NaiveDateTime {
        now - Duration::hours(if self.order.is_some() { 6 } else { 1 })
    }
    pub fn expire(&mut self, now: NaiveDateTime) {
        let since = if self.kind.is_empty() {
            now - Duration::minutes(15)
        } else {
            self.since(now)
        };
        if self.created < since && matches!(self.status.as_str(), "waiting" | "ready") {
            self.status = "expired".into();
        }
    }
    pub fn ringing(&self) -> bool {
        self.status == "ready"
            || (self.status == "waiting" && self.order.is_some() && self.alert.is_some())
    }
    pub fn needs_touch(&self, now: NaiveDateTime) -> bool {
        matches!(self.status.as_str(), "waiting" | "ready")
            && self
                .seen
                .is_none_or(|seen| now - seen >= Duration::seconds(20))
    }
}
#[derive(Clone, Copy)]
pub enum Action {
    Ready,
    Undo,
    Collect,
}

impl Action {
    pub fn target(self) -> &'static str {
        match self {
            Self::Ready => "ready",
            Self::Undo => "waiting",
            Self::Collect => "collected",
        }
    }
    pub fn order_status(self) -> &'static str {
        match self {
            Self::Ready => "ready",
            Self::Undo => "preparing",
            Self::Collect => "served",
        }
    }
    pub fn allows(self, t: &Ticket) -> bool {
        match self {
            Self::Ready => t.status == "waiting" && !t.kind.is_empty(),
            Self::Undo => t.status == "ready",
            Self::Collect => matches!(t.status.as_str(), "waiting" | "ready"),
        }
    }
}
