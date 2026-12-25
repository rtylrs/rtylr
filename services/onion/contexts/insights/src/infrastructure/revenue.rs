use super::{
    major,
    sales::{missing_sources, Revenue, Source},
    Range, Store,
};
use crate::domain::span::Span;
use chrono::{DateTime, Datelike, Days, NaiveDate, Utc};
use std::collections::BTreeMap;
use voxie_contracts::contracts::insights::revenue::v1::types::*;
pub(super) fn by_day(revenue: &Revenue) -> BTreeMap<NaiveDate, i64> {
    let mut days = BTreeMap::new();
    for ((day, _), amount) in &revenue.amounts {
        *days.entry(*day).or_default() += amount;
    }
    days
}
impl Store {
    pub async fn overview(&self, b: i64, r: Range) -> sqlx::Result<GetRevenueOverviewResponse> {
        let locale = self.locale(b).await?;
        let revenue = self.revenue(b, Span::range(&r, locale.tz), &locale).await?;
        let days = by_day(&revenue);
        let trend = r
            .start
            .iter_days()
            .take_while(|day| *day <= r.end)
            .map(|day| RevenuePoint {
                date: day.to_string(),
                amount: major(days.get(&day).copied().unwrap_or_default()),
            })
            .collect();
        Ok(GetRevenueOverviewResponse {
            overview: Some(Box::new(RevenueOverview {
                total: major(revenue.total()),
                change: 0.,
                trend,
            })),
            missing_sources: missing_sources(&[&revenue]),
        })
    }
    pub async fn apps(&self, b: i64, now: DateTime<Utc>) -> sqlx::Result<GetRevenueByAppResponse> {
        let locale = self.locale(b).await?;
        let [month, _] = Span::month_to_date(now, locale.tz);
        let revenue = self.revenue(b, month, &locale).await?;
        let total = revenue.total();
        let apps = [
            ("pos", Some(Source::Pos)),
            ("finance", Some(Source::Invoices)),
            ("erp", Some(Source::Store)),
            ("crm", None),
        ]
        .into_iter()
        .map(|(app, source)| {
            let amount = revenue
                .amounts
                .iter()
                .filter(|((_, s), _)| Some(*s) == source)
                .map(|(_, v)| v)
                .sum::<i64>();
            RevenueByApp {
                app: app.into(),
                amount: major(amount),
                percentage: if total > 0 {
                    amount as f64 / total as f64 * 100.
                } else {
                    0.
                },
            }
        })
        .collect();
        Ok(GetRevenueByAppResponse {
            apps,
            missing_sources: missing_sources(&[&revenue]),
        })
    }
    pub async fn compare(
        &self,
        b: i64,
        r: Range,
        annual: bool,
        label: String,
    ) -> sqlx::Result<GetRevenueComparisonResponse> {
        // The legacy AddDate normalizes a leap day into March of the preceding year.
        let prior = |d: NaiveDate| {
            d.with_year(d.year() - 1)
                .unwrap_or_else(|| d.succ_opt().unwrap().with_year(d.year() - 1).unwrap())
        };
        let (start, end) = if annual {
            (prior(r.start), prior(r.end))
        } else {
            let end = r.start - Days::new(1);
            (end - (r.end - r.start), end)
        };
        let locale = self.locale(b).await?;
        let (current, previous) = tokio::try_join!(
            self.revenue(b, Span::range(&r, locale.tz), &locale),
            self.revenue(b, Span::days(start, end, locale.tz), &locale)
        )?;
        let missing_sources = missing_sources(&[&current, &previous]);
        let (current, previous) = (current.total(), previous.total());
        let change = if previous > 0 {
            (current - previous) as f64 / previous as f64 * 100.
        } else {
            0.
        };
        Ok(GetRevenueComparisonResponse {
            comparisons: vec![RevenueComparison {
                period: if label.is_empty() {
                    "current".into()
                } else {
                    label
                },
                current: major(current),
                previous: major(previous),
                change,
            }],
            missing_sources,
        })
    }
}
