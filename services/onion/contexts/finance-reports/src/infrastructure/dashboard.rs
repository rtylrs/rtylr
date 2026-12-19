use super::Store;
use crate::domain::Range;
use chrono::{Months, NaiveDate};
use voxie_contracts::contracts::finance::dashboard::v1::types::*;

impl Store {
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
        let mut total_revenue_mtd = 0.;
        let mut total_expenses_mtd = 0.;
        for (invoice, table, date, amount, status) in [
            (true, "finance_invoices", "paid_date", "total", "paid"),
            (
                false,
                "finance_expenses",
                "expense_date",
                "amount",
                "approved",
            ),
        ] {
            let sql=format!("SELECT DATE_FORMAT({date},'%Y-%m'),CAST(COALESCE(SUM({amount}),0) AS DOUBLE),CAST(COALESCE(SUM(IF({date}<=?,{amount},0)),0) AS DOUBLE) FROM {table} WHERE business_id=? AND status=? AND {date} BETWEEN ? AND ? GROUP BY DATE_FORMAT({date},'%Y-%m')");
            for (key, total, mtd) in sqlx::query_as::<_, (String, f64, f64)>(&sql)
                .bind(today)
                .bind(b)
                .bind(status)
                .bind(start)
                .bind(month.end)
                .fetch_all(&self.0)
                .await?
            {
                if let Some((index, row)) =
                    monthly.iter_mut().enumerate().find(|(_, m)| m.month == key)
                {
                    if invoice {
                        row.revenue = total;
                        if index == 5 {
                            total_revenue_mtd = mtd
                        }
                    } else {
                        row.expenses = total;
                        if index == 5 {
                            total_expenses_mtd = mtd
                        }
                    }
                }
            }
        }
        let (pending_expenses,pending_expense_count)=sqlx::query_as::<_,(f64,i64)>("SELECT CAST(COALESCE(SUM(CASE WHEN source_type IS NOT NULL AND currency=original_currency THEN 0 ELSE amount END),0) AS DOUBLE),COUNT(*) FROM finance_expenses WHERE business_id=? AND status='pending' AND expense_date BETWEEN '1000-01-01' AND '9999-12-31'").bind(b).fetch_one(&self.0).await?;
        let (total_receivable,overdue_amount,overdue_invoice_count)=sqlx::query_as::<_,(f64,f64,i64)>("SELECT CAST(COALESCE(SUM(IF(status IN ('sent','viewed','partial','overdue'),amount_due,0)),0) AS DOUBLE),
            CAST(COALESCE(SUM(IF(status IN ('sent','viewed','partial','overdue') AND due_date<CURRENT_DATE AND amount_due>0,amount_due,0)),0) AS DOUBLE),
            COUNT(IF(status NOT IN ('paid','void','draft') AND due_date<?,1,NULL)) FROM finance_invoices WHERE business_id=?").bind(today).bind(b).fetch_one(&self.0).await?;
        let overdue_invoices=sqlx::query_as::<_,(i64,String,String,f64,NaiveDate)>("SELECT id,invoice_number,client_name,CAST(COALESCE(amount_due,0) AS DOUBLE),due_date FROM finance_invoices WHERE business_id=? AND status NOT IN ('paid','void','draft') AND due_date<? ORDER BY due_date,id LIMIT 5").bind(b).bind(today).fetch_all(&self.0).await?.into_iter().map(|(id,invoice_number,client_name,amount_due,due)|DashboardOverdueInvoice{id,invoice_number,client_name,amount_due,days_overdue:(today-due).num_days()}).collect();
        let recent_activity=sqlx::query_as::<_,(String,i64,String,f64,NaiveDate,String)>("(SELECT 'expense' kind,id,description,CAST(amount AS DOUBLE),expense_date activity_date,status FROM finance_expenses WHERE business_id=? AND status<>'rejected' ORDER BY expense_date DESC,id DESC LIMIT 8)
            UNION ALL (SELECT 'payment',id,CONCAT_WS(' · ',invoice_number,NULLIF(client_name,'')),CAST(COALESCE(total,0) AS DOUBLE),paid_date,'' FROM finance_invoices WHERE business_id=? AND status='paid' AND paid_date IS NOT NULL ORDER BY paid_date DESC,id DESC LIMIT 8)
            ORDER BY activity_date DESC,kind,id DESC LIMIT 8").bind(b).bind(b).fetch_all(&self.0).await?.into_iter().map(|(kind,id,description,amount,date,status)|DashboardActivity{kind,id,description,amount,date:date.to_string(),status}).collect();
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
