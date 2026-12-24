use super::{Lockout, Operator};
use chrono::{DateTime, SecondsFormat, Utc};
use onion_platform::{
    pos_history::{new_key, Line, Who, CLOCK_TOLERANCE_SECONDS},
    posoperator::SignIn,
};
use serde_json::{json, Value};

/// The till a request comes from: its account, and its register when it said so.
#[derive(Clone, Copy)]
pub struct Till {
    pub account: i64,
    pub terminal: Option<i64>,
}

const ROSTER: &str = "pos_user";

fn line(k: Operator, till: Till, action: &'static str, who: Who) -> Line {
    Line {
        business: k.business,
        location: k.location,
        terminal: till.terminal,
        who,
        action,
        entity_type: ROSTER,
        state: json!({}),
        key: new_key(action),
        ..Default::default()
    }
}

/// The employee is the one chosen on screen. Nobody proved who typed, so the
/// line names no roster row for them.
fn chosen(k: Operator, till: Till) -> Who {
    Who {
        employee: k.user,
        roster: None,
        recorder: Some(till.account),
    }
}

pub fn wrong_pin(k: Operator, till: Till) -> Line {
    line(k, till, "people.pin_wrong", chosen(k, till))
}

/// One line per lockout, however many times a PIN is tried during it.
pub fn locked(k: Operator, till: Till, lockout: Lockout) -> Line {
    let action = "people.pin_locked";
    Line {
        key: format!(
            "{action}:{}:{}:{}:{}",
            k.location, k.user, lockout.last_failure, lockout.failures
        ),
        ..line(k, till, action, chosen(k, till))
    }
}

pub fn pin_reset(k: Operator, till: Till, roster: i64, name: String) -> Line {
    Line {
        entity: Some(roster),
        state: json!({"person": name}),
        ..line(k, till, "people.pin_reset", Who::account(till.account))
    }
}

/// Both ends of a sign-in are named after its token, so a repeat adds nothing.
fn session(action: &'static str, business: i64, account: i64, s: SignIn, state: Value) -> Line {
    Line {
        business,
        location: s.location,
        terminal: s.terminal,
        who: Who {
            employee: s.user,
            roster: Some(s.roster),
            recorder: Some(account),
        },
        action,
        entity_type: ROSTER,
        entity: Some(s.roster),
        state,
        key: format!(
            "{action}:{}:{}:{}:{}:{}",
            s.location,
            s.user,
            account,
            s.terminal.unwrap_or_default(),
            s.issued_at
        ),
    }
}

pub fn signed_in(business: i64, account: i64, s: SignIn) -> Line {
    session("people.signed_in", business, account, s, json!({}))
}

/// `at` is the till's own time, so it is kept within the sign-in and only shown
/// when the till sent it late.
pub fn signed_out(
    business: i64,
    account: i64,
    s: SignIn,
    at: Option<DateTime<Utc>>,
    now: DateTime<Utc>,
) -> Line {
    let told = at.unwrap_or(now).timestamp();
    let latest = s.expires_at.min(now.timestamp()).max(s.issued_at);
    let made = told.clamp(s.issued_at, latest);
    let mut state = json!({});
    if made >= s.expires_at {
        state["ended"] = json!("expired");
    }
    if now.timestamp() - made > CLOCK_TOLERANCE_SECONDS {
        state["made_at"] = json!(DateTime::from_timestamp(made, 0)
            .map(|at| at.to_rfc3339_opts(SecondsFormat::Secs, true)));
    }
    session("people.signed_out", business, account, s, state)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sign_out_keeps_the_tills_time_only_when_late_and_within_the_sign_in() {
        let issued = 1_800_000_000;
        let s = SignIn {
            location: 4,
            terminal: Some(6),
            user: 20,
            roster: 31,
            issued_at: issued,
            expires_at: issued + 43200,
        };
        let at = |seconds: i64| DateTime::from_timestamp(issued + seconds, 0).unwrap();
        let text = |seconds| json!(at(seconds).to_rfc3339_opts(SecondsFormat::Secs, true));
        let out = |told: Option<i64>, now: i64| signed_out(1, 7, s, told.map(at), at(now));
        assert_eq!(out(Some(3600), 3601).state, json!({}));
        assert_eq!(out(None, 3600).state, json!({}));
        assert_eq!(out(Some(3000), 3600).state, json!({}));
        assert_eq!(out(Some(2999), 3600).state, json!({"made_at": text(2999)}));
        // A till clock before the sign-in or in the future cannot move it outside.
        assert_eq!(out(Some(-9000), 3600).state, json!({"made_at": text(0)}));
        assert_eq!(out(Some(9000), 3600).state, json!({}));
        assert_eq!(
            out(Some(43200), 90000).state,
            json!({"ended": "expired", "made_at": text(43200)})
        );
        assert_eq!(out(Some(1), 2).key, out(Some(9), 90000).key);
        assert_ne!(out(Some(1), 2).key, signed_in(1, 7, s).key);
    }
}
