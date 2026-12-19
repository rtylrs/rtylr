use chrono::{Datelike, Months, NaiveDate, Utc};
pub const ZERO: &str = "0001-01-01T00:00:00Z";
pub struct Range {
    pub period: String,
    pub start: NaiveDate,
    pub end: NaiveDate,
}
impl Range {
    pub fn new(period: String, date: &str) -> Self {
        let period = if period.is_empty() {
            "month".into()
        } else {
            period
        };
        let anchor = NaiveDate::parse_from_str(date, "%Y-%m-%d")
            .ok()
            .filter(|d| date.len() == 10 && d.to_string() == date && date != "0001-01-01")
            .unwrap_or_else(|| Utc::now().date_naive());
        let months = match period.as_str() {
            "year" => 12,
            "quarter" => 3,
            _ => 1,
        };
        let start = anchor
            .with_day(1)
            .unwrap()
            .with_month0(anchor.month0() / months * months)
            .unwrap();
        Self {
            period,
            start,
            end: (start + Months::new(months)).pred_opt().unwrap(),
        }
    }
}
