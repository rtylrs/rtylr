use super::{parse_date_strict, Ranking};
use crate::register::*;
use chrono::{DateTime, Days, NaiveDateTime, NaiveTime, Utc};
use chrono_tz::Tz;
use onion_pos_sessions::domain::{minor_units, CurrencyAmount as Money};
use std::collections::BTreeMap;

pub struct Window {
    pub start: NaiveDateTime,
    pub end: NaiveDateTime,
    pub from: String,
    pub to: String,
    pub timezone: String,
    pub base: String,
    pub location: Option<i64>,
}
impl Window {
    pub fn new(
        now: DateTime<Utc>,
        zone: &str,
        base: String,
        location: Option<i64>,
        from: &str,
        to: &str,
    ) -> Option<Self> {
        let tz = zone.trim().parse::<Tz>().unwrap_or(Tz::UTC);
        let last = if to.trim().is_empty() {
            now.with_timezone(&tz).date_naive()
        } else {
            parse_date_strict(to.trim())?
        };
        let first = if from.trim().is_empty() {
            last.checked_sub_days(Days::new(30))?
        } else {
            parse_date_strict(from.trim())?
        };
        if first > last {
            return None;
        }
        let midnight = |d: chrono::NaiveDate| {
            d.and_time(NaiveTime::MIN)
                .and_local_timezone(tz)
                .earliest()
                .map(|t| t.naive_utc())
        };
        Some(Self {
            start: midnight(first)?,
            end: midnight(last.succ_opt()?)?,
            from: first.to_string(),
            to: last.to_string(),
            timezone: tz.name().into(),
            base,
            location,
        })
    }
}
type Totals = BTreeMap<String, Money>;
fn amounts(t: Totals) -> Vec<CurrencyAmount> {
    t.into_iter()
        .map(|(currency, value)| {
            let minor_units = minor_units(&currency);
            CurrencyAmount {
                amount: value.format(minor_units),
                currency,
                minor_units,
            }
        })
        .collect()
}
pub struct Bucket {
    pub key: String,
    pub label: String,
    pub currency: String,
    pub base_currency: String,
    pub count: i64,
    pub missing: i64,
    pub amount: Money,
    pub base_amount: Money,
}
#[derive(Default)]
struct Sum {
    count: i64,
    missing: i64,
    totals: Totals,
    base: Totals,
}
impl Sum {
    fn add(&mut self, b: &Bucket) {
        self.count += b.count;
        self.missing += b.missing;
        self.totals.entry(b.currency.clone()).or_default().0 += b.amount.0;
        if b.count > b.missing {
            self.base.entry(b.base_currency.clone()).or_default().0 += b.base_amount.0
        }
    }
}
fn clamp(n: i64) -> i32 {
    n.min(i32::MAX.into()) as i32
}
pub fn cash_out(
    w: Window,
    group_by: String,
    page: Ranking,
    rows: Vec<Bucket>,
) -> GetCashOutReportResponse {
    let mut overall = Sum::default();
    let mut groups = BTreeMap::new();
    for mut row in rows {
        if row.currency.is_empty() {
            row.currency = w.base.clone()
        }
        if row.base_currency.is_empty() {
            row.base_currency = w.base.clone()
        }
        if row.label.is_empty() {
            row.key = if group_by == "type" { "unknown" } else { "0" }.into()
        }
        overall.add(&row);
        groups
            .entry(row.key.clone())
            .or_insert_with(|| (row.label.clone(), Sum::default()))
            .1
            .add(&row);
    }
    let mut rows = groups.into_iter().collect::<Vec<_>>();
    rows.sort_by(|(ka, (a, x)), (kb, (b, y))| {
        y.base
            .get(&w.base)
            .cmp(&x.base.get(&w.base))
            .then(y.count.cmp(&x.count))
            .then(a.is_empty().cmp(&b.is_empty()))
            .then_with(|| a.to_lowercase().cmp(&b.to_lowercase()))
            .then(ka.cmp(kb))
    });
    let pagination = Some(Box::new(page.pagination(rows.len() as i64)));
    let groups = rows
        .into_iter()
        .skip(page.offset() as usize)
        .take(page.limit as usize)
        .map(|(key, (label, s))| CashOutGroup {
            key,
            is_unassigned: label.is_empty(),
            label,
            entry_count: clamp(s.count),
            missing_base_amount_count: clamp(s.missing),
            totals: amounts(s.totals),
            base_totals: amounts(s.base),
        })
        .collect();
    GetCashOutReportResponse {
        from: w.from,
        to: w.to,
        timezone: w.timezone,
        group_by,
        entry_count: clamp(overall.count),
        missing_base_amount_count: clamp(overall.missing),
        totals: amounts(overall.totals),
        base_totals: amounts(overall.base),
        groups,
        pagination,
    }
}
