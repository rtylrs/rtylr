use chrono::{DateTime, Utc};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Pool,
    PerPerson,
}

impl Mode {
    pub fn parse(raw: &str) -> Self {
        match raw {
            "per_person" => Self::PerPerson,
            _ => Self::Pool,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Pool => "pool",
            Self::PerPerson => "per_person",
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Entitlement {
    pub plan_slug: String,
    pub ai_credits_per_month: i64,
    pub seat_count: i64,
    pub status: String,
}

#[derive(Debug, Clone, Default)]
pub struct QuotaStatus {
    pub plan_slug: String,
    pub mode: Mode,
    pub allowance_tokens: i64,
    pub used_tokens: i64,
    pub remaining_tokens: i64,
    pub overage_tokens: i64,
    pub allow_overage: bool,
    pub blocked: bool,
    pub period_end: DateTime<Utc>,
}
