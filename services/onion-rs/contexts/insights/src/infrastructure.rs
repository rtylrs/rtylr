use crate::{
    domain::{cents, major},
    financial::*,
};
use onion_finance_reports::{domain::Range, infrastructure::Store as Reports};
mod customer;
pub struct Store(pub sqlx::MySqlPool);
impl Store {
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
            AND status NOT IN ('paid','cancelled','void') AND amount_due>0 GROUP BY bucket").bind(b).fetch_all(&self.0).await?;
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
