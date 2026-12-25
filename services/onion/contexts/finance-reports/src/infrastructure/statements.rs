use super::Store;
use crate::domain::Range;
use chrono::NaiveDate;
use std::collections::HashMap;
use voxie_contracts::contracts::finance::statement::v1::types::*;
impl Store {
    async fn currency(&self, b: i64) -> sqlx::Result<Option<String>> {
        sqlx::query_scalar("SELECT COALESCE(NULLIF(UPPER(TRIM(currency)),''),'USD') FROM businesses WHERE id=? AND is_active=TRUE").bind(b).fetch_optional(&self.0).await
    }
    pub async fn sheet(&self, b: i64, date: NaiveDate) -> sqlx::Result<GetBalanceSheetResponse> {
        let mut result = GetBalanceSheetResponse {
            as_of: date.to_string(),
            ..Default::default()
        };
        let Some(code) = self.currency(b).await? else {
            return Ok(result);
        };
        // Receivable counts what clients owe: an invoice once sent and until it
        // is paid, as the Finance dashboard and Insights' Unpaid count it. A
        // draft is not owed until it is sent.
        let totals = async {
            sqlx::query_as::<_,(f64,f64,f64,f64)>("SELECT
        (SELECT CAST(COALESCE(SUM(balance),0) AS DOUBLE) FROM finance_bank_accounts WHERE business_id=? AND COALESCE(NULLIF(currency,''),'USD')=?),
        (SELECT CAST(COALESCE(SUM(amount_due),0) AS DOUBLE) FROM finance_invoices WHERE business_id=? AND COALESCE(NULLIF(currency,''),'USD')=? AND status IN ('sent','viewed','partial','overdue') AND amount_due>0),
        (SELECT CAST(COALESCE(SUM(amount),0) AS DOUBLE) FROM finance_bills WHERE business_id=? AND COALESCE(NULLIF(currency,''),'USD')=? AND status IN ('pending','overdue')),
        (SELECT CAST(COALESCE(SUM(l.credit-l.debit),0) AS DOUBLE) FROM finance_journal_lines l JOIN finance_journal_entries e ON e.id=l.entry_id JOIN finance_accounts a ON a.id=l.account_id AND a.business_id=e.business_id WHERE e.business_id=? AND e.status='posted' AND e.date<=? AND a.type IN ('revenue','expense') AND COALESCE(NULLIF(a.currency,''),'USD')=? AND a.is_active)")
        .bind(b).bind(&code).bind(b).bind(&code).bind(b).bind(&code).bind(b).bind(date).bind(&code).fetch_one(&self.0).await
        };
        let lines = async {
            sqlx::query_as::<_,(i64,String,String,String,f64)>("SELECT a.id,COALESCE(a.code,''),a.name,a.type,CAST(COALESCE(a.balance,0)+IF(a.type='asset',1,-1)*(COALESCE(p.debit,0)-COALESCE(p.credit,0)) AS DOUBLE)
        FROM finance_accounts a LEFT JOIN (SELECT l.account_id,SUM(l.debit) debit,SUM(l.credit) credit FROM finance_journal_lines l JOIN finance_journal_entries e ON e.id=l.entry_id WHERE e.business_id=? AND e.status='posted' AND e.date<=? GROUP BY l.account_id) p ON p.account_id=a.id WHERE a.business_id=? AND a.type IN ('asset','liability','equity') AND COALESCE(NULLIF(a.currency,''),'USD')=? AND a.is_active ORDER BY a.type,a.code,a.name,a.id").bind(b).bind(date).bind(b).bind(&code).fetch_all(&self.0).await
        };
        let ((cash, receivable, payable, net), rows) = tokio::try_join!(totals, lines)?;
        result.cash_balance = cash;
        result.accounts_receivable = receivable;
        result.accounts_payable = payable;
        result.net_income = net;
        result.total_equity = net;
        for (account_id, code, name, kind, amount) in rows {
            if amount == 0. {
                continue;
            }
            match kind.as_str() {
                "asset" => result.total_assets += amount,
                "liability" => result.total_liabilities += amount,
                _ => result.total_equity += amount,
            }
            result.lines.push(BalanceSheetLine {
                account_id,
                code,
                name,
                r#type: kind,
                amount,
            });
        }
        Ok(result)
    }
    pub async fn flow(&self, b: i64, r: Range) -> sqlx::Result<GetCashFlowResponse> {
        let code = self.currency(b).await?;
        let (operating_inflow,operating_outflow)=sqlx::query_as::<_,(f64,f64)>("SELECT
        (SELECT CAST(COALESCE(SUM(amount),0) AS DOUBLE) FROM finance_payments WHERE business_id=? AND payment_date BETWEEN ? AND ? AND COALESCE(NULLIF(currency,''),'USD')=?),
        (SELECT CAST(COALESCE(SUM(amount),0) AS DOUBLE) FROM finance_expenses WHERE business_id=? AND expense_date BETWEEN ? AND ? AND status='approved' AND COALESCE(NULLIF(currency,''),'USD')=?)").bind(b).bind(r.start).bind(r.end).bind(&code).bind(b).bind(r.start).bind(r.end).bind(&code).fetch_one(&self.0).await?;
        let net_operating = operating_inflow - operating_outflow;
        Ok(GetCashFlowResponse {
            period: r.period,
            operating_inflow,
            operating_outflow,
            net_operating,
            net_cash_flow: net_operating,
        })
    }
    pub async fn daily(&self, b: i64, r: Range) -> sqlx::Result<GetDailyCashFlowResponse> {
        // The daily contract uses invoice reporting dates, unlike payment-based cash flow.
        let rows=sqlx::query_as::<_,(NaiveDate,f64,f64)>("SELECT d,CAST(SUM(incoming) AS DOUBLE),CAST(SUM(outgoing) AS DOUBLE) FROM (
        SELECT reporting_date d,COALESCE(SUM(total),0) incoming,0 outgoing FROM finance_invoices WHERE business_id=? AND status='paid' AND reporting_date BETWEEN ? AND ? GROUP BY reporting_date
        UNION ALL SELECT expense_date,0,COALESCE(SUM(amount),0) FROM finance_expenses WHERE business_id=? AND status='approved' AND expense_date BETWEEN ? AND ? GROUP BY expense_date) t GROUP BY d").bind(b).bind(r.start).bind(r.end).bind(b).bind(r.start).bind(r.end).fetch_all(&self.0).await?;
        let cents = |v: f64| (v * 100. + 0.5) as i64;
        let major = |n: i64| n as f64 / 100.;
        let amounts = rows
            .into_iter()
            .map(|(d, i, o)| (d, (cents(i), cents(o))))
            .collect::<HashMap<_, _>>();
        let (mut incoming, mut outgoing) = (0i64, 0i64);
        let mut days = vec![];
        for day in r.start.iter_days().take_while(|d| *d <= r.end) {
            let (i, o) = amounts.get(&day).copied().unwrap_or_default();
            incoming += i;
            outgoing += o;
            days.push(DailyCashFlow {
                date: day.to_string(),
                inflow: major(i),
                outflow: major(o),
                net: major(i - o),
            });
        }
        Ok(GetDailyCashFlowResponse {
            inflows: major(incoming),
            outflows: major(outgoing),
            net: major(incoming - outgoing),
            days,
        })
    }
}
