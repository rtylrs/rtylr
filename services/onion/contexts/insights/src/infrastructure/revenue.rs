use super::{cents, major, Range, Store};
use chrono::{Datelike, Days, NaiveDate, NaiveDateTime};
use voxie_contracts::contracts::insights::revenue::v1::types::*;
impl Store {
    pub async fn overview(&self, b: i64, r: Range) -> sqlx::Result<GetRevenueOverviewResponse> {
        let daily = super::Reports(self.0.clone()).daily(b, r).await?;
        let trend = daily
            .days
            .into_iter()
            .map(|d| RevenuePoint {
                date: d.date,
                amount: d.inflow,
            })
            .collect();
        Ok(GetRevenueOverviewResponse {
            overview: Some(Box::new(RevenueOverview {
                total: daily.inflows,
                change: 0.,
                trend,
            })),
        })
    }
    pub async fn apps(&self, b: i64, now: NaiveDateTime) -> sqlx::Result<GetRevenueByAppResponse> {
        let start = Range::new("month".into(), &now.date().to_string()).start;
        let pos = async {
            sqlx::query_scalar::<_,f64>("SELECT CAST(COALESCE(SUM(net),0) AS DOUBLE) FROM
            (SELECT GREATEST(o.total-COALESCE(SUM(r.amount),0),0) net FROM pos_orders o
            LEFT JOIN pos_refunds r ON r.order_id=o.id AND r.business_id=o.business_id
            WHERE o.business_id=? AND o.payment_status IN ('paid','refunded') AND o.paid_at BETWEEN ? AND ? GROUP BY o.id,o.total) orders")
            .bind(b).bind(start).bind(now).fetch_one(&self.0).await
        };
        let finance = async {
            sqlx::query_scalar::<_,f64>("SELECT CAST(COALESCE(SUM(total),0) AS DOUBLE) FROM finance_invoices WHERE business_id=? AND status='paid' AND reporting_date BETWEEN ? AND ?").bind(b).bind(start).bind(now).fetch_one(&self.0).await
        };
        let (pos, finance) = tokio::try_join!(pos, finance)?;
        let total = cents(pos) + cents(finance);
        let apps = [
            ("pos", cents(pos)),
            ("finance", cents(finance)),
            ("erp", 0),
            ("crm", 0),
        ]
        .into_iter()
        .map(|(app, v)| RevenueByApp {
            app: app.into(),
            amount: major(v),
            percentage: if total > 0 {
                v as f64 / total as f64 * 100.
            } else {
                0.
            },
        })
        .collect();
        Ok(GetRevenueByAppResponse { apps })
    }
    async fn paid(&self, b: i64, start: NaiveDate, end: NaiveDate) -> sqlx::Result<i64> {
        sqlx::query_scalar("SELECT CAST(COALESCE(SUM(total),0) AS DOUBLE) FROM finance_invoices WHERE business_id=? AND status='paid' AND reporting_date BETWEEN ? AND ?").bind(b).bind(start).bind(end).fetch_one(&self.0).await.map(cents)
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
        let (current, previous) =
            tokio::try_join!(self.paid(b, r.start, r.end), self.paid(b, start, end))?;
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
        })
    }
}
