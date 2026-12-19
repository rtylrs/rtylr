use super::Store;
use onion_pos_sessions::domain::CurrencyAmount;
use sha2::{Digest, Sha256};
use sqlx::MySqlConnection;
use std::collections::HashMap;

async fn accounts(conn: &mut MySqlConnection, b: i64, currency: &str) -> sqlx::Result<[i64; 4]> {
    let mut ids = [0; 4];
    for (slot, (code, name, kind)) in ids.iter_mut().zip([
        ("1000", "Cash", "asset"),
        ("1010", "Bank", "asset"),
        ("4000", "Sales", "revenue"),
        ("6000", "Operating expenses", "expense"),
    ]) {
        let hash = Sha256::digest(format!("{b}\0{code}\0{kind}\0{currency}"));
        let lock = format!("finance_account:{:.32}", format!("{hash:x}"));
        let acquired: Option<i64> = sqlx::query_scalar("SELECT GET_LOCK(?,10)")
            .bind(&lock)
            .fetch_one(&mut *conn)
            .await?;
        if acquired != Some(1) {
            return Err(sqlx::Error::Protocol("ledger lock timeout".into()));
        }
        let found=sqlx::query_scalar("SELECT id FROM finance_accounts WHERE business_id=? AND code=? AND type=? AND COALESCE(NULLIF(currency,''),'USD')=? ORDER BY id LIMIT 1").bind(b).bind(code).bind(kind).bind(currency).fetch_optional(&mut *conn).await?;
        *slot=match found{
            Some(id)=>id,
            None=>sqlx::query("INSERT INTO finance_accounts(owner_id,business_id,name,code,type,currency,balance,is_active) VALUES(?,?,?,?,?,?,0,1)").bind(b).bind(b).bind(name).bind(code).bind(kind).bind(currency).execute(&mut *conn).await?.last_insert_id() as i64
        };
        sqlx::query("SELECT RELEASE_LOCK(?)")
            .bind(lock)
            .execute(&mut *conn)
            .await?;
    }
    Ok(ids)
}
impl Store {
    pub async fn sync(&self, b: i64) -> sqlx::Result<bool> {
        let rows=sqlx::query_as::<_,(String,i64,i64,String,String,String,String,String)>("SELECT 'expense' kind,e.id,e.owner_id,DATE_FORMAT(e.expense_date,'%Y-%m-%d') day_key,CONCAT('Expense: ',e.description),CAST(e.amount AS CHAR),COALESCE(NULLIF(e.currency,''),'USD'),COALESCE(e.payment_method,'cash') FROM finance_expenses e LEFT JOIN finance_journal_entries j ON j.business_id=e.business_id AND j.source_type='expense' AND j.source_id=e.id WHERE e.business_id=? AND e.status='approved' AND e.source_type IS NULL AND j.id IS NULL
        UNION ALL SELECT 'invoice_payment',p.id,p.owner_id,DATE_FORMAT(p.payment_date,'%Y-%m-%d'),CONCAT('Payment for ',i.invoice_number,' · ',i.client_name),CAST(p.amount AS CHAR),COALESCE(NULLIF(p.currency,''),'USD'),p.method FROM finance_payments p JOIN finance_invoices i ON i.id=p.invoice_id AND i.business_id=p.business_id LEFT JOIN finance_journal_entries j ON j.business_id=p.business_id AND j.source_type='invoice_payment' AND j.source_id=p.id WHERE p.business_id=? AND j.id IS NULL ORDER BY kind,day_key,id").bind(b).bind(b).fetch_all(&self.0).await?;
        let mut cache = HashMap::new();
        let mut posted = false;
        for (kind, id, owner, day, description, raw, currency, method) in rows {
            let payment = kind == "invoice_payment";
            let amount = if payment {
                onion_platform::money::from_string(&raw)
                    .and_then(|v| v.checked_mul(10))
                    .map(CurrencyAmount)
            } else {
                CurrencyAmount::parse(&raw).ok()
            }
            .ok_or_else(|| sqlx::Error::Protocol("invalid posting amount".into()))?;
            let [cash, bank, sales, expenses] = match cache.get(&currency) {
                Some(ids) => *ids,
                None => {
                    let mut conn = self.0.acquire().await?;
                    // A cancelled task must never return a named lock to the pool.
                    conn.close_on_drop();
                    let ids = accounts(&mut conn, b, &currency).await?;
                    cache.insert(currency, ids);
                    ids
                }
            };
            if amount.0 <= 0 {
                continue;
            }
            if amount.0 % 10 != 0 {
                let count:i64=sqlx::query_scalar("SELECT COUNT(*) FROM information_schema.columns WHERE table_schema=DATABASE() AND table_name='finance_journal_lines' AND column_name IN ('debit','credit') AND numeric_scale>=3").fetch_one(&self.0).await?;
                if count != 2 {
                    return Err(sqlx::Error::Protocol(
                        "journal requires three decimal places".into(),
                    ));
                }
            }
            let money = if method == "cash" { cash } else { bank };
            let (debit, credit) = if payment {
                (money, sales)
            } else {
                (expenses, money)
            };
            let mut tx = self.0.begin().await?;
            let result=sqlx::query("INSERT INTO finance_journal_entries(owner_id,business_id,date,description,status,source_type,source_id,posted_at) VALUES(?,?,?,?,'posted',?,?,CURRENT_TIMESTAMP)").bind(owner).bind(b).bind(day).bind(description).bind(kind).bind(id).execute(&mut *tx).await;
            let entry = match result {
                Err(e)
                    if e.as_database_error()
                        .is_some_and(|db| db.is_unique_violation()) =>
                {
                    continue
                }
                r => r?.last_insert_id(),
            };
            sqlx::query("INSERT INTO finance_journal_lines(entry_id,account_id,debit,credit) VALUES(?,?,?,0),(?,?,0,?)").bind(entry).bind(debit).bind(amount.string()).bind(entry).bind(credit).bind(amount.string()).execute(&mut *tx).await?;
            tx.commit().await?;
            posted = true;
        }
        Ok(posted)
    }
}
