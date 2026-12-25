use super::Store;
use crate::{domain::feeds::*, reconciliation::*};
use chrono::{NaiveDate, NaiveDateTime};
use sqlx::{MySql, QueryBuilder, Row};
use std::collections::HashMap;
impl Store {
    pub async fn feeds(&self, b: i64, account: i64, limit: i32, offset: i32) -> sqlx::Result<Page> {
        if account > 0 {
            sqlx::query("SELECT id FROM finance_bank_accounts WHERE business_id=? AND id=?")
                .bind(b)
                .bind(account)
                .fetch_one(&self.0)
                .await?;
        }
        let rows = async {
            sqlx::query("SELECT id,owner_id,bank_account_id,amount_minor_units,currency,DATE_FORMAT(occurred_at,'%Y-%m-%dT%H:%i:%sZ'),COALESCE(description,''),external_id,matched_expense_id,matched_invoice_id,COALESCE(DATE_FORMAT(created_at,'%Y-%m-%dT%H:%i:%sZ'),'0001-01-01T00:00:00Z') FROM finance_bank_feeds WHERE business_id=? AND (?=0 OR bank_account_id=?) ORDER BY occurred_at DESC,id DESC LIMIT ? OFFSET ?").bind(b).bind(account).bind(account).bind(limit).bind(offset).fetch_all(&self.0).await
        };
        let total = async {
            sqlx::query_scalar("SELECT COUNT(*) FROM finance_bank_feeds WHERE business_id=? AND (?=0 OR bank_account_id=?)").bind(b).bind(account).bind(account).fetch_one(&self.0).await
        };
        let (rows, total) = tokio::try_join!(rows, total)?;
        let transactions = rows
            .into_iter()
            .map(|r| {
                Ok(Transaction {
                    id: r.try_get(0)?,
                    owner_id: r.try_get(1)?,
                    bank_account_id: r.try_get(2)?,
                    amount_minor_units: r.try_get(3)?,
                    currency: r.try_get(4)?,
                    occurred_at: r.try_get(5)?,
                    description: r.try_get(6)?,
                    external_id: r.try_get(7)?,
                    matched_expense_id: r.try_get(8)?,
                    matched_invoice_id: r.try_get(9)?,
                    created_at: r.try_get(10)?,
                })
            })
            .collect::<sqlx::Result<_>>()?;
        Ok(Page {
            transactions,
            total,
            limit,
            offset,
        })
    }
    pub async fn import(&self, b: i64) -> sqlx::Result<i64> {
        let mut tx = self.0.begin().await?;
        let rows=sqlx::query_as::<_,(i64,f64,Option<NaiveDateTime>)>("SELECT id,CAST(COALESCE(balance,0) AS DOUBLE),CAST(last_synced_at AS DATETIME) FROM finance_bank_accounts WHERE business_id=? AND is_connected=TRUE FOR UPDATE").bind(b).fetch_all(&mut *tx).await?;
        let mut imported = 0;
        for batch in rows.chunks(200) {
            let mut q = QueryBuilder::<MySql>::new("SELECT bank_account_id,CAST(COALESCE(SUM(amount_minor_units),0) AS SIGNED),COUNT(*) FROM finance_bank_feeds WHERE business_id=");
            q.push_bind(b).push(" AND (");
            let mut accounts = q.separated(" OR ");
            for (id, _, cursor) in batch {
                accounts.push("(bank_account_id=").push_bind_unseparated(id);
                if let Some(cursor) = cursor {
                    accounts
                        .push_unseparated(" AND created_at>")
                        .push_bind_unseparated(cursor);
                }
                accounts.push_unseparated(")");
            }
            q.push(") GROUP BY bank_account_id");
            let sums = q
                .build_query_as::<(i64, i64, i64)>()
                .fetch_all(&mut *tx)
                .await?
                .into_iter()
                .map(|(id, sum, count)| (id, (sum, count)))
                .collect::<HashMap<_, _>>();
            // Without the hint MySQL may scan, and lock, every account of the business.
            let mut q = QueryBuilder::<MySql>::new(
                "UPDATE finance_bank_accounts FORCE INDEX(PRIMARY) SET balance=CASE id",
            );
            for (id, balance, _) in batch {
                let (sum, count) = sums.get(id).copied().unwrap_or_default();
                q.push(" WHEN ")
                    .push_bind(id)
                    .push(" THEN ")
                    .push_bind(format!("{:.2}", balance + sum as f64 / 100.));
                imported += count;
            }
            q.push(" END,last_synced_at=CURRENT_TIMESTAMP WHERE business_id=")
                .push_bind(b)
                .push(" AND id IN (");
            let mut ids = q.separated(",");
            for (id, _, _) in batch {
                ids.push_bind(id);
            }
            q.push(")").build().execute(&mut *tx).await?;
        }
        tx.commit().await?;
        Ok(imported)
    }
    pub async fn overview(&self, b: i64) -> sqlx::Result<GetOverviewResponse> {
        let bank = async {
            sqlx::query_as::<_,(i64,i64,i64,String,NaiveDateTime,String,String)>("SELECT f.id,f.bank_account_id,f.amount_minor_units,f.currency,CAST(f.occurred_at AS DATETIME),COALESCE(f.description,''),f.external_id FROM finance_bank_feeds f WHERE f.business_id=? AND f.matched_expense_id IS NULL AND f.matched_invoice_id IS NULL AND NOT EXISTS(SELECT 1 FROM finance_reconciliation_matches m WHERE m.business_id=f.business_id AND m.bank_feed_id=f.id) ORDER BY f.occurred_at DESC,f.id DESC LIMIT 201").bind(b).fetch_all(&self.0).await
        };
        let invoices = async {
            sqlx::query_as::<_,(i64,String,String,i64,String,NaiveDate,NaiveDate)>("SELECT i.id,i.invoice_number,i.client_name,CAST(ROUND(COALESCE(i.amount_due,0)*100) AS SIGNED),COALESCE(i.currency,''),i.issue_date,i.due_date FROM finance_invoices i WHERE i.business_id=? AND i.status IN ('draft','sent','viewed','partial','overdue') AND NOT EXISTS(SELECT 1 FROM finance_reconciliation_matches m WHERE m.business_id=i.business_id AND m.target_type='invoice' AND m.target_id=i.id) ORDER BY i.due_date,i.id LIMIT 201").bind(b).fetch_all(&self.0).await
        };
        let expenses = async {
            sqlx::query_as::<_,(i64,String,f64,NaiveDate)>("SELECT e.id,COALESCE(e.currency,''),CAST(e.amount AS DOUBLE),e.expense_date FROM finance_expenses e WHERE e.business_id=? AND e.status<>'rejected' AND e.source_type IS NULL AND NOT EXISTS(SELECT 1 FROM finance_reconciliation_matches m WHERE m.business_id=e.business_id AND m.target_type='expense' AND m.target_id=e.id) ORDER BY e.expense_date,e.id LIMIT 201").bind(b).fetch_all(&self.0).await
        };
        let (bank, invoices, expenses) = tokio::try_join!(bank, invoices, expenses)?;
        let mut out = GetOverviewResponse {
            preview_limit: 200,
            bank_txns_truncated: bank.len() > 200,
            invoices_truncated: invoices.len() > 200,
            expenses_truncated: expenses.len() > 200,
            ..Default::default()
        };
        let txns = bank
            .into_iter()
            .take(200)
            .map(
                |(
                    id,
                    bank_account_id,
                    amount_minor_units,
                    currency,
                    date,
                    description,
                    external_id,
                )| {
                    (
                        UnmatchedBankTransaction {
                            id,
                            bank_account_id,
                            amount_minor_units,
                            currency,
                            occurred_at: date.format("%Y-%m-%dT%H:%M:%SZ").to_string(),
                            description,
                            external_id,
                        },
                        date.and_utc().timestamp() / 86400,
                    )
                },
            )
            .collect::<Vec<_>>();
        let day = |d: NaiveDate| d.and_time(chrono::NaiveTime::MIN).and_utc().timestamp() / 86400;
        let mut targets = vec![];
        for (id, invoice_number, client_name, amount_minor_units, currency, issue, due) in
            invoices.into_iter().take(200)
        {
            targets.push(Target {
                id,
                kind: "invoice",
                amount: amount_minor_units,
                currency: currency.clone(),
                day: day(due),
            });
            out.unmatched_invoices.push(UnmatchedInvoice {
                id,
                invoice_number,
                client_name,
                amount_minor_units,
                currency,
                issue_date: format!("{issue}T00:00:00Z"),
                due_date: format!("{due}T00:00:00Z"),
            })
        }
        for (id, currency, amount, date) in expenses.into_iter().take(200) {
            targets.push(Target {
                id,
                kind: "expense",
                amount: (amount * 100.).round() as i64,
                currency,
                day: day(date),
            });
        }
        out.suggestions = suggestions(&txns, &targets);
        out.unmatched_bank_txns = txns.into_iter().map(|(t, _)| t).collect();
        Ok(out)
    }
    pub async fn reconcile(
        &self,
        b: i64,
        actor: i64,
        feed: i64,
        kind: &str,
        target: i64,
    ) -> Result<i64, MatchError> {
        let mut tx = self.0.begin().await?;
        sqlx::query("SELECT id FROM finance_bank_feeds WHERE business_id=? AND id=? FOR UPDATE")
            .bind(b)
            .bind(feed)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(MatchError::Feed)?;
        let (select,column)=match kind{
            "invoice"=>("SELECT id FROM finance_invoices WHERE business_id=? AND id=? FOR UPDATE","matched_invoice_id"),
            "expense"=>("SELECT id FROM finance_expenses WHERE business_id=? AND id=? AND source_type IS NULL FOR UPDATE","matched_expense_id"),
            _=>return Err(MatchError::Target)
        };
        sqlx::query(select)
            .bind(b)
            .bind(target)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(MatchError::Target)?;
        if sqlx::query("SELECT id FROM finance_reconciliation_matches WHERE business_id=? AND (bank_feed_id=? OR (target_type=? AND target_id=?)) LIMIT 1").bind(b).bind(feed).bind(kind).bind(target).fetch_optional(&mut *tx).await?.is_some(){return Err(MatchError::Conflict)}
        sqlx::query("INSERT INTO finance_reconciliation_targets(business_id,target_type,target_id) VALUES(?,?,?)").bind(b).bind(kind).bind(target).execute(&mut *tx).await?;
        let id=sqlx::query("INSERT INTO finance_reconciliation_matches(owner_id,business_id,bank_feed_id,target_type,target_id,matched_by) VALUES(?,?,?,?,?,?)").bind(b).bind(b).bind(feed).bind(kind).bind(target).bind((actor>0).then_some(actor)).execute(&mut *tx).await?.last_insert_id() as i64;
        let changed=sqlx::query(sqlx::AssertSqlSafe(format!("UPDATE finance_bank_feeds SET {column}=? WHERE business_id=? AND id=? AND matched_invoice_id IS NULL AND matched_expense_id IS NULL"))).bind(target).bind(b).bind(feed).execute(&mut *tx).await?;
        if changed.rows_affected() != 1 {
            return Err(MatchError::Conflict);
        }
        tx.commit().await?;
        Ok(id)
    }
}
