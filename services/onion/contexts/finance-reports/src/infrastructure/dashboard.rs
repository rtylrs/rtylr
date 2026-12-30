use super::Store;
use crate::domain::Range;
use chrono::{Months, NaiveDate};
use voxie_contracts::contracts::finance::dashboard::v1::types::*;

impl Store {
    async fn monthly(
        &self,
        b: i64,
        sql: &'static str,
        [today, start, end]: [NaiveDate; 3],
    ) -> sqlx::Result<Vec<(String, f64, f64)>> {
        sqlx::query_as(sql)
            .bind(today)
            .bind(b)
            .bind(start)
            .bind(end)
            .fetch_all(&self.0)
            .await
    }
    pub async fn dashboard(
        &self,
        b: i64,
        today: NaiveDate,
    ) -> sqlx::Result<GetFinanceDashboardResponse> {
        let month = Range::new("month".into(), &today.to_string());
        let start = month.start - Months::new(5);
        let mut monthly: Vec<_> = (0..6)
            .map(|n| DashboardMonth {
                month: (start + Months::new(n)).format("%Y-%m").to_string(),
                ..Default::default()
            })
            .collect();
        // reporting_date equals paid_date whenever it is set, and is the indexed one.
        let invoiced = self.monthly(
            b,
            "SELECT DATE_FORMAT(reporting_date,'%Y-%m') month_key,CAST(COALESCE(SUM(total),0) AS DOUBLE),CAST(COALESCE(SUM(IF(reporting_date<=?,total,0)),0) AS DOUBLE) FROM finance_invoices WHERE business_id=? AND status='paid' AND paid_date IS NOT NULL AND reporting_date BETWEEN ? AND ? GROUP BY month_key",
            [today, start, month.end],
        );
        let spent = self.monthly(
            b,
            "SELECT DATE_FORMAT(expense_date,'%Y-%m') month_key,CAST(COALESCE(SUM(amount),0) AS DOUBLE),CAST(COALESCE(SUM(IF(expense_date<=?,amount,0)),0) AS DOUBLE) FROM finance_expenses WHERE business_id=? AND status='approved' AND expense_date BETWEEN ? AND ? GROUP BY month_key",
            [today, start, month.end],
        );
        let pending = async {
            sqlx::query_as::<_,(f64,i64)>("SELECT CAST(COALESCE(SUM(CASE WHEN source_type IS NOT NULL AND currency=original_currency THEN 0 ELSE amount END),0) AS DOUBLE),COUNT(*) FROM finance_expenses WHERE business_id=? AND status='pending' AND expense_date BETWEEN '1000-01-01' AND '9999-12-31'").bind(b).fetch_one(&self.0).await
        };
        let receivable = async {
            sqlx::query_as::<_,(f64,f64,i64)>("SELECT CAST(COALESCE(SUM(IF(status IN ('sent','viewed','partial','overdue'),amount_due,0)),0) AS DOUBLE),
            CAST(COALESCE(SUM(IF(status IN ('sent','viewed','partial','overdue') AND due_date<? AND amount_due>0,amount_due,0)),0) AS DOUBLE),
            COUNT(IF(due_date<? AND amount_due>0,1,NULL)) FROM finance_invoices WHERE business_id=? AND status IN ('sent','viewed','partial','overdue')").bind(today).bind(today).bind(b).fetch_one(&self.0).await
        };
        let overdue = async {
            sqlx::query_as::<_,(i64,String,String,f64,NaiveDate)>("SELECT id,invoice_number,client_name,CAST(COALESCE(amount_due,0) AS DOUBLE),due_date FROM finance_invoices WHERE business_id=? AND status IN ('sent','viewed','partial','overdue') AND amount_due>0 AND due_date<? ORDER BY due_date,id LIMIT 5").bind(b).bind(today).fetch_all(&self.0).await
        };
        let activity = async {
            sqlx::query_as::<_,(String,i64,String,f64,NaiveDate,String)>("(SELECT 'expense' kind,id,description,CAST(amount AS DOUBLE),expense_date activity_date,status FROM finance_expenses WHERE business_id=? AND status<>'rejected' ORDER BY expense_date DESC,id DESC LIMIT 8)
            UNION ALL (SELECT 'payment',id,CONCAT_WS(' · ',invoice_number,NULLIF(client_name,'')),CAST(COALESCE(total,0) AS DOUBLE),paid_date,'' FROM finance_invoices WHERE business_id=? AND status='paid' AND paid_date IS NOT NULL ORDER BY reporting_date DESC,id DESC LIMIT 8)
            ORDER BY activity_date DESC,kind,id DESC LIMIT 8").bind(b).bind(b).fetch_all(&self.0).await
        };
        let mut total_revenue_mtd = 0.;
        let mut total_expenses_mtd = 0.;
        let (
            invoiced,
            spent,
            (pending_expenses, pending_expense_count),
            (total_receivable, overdue_amount, overdue_invoice_count),
            overdue,
            activity,
        ) = tokio::try_join!(invoiced, spent, pending, receivable, overdue, activity)?;
        for (index, row) in monthly.iter_mut().enumerate() {
            if let Some((_, total, mtd)) = invoiced.iter().find(|r| r.0 == row.month) {
                row.revenue = *total;
                if index == 5 {
                    total_revenue_mtd = *mtd
                }
            }
            if let Some((_, total, mtd)) = spent.iter().find(|r| r.0 == row.month) {
                row.expenses = *total;
                if index == 5 {
                    total_expenses_mtd = *mtd
                }
            }
        }
        let overdue_invoices = overdue
            .into_iter()
            .map(
                |(id, invoice_number, client_name, amount_due, due)| DashboardOverdueInvoice {
                    id,
                    invoice_number,
                    client_name,
                    amount_due,
                    days_overdue: (today - due).num_days(),
                },
            )
            .collect();
        let recent_activity = activity
            .into_iter()
            .map(
                |(kind, id, description, amount, date, status)| DashboardActivity {
                    kind,
                    id,
                    description,
                    amount,
                    date: date.to_string(),
                    status,
                },
            )
            .collect();
        Ok(GetFinanceDashboardResponse {
            total_revenue_mtd,
            total_receivable,
            overdue_amount,
            total_expenses_mtd,
            net_profit_mtd: total_revenue_mtd - total_expenses_mtd,
            pending_expenses,
            pending_expense_count,
            monthly,
            recent_activity,
            overdue_invoices,
            overdue_invoice_count,
        })
    }
}
