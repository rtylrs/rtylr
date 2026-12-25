use chrono::{Days, NaiveDate};
use onion_finance_reports::domain::Range;
use onion_platform::dates::parse_date_strict;
pub fn period(raw: &str, today: NaiveDate, calendar: bool) -> Option<Range> {
    let raw = raw.trim();
    if calendar {
        let value = raw.to_ascii_lowercase();
        let key = value.strip_prefix("this_").unwrap_or(&value);
        if matches!(key, "month" | "quarter" | "year") {
            return Some(Range::new(key.into(), &today.to_string()));
        }
    }
    let (from, to) = raw.split_once(',').unwrap_or((raw, ""));
    let start = if from.trim().is_empty() {
        today - Days::new(30)
    } else {
        parse_date_strict(from.trim())?
    };
    let mut end = if to.trim().is_empty() {
        today
    } else {
        parse_date_strict(to.trim())?
    };
    // An implicit start retains the current time; an explicit end is midnight.
    if from.trim().is_empty() && !to.trim().is_empty() {
        end = end.pred_opt()?
    }
    (start <= end).then(|| Range {
        start,
        end,
        period: raw.into(),
    })
}
use voxie_contracts::contracts::insights::setting::v1::types::InsightsSettings;
pub fn settings_defaults(s: &mut InsightsSettings, currency: &str) {
    for (field, value) in [
        (&mut s.currency, currency),
        (&mut s.timezone, "UTC"),
        (&mut s.default_period, "this_month"),
        (&mut s.fiscal_year_start, "01-01"),
    ] {
        if field.is_empty() {
            *field = value.into()
        }
    }
}
pub fn validate_settings(s: &InsightsSettings) -> Result<(), &'static str> {
    if parse_date_strict(&format!("2000-{}", s.fiscal_year_start)).is_none() {
        return Err("Fiscal year start must be a valid MM-DD date");
    }
    if s.timezone.parse::<chrono_tz::Tz>().is_err() {
        return Err("Timezone must be a valid IANA timezone");
    }
    Ok(())
}
pub mod register;
pub mod reports;
pub mod span;
pub struct Ranking {
    pub page: i32,
    pub limit: i32,
    pub by_count: bool,
    pub descending: bool,
}
impl Ranking {
    pub fn new(page: i32, limit: i32, sort: &str, dir: &str) -> Result<Self, String> {
        let by_count = match sort.trim().to_lowercase().as_str() {
            "" | "total_spent" | "totalspent" | "total spent" => false,
            "order_count" | "ordercount" | "order count" => true,
            _ => return Err(format!("unsupported sort_by {sort:?}")),
        };
        let descending = match dir.trim().to_lowercase().as_str() {
            "" | "desc" => true,
            "asc" => false,
            _ => return Err(format!("unsupported sort_dir {dir:?}")),
        };
        Ok(Self {
            page: page.max(1),
            limit: if limit < 1 { 10 } else { limit.min(100) },
            by_count,
            descending,
        })
    }
    pub fn offset(&self) -> i32 {
        if self.page > (i32::MAX - self.limit + 1) / self.limit {
            i32::MAX - self.limit + 1
        } else {
            (self.page - 1) * self.limit
        }
    }
    pub fn pagination(
        &self,
        total: i64,
    ) -> voxie_contracts::contracts::common::pagination::v1::types::PaginationResponse {
        let pages = total / self.limit as i64 + i64::from(total % self.limit as i64 != 0);
        let total = total.min(i32::MAX.into()) as i32;
        voxie_contracts::contracts::common::pagination::v1::types::PaginationResponse {
            page: self.page,
            limit: self.limit,
            total,
            total_pages: pages.min(i32::MAX.into()) as i32,
            has_next: i64::from(self.page) * i64::from(self.limit) < i64::from(total),
            has_prev: self.page > 1,
        }
    }
}
pub fn cents(v: f64) -> i64 {
    (v * 100. + 0.5) as i64
}
pub fn major(v: i64) -> f64 {
    v as f64 / 100.
}
