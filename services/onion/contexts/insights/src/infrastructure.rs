use crate::{
    domain::{cents, major},
    financial::*,
};
use onion_finance_reports::{domain::Range, infrastructure::Store as Reports};
mod customer;
mod operations;
mod products;
mod register;
mod revenue;
mod schedules;
use voxie_contracts::contracts::insights::setting::v1::types::InsightsSettings;
pub struct Store(pub sqlx::MySqlPool);
impl Store {
    pub(crate) async fn dashboard_totals(
        &self,
        b: i64,
        start: chrono::NaiveDateTime,
        end: chrono::NaiveDateTime,
    ) -> sqlx::Result<(i64, i64, i64, i64)> {
        let (revenue,orders,customers,expenses)=sqlx::query_as("SELECT
            (SELECT CAST(COALESCE(SUM(total),0) AS DOUBLE) FROM finance_invoices WHERE business_id=? AND status='paid' AND reporting_date BETWEEN ? AND ?),
            (SELECT COUNT(*) FROM pos_orders WHERE business_id=? AND created_at BETWEEN ? AND ?),
            (SELECT COUNT(*) FROM crm_customers WHERE business_id=? AND created_at BETWEEN ? AND ?),
            CAST(COALESCE(SUM(amount),0) AS DOUBLE) FROM finance_expenses WHERE business_id=? AND status='approved' AND expense_date BETWEEN ? AND ?")
            .bind(b).bind(start.date()).bind(end.date()).bind(b).bind(start).bind(end).bind(b).bind(start).bind(end).bind(b).bind(start).bind(end).fetch_one(&self.0).await?;
        Ok((cents(revenue), orders, customers, cents(expenses)))
    }
    pub async fn settings(&self, b: i64) -> sqlx::Result<InsightsSettings> {
        use sqlx::types::Json;
        let row=sqlx::query_as::<_,(String,String,String,String,bool,Json<Option<Vec<String>>>,Json<Option<Vec<String>>>)>("SELECT default_period,default_currency,fiscal_year_start,timezone,compare_previous,dashboard_widgets,favorite_reports FROM insights_settings WHERE business_id=?").bind(b).fetch_optional(&self.0).await?;
        let Some((
            default_period,
            currency,
            fiscal_year_start,
            timezone,
            compare_previous,
            widgets,
            reports,
        )) = row
        else {
            let mut s = InsightsSettings::default();
            crate::domain::settings_defaults(&mut s);
            return Ok(s);
        };
        Ok(InsightsSettings {
            default_period,
            currency,
            fiscal_year_start,
            timezone,
            compare_previous,
            dashboard_widgets: widgets.0.unwrap_or_default(),
            favorite_reports: reports.0.unwrap_or_default(),
        })
    }
    pub async fn save_settings(&self, b: i64, s: &InsightsSettings) -> sqlx::Result<()> {
        use sqlx::types::Json;
        sqlx::query("INSERT INTO insights_settings(owner_id,business_id,default_currency,fiscal_year_start,timezone,default_period,compare_previous,dashboard_widgets,favorite_reports) VALUES(?,?,?,?,?,?,?,?,?)
            ON DUPLICATE KEY UPDATE default_currency=VALUES(default_currency),fiscal_year_start=VALUES(fiscal_year_start),timezone=VALUES(timezone),default_period=VALUES(default_period),compare_previous=VALUES(compare_previous),dashboard_widgets=VALUES(dashboard_widgets),favorite_reports=VALUES(favorite_reports)")
            .bind(b).bind(b).bind(&s.currency).bind(&s.fiscal_year_start).bind(&s.timezone).bind(&s.default_period).bind(s.compare_previous).bind(Json(&s.dashboard_widgets)).bind(Json(&s.favorite_reports)).execute(&self.0).await?;
        Ok(())
    }
    pub async fn flow(&self, b: i64, r: Range) -> sqlx::Result<GetCashFlowAnalyticsResponse> {
        let d = Reports(self.0.clone()).daily(b, r).await?;
        let trend = d
            .days
            .into_iter()
            .map(|v| CashFlowPoint {
                date: v.date,
                inflow: v.inflow,
                outflow: v.outflow,
                net: v.net,
            })
            .collect();
        Ok(GetCashFlowAnalyticsResponse {
            analytics: Some(Box::new(CashFlowAnalytics {
                inflows: d.inflows,
                outflows: d.outflows,
                net: d.net,
                trend,
            })),
        })
    }
    pub async fn expenses(&self, b: i64, r: Range) -> sqlx::Result<GetExpenseAnalyticsResponse> {
        let rows=sqlx::query_as::<_,(String,f64)>("SELECT COALESCE(c.name,'Uncategorised'),CAST(COALESCE(SUM(e.amount),0) AS DOUBLE)
            FROM finance_expenses e LEFT JOIN finance_expense_categories c ON c.id=e.category_id AND c.business_id=e.business_id
            WHERE e.business_id=? AND e.status='approved' AND e.expense_date BETWEEN ? AND ?
            GROUP BY c.id,c.name ORDER BY SUM(e.amount) DESC").bind(b).bind(r.start).bind(r.end).fetch_all(&self.0).await?;
        let total = rows.iter().map(|(_, amount)| cents(*amount)).sum::<i64>();
        let by_category = rows
            .into_iter()
            .map(|(category, value)| {
                let amount = cents(value);
                ExpenseByCategory {
                    category,
                    amount: major(amount),
                    percentage: if total > 0 {
                        amount as f64 / total as f64 * 100.
                    } else {
                        0.
                    },
                    ..Default::default()
                }
            })
            .collect();
        Ok(GetExpenseAnalyticsResponse {
            analytics: Some(Box::new(ExpenseAnalytics {
                total: major(total),
                by_category,
                ..Default::default()
            })),
        })
    }
    pub async fn aging(&self, b: i64) -> sqlx::Result<GetInvoiceAgingResponse> {
        let rows=sqlx::query_as::<_,(String,i64,f64)>("SELECT CASE WHEN DATEDIFF(CURDATE(),due_date)<=0 THEN 'current'
            WHEN DATEDIFF(CURDATE(),due_date)<=30 THEN '1-30' WHEN DATEDIFF(CURDATE(),due_date)<=60 THEN '31-60'
            WHEN DATEDIFF(CURDATE(),due_date)<=90 THEN '61-90' ELSE '90+' END AS bucket,COUNT(*),CAST(SUM(amount_due) AS DOUBLE)
            FROM finance_invoices WHERE business_id=? AND created_at>=DATE_SUB(UTC_TIMESTAMP(),INTERVAL 12 MONTH)
            AND status NOT IN ('draft','paid','cancelled','void') AND amount_due>0 GROUP BY bucket").bind(b).fetch_all(&self.0).await?;
        let total_outstanding = major(rows.iter().map(|r| cents(r.2)).sum());
        let buckets = ["current", "1-30", "31-60", "61-90", "90+"]
            .into_iter()
            .map(|label| {
                let (count, amount) = rows
                    .iter()
                    .find(|v| v.0 == label)
                    .map(|v| (v.1 as i32, major(cents(v.2))))
                    .unwrap_or_default();
                InvoiceAgingBucket {
                    bucket: label.into(),
                    count,
                    amount,
                }
            })
            .collect();
        Ok(GetInvoiceAgingResponse {
            aging: Some(Box::new(InvoiceAging {
                total_outstanding,
                buckets,
            })),
        })
    }
}
