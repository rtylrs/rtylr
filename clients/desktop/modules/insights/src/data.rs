//! Pure Insights logic: the date range the web sends, money in minor or major
//! units as each endpoint returns it, and the Overview's service cards.

use rtylr_core::format;

/// Days since 1970-01-01 for a proleptic Gregorian date.
pub fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let m = m as i64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

pub fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (
        if m <= 2 {
            yoe + era * 400 + 1
        } else {
            yoe + era * 400
        },
        m,
        d,
    )
}

fn iso(days: i64) -> String {
    let (y, m, d) = civil_from_days(days);
    format!("{y:04}-{m:02}-{d:02}")
}

/// The `{from, to}` the web sends when the page has no range picked: the 30
/// days up to today, as local calendar days (rtylr#1201).
pub fn default_range(today: (i64, u32, u32)) -> (String, String) {
    let t = days_from_civil(today.0, today.1, today.2);
    (iso(t - 30), iso(t))
}

pub fn today_civil() -> (i64, u32, u32) {
    let d = format::today();
    (d.year() as i64, d.month() as u32, d.day() as u32)
}

/// The `period` query the Insights services take: `from,to`.
pub fn period() -> String {
    let (from, to) = default_range(today_civil());
    format!("{from},{to}")
}

/// Mirrors the web's `minorToMajor`: JPY has no minor unit, everything else
/// counts in hundredths.
pub fn minor_to_major(amount: i64, currency: &str) -> f64 {
    if currency.eq_ignore_ascii_case("JPY") {
        amount as f64
    } else {
        amount as f64 / 100.0
    }
}

pub fn money_minor(amount: i64, currency: &str) -> String {
    format::money(minor_to_major(amount, currency), currency)
}

pub fn money_major(amount: f64, currency: &str) -> String {
    format::money(amount, currency)
}

/// `+5.5%` / `-3.2%`, one decimal, as the web's `formatPercent`.
pub fn signed_percent(value: f64) -> String {
    let v = if value.is_finite() { value } else { 0.0 };
    let sign = if v >= 0.0 { "+" } else { "" };
    format!("{sign}{}%", format::number(v, 1))
}

/// Minutes as hours with at most one decimal: 2070 → `34.5`, 2400 → `40`.
pub fn hours(minutes: i64) -> String {
    let h = minutes as f64 / 60.0;
    if (h * 10.0).round() % 10.0 == 0.0 {
        format::number(h, 0)
    } else {
        format::number(h, 1)
    }
}

pub fn count(n: i64) -> String {
    format::number(n as f64, 0)
}

/// What the Overview's "Sales, projects and invoices" section needs.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ServiceInputs {
    pub sales: Option<Sales>,
    pub work_total: i64,
    pub work_done: i64,
    pub work_overdue: i64,
    pub hours_logged: Option<(i64, f64, i64)>,
    /// Invoice aging buckets as `(bucket, amount)` in major units.
    pub aging: Vec<(String, f64)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sales {
    pub open_pipeline: i64,
    pub open_deals: i64,
    pub won: i64,
    pub won_delta: f64,
    pub recent_won_deals: i64,
    pub mrr: i64,
    pub mrr_delta: f64,
    pub active_contracts: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServiceCard {
    OpenPipeline,
    WonThisMonth,
    RecurringRevenue,
    TasksDone,
    OverdueTasks,
    HoursLogged,
    UnpaidInvoices,
    OverdueInvoices,
}

impl ServiceInputs {
    pub fn has_sales(&self) -> bool {
        self.sales
            .as_ref()
            .is_some_and(|s| s.open_deals > 0 || s.recent_won_deals > 0)
    }

    pub fn has_contracts(&self) -> bool {
        self.sales.as_ref().is_some_and(|s| s.active_contracts > 0)
    }

    pub fn has_hours(&self) -> bool {
        self.hours_logged
            .is_some_and(|(logged, _, prior)| logged > 0 || prior > 0)
    }

    pub fn unpaid(&self) -> f64 {
        self.aging.iter().map(|(_, a)| a).sum()
    }

    pub fn overdue(&self) -> f64 {
        self.aging
            .iter()
            .filter(|(b, _)| b != "current")
            .map(|(_, a)| a)
            .sum()
    }

    /// The cards to show, in the web's order; each only when it has data.
    pub fn cards(&self) -> Vec<ServiceCard> {
        use ServiceCard::*;
        let mut out = vec![];
        if self.has_sales() {
            out.extend([OpenPipeline, WonThisMonth]);
        }
        if self.has_contracts() {
            out.push(RecurringRevenue);
        }
        if self.work_total > 0 {
            out.extend([TasksDone, OverdueTasks]);
        }
        if self.has_hours() {
            out.push(HoursLogged);
        }
        if self.unpaid() > 0.0 {
            out.extend([UnpaidInvoices, OverdueInvoices]);
        }
        out
    }

    /// No KPI, task, deal, contract, hour or unpaid invoice: the Overview's
    /// empty state. A service business without POS orders is not empty.
    pub fn is_empty(&self, revenue: i64, customers: i64, orders: i64) -> bool {
        revenue == 0
            && customers == 0
            && orders == 0
            && self.work_total == 0
            && self.unpaid() == 0.0
            && !self.has_sales()
            && !self.has_contracts()
            && !self.has_hours()
    }
}

/// The last `n` points of a series, for the revenue sparkline.
pub fn tail<T: Clone>(points: &[T], n: usize) -> Vec<T> {
    points[points.len().saturating_sub(n)..].to_vec()
}

/// A rounded, clamped progress percentage for a bar.
pub fn progress(pct: f64) -> u32 {
    if pct.is_finite() {
        pct.round().clamp(0.0, 100.0) as u32
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::{
        days_from_civil, default_range, hours, minor_to_major, progress, tail, Sales, ServiceCard,
        ServiceInputs,
    };

    #[test]
    fn default_range_is_thirty_local_days_up_to_today() {
        assert_eq!(
            default_range((2026, 6, 1)),
            ("2026-05-02".into(), "2026-06-01".into())
        );
        assert_eq!(
            default_range((2026, 3, 1)),
            ("2026-01-30".into(), "2026-03-01".into())
        );
        assert_eq!(
            default_range((2024, 3, 1)),
            ("2024-01-31".into(), "2024-03-01".into())
        );
        assert_eq!(days_from_civil(1970, 1, 1), 0);
    }

    #[test]
    fn money_units_follow_the_web() {
        assert_eq!(minor_to_major(1050, "USD"), 10.5);
        assert_eq!(minor_to_major(500, "jpy"), 500.0);
    }

    #[test]
    fn hours_drop_a_zero_decimal() {
        rtylr_core::i18n::set_language(rtylr_core::Language::En);
        assert_eq!(hours(2070), "34.5");
        assert_eq!(hours(2400), "40");
    }

    #[test]
    fn service_cards_only_show_with_data() {
        let mut s = ServiceInputs::default();
        assert!(s.cards().is_empty());
        assert!(s.is_empty(0, 0, 0));
        s.aging = vec![("current".into(), 100.0), ("31-60".into(), 40.0)];
        assert_eq!(
            s.cards(),
            vec![ServiceCard::UnpaidInvoices, ServiceCard::OverdueInvoices]
        );
        assert_eq!(s.overdue(), 40.0);
        assert!(!s.is_empty(0, 0, 0));
        let s = ServiceInputs {
            sales: Some(Sales {
                open_deals: 2,
                active_contracts: 0,
                ..Default::default()
            }),
            work_total: 3,
            hours_logged: Some((0, 0.0, 30)),
            ..Default::default()
        };
        assert_eq!(
            s.cards(),
            vec![
                ServiceCard::OpenPipeline,
                ServiceCard::WonThisMonth,
                ServiceCard::TasksDone,
                ServiceCard::OverdueTasks,
                ServiceCard::HoursLogged
            ]
        );
    }

    #[test]
    fn sparkline_takes_the_latest_points_and_progress_clamps() {
        assert_eq!(tail(&[1, 2, 3, 4], 2), vec![3, 4]);
        assert_eq!(tail(&[1], 12), vec![1]);
        assert_eq!(progress(140.2), 100);
        assert_eq!(progress(-3.0), 0);
        assert_eq!(progress(f64::NAN), 0);
    }
}
