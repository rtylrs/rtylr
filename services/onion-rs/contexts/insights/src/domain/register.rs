use super::{parse_date_strict, Ranking};
use crate::register::*;
use chrono::{DateTime, Days, NaiveDateTime, NaiveTime, Utc};
use chrono_tz::Tz;
use onion_pos_sessions::domain::{minor_units, CurrencyAmount as Money};
pub mod waste;
use std::collections::BTreeMap;
use std::collections::BTreeSet;

#[derive(Default)]
struct Difference {
    over: Money,
    short: Money,
    positive: i64,
    negative: i64,
    exact: i64,
}
impl Difference {
    fn add(&mut self, value: Money) {
        match value.0.cmp(&0) {
            std::cmp::Ordering::Less => {
                self.short.0 -= value.0;
                self.negative += 1
            }
            std::cmp::Ordering::Greater => {
                self.over.0 += value.0;
                self.positive += 1
            }
            _ => self.exact += 1,
        }
    }
}
fn differences(rows: BTreeMap<String, Difference>) -> Vec<DrawerCurrencyDifference> {
    rows.into_iter()
        .map(|(currency, d)| {
            let minor_units = minor_units(&currency);
            DrawerCurrencyDifference {
                currency,
                minor_units,
                over_amount: d.over.format(minor_units),
                short_amount: d.short.format(minor_units),
                net_amount: Money(d.over.0 - d.short.0).format(minor_units),
                over_count: clamp(d.positive),
                short_count: clamp(d.negative),
                exact_count: clamp(d.exact),
            }
        })
        .collect()
}
#[derive(Default)]
struct Cashier {
    name: String,
    sessions: BTreeSet<i64>,
    currencies: BTreeMap<String, Difference>,
    discrepancies: i64,
}
#[derive(Default)]
pub struct Drawers {
    sessions: BTreeSet<i64>,
    closed: BTreeSet<i64>,
    skipped: i64,
    cashiers: BTreeMap<String, Cashier>,
    totals: BTreeMap<String, Difference>,
}
impl Drawers {
    pub fn record(
        &mut self,
        session: i64,
        key: String,
        name: String,
        currency: String,
        value: Option<Money>,
        has_count_row: bool,
    ) {
        self.closed.insert(session);
        let Some(diff) = value else {
            self.skipped += i64::from(has_count_row);
            return;
        };
        self.sessions.insert(session);
        let cashier = self.cashiers.entry(key).or_default();
        if cashier.name.is_empty() {
            cashier.name = name
        }
        cashier.discrepancies += i64::from(diff.0 != 0);
        cashier.sessions.insert(session);
        cashier
            .currencies
            .entry(currency.clone())
            .or_default()
            .add(diff);
        self.totals.entry(currency).or_default().add(diff);
    }
    pub fn finish(self, w: Window, p: Ranking, open: i64) -> GetDrawerDifferencesReportResponse {
        let mut rows = self.cashiers.into_iter().collect::<Vec<_>>();
        rows.sort_by(|(ka, a), (kb, b)| {
            b.discrepancies
                .cmp(&a.discrepancies)
                .then(b.sessions.len().cmp(&a.sessions.len()))
                .then(a.name.is_empty().cmp(&b.name.is_empty()))
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
                .then(ka.cmp(kb))
        });
        let pagination = Some(Box::new(p.pagination(rows.len() as i64)));
        let cashiers = rows
            .into_iter()
            .skip(p.offset() as usize)
            .take(p.limit as usize)
            .map(|(cashier_key, c)| CashierDrawerDifference {
                cashier_key,
                is_unassigned: c.name.is_empty(),
                cashier_name: c.name,
                session_count: clamp(c.sessions.len() as i64),
                currencies: differences(c.currencies),
            })
            .collect();
        GetDrawerDifferencesReportResponse {
            from: w.from,
            to: w.to,
            timezone: w.timezone,
            counted_sessions_count: clamp(self.sessions.len() as i64),
            open_sessions_excluded: clamp(open),
            uncounted_sessions_excluded: clamp((self.closed.len() - self.sessions.len()) as i64),
            uncounted_currency_counts_excluded: clamp(self.skipped),
            totals: differences(self.totals),
            cashiers,
            pagination,
        }
    }
}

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
