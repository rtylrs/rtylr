use super::Store;
use onion_pos_sessions::domain::CurrencyAmount;
use sha2::{Digest, Sha256};
use sqlx::{MySql, MySqlConnection, MySqlPool, QueryBuilder};
use std::collections::{HashMap, HashSet};

/// Entries posted per transaction, so the ledger is only ever locked briefly.
const BATCH: usize = 200;

struct Posting {
    kind: String,
    source: i64,
    owner: i64,
    day: String,
    description: String,
    debit: i64,
    credit: i64,
    amount: String,
}
fn duplicate(e: &sqlx::Error) -> bool {
    e.as_database_error()
        .is_some_and(|db| db.is_unique_violation())
}
async fn insert_entries(
    conn: &mut MySqlConnection,
    b: i64,
    postings: &[&Posting],
) -> sqlx::Result<()> {
    QueryBuilder::<MySql>::new("INSERT INTO finance_journal_entries(owner_id,business_id,date,description,status,source_type,source_id,posted_at) ")
        .push_values(postings, |mut row, p| {
            row.push_bind(p.owner)
                .push_bind(b)
                .push_bind(&p.day)
                .push_bind(&p.description)
                .push("'posted'")
                .push_bind(&p.kind)
                .push_bind(p.source)
                .push("CURRENT_TIMESTAMP");
        })
        .build()
        .execute(conn)
        .await?;
    Ok(())
}
async fn entry_ids(
    conn: &mut MySqlConnection,
    b: i64,
    postings: &[&Posting],
) -> sqlx::Result<HashMap<(String, i64), i64>> {
    let mut q = QueryBuilder::<MySql>::new(
        "SELECT source_type,source_id,id FROM finance_journal_entries WHERE business_id=",
    );
    q.push_bind(b)
        .push(" AND (source_type,source_id) IN ")
        .push_tuples(postings, |mut key, p| {
            key.push_bind(&p.kind).push_bind(p.source);
        });
    Ok(q.build_query_as::<(String, i64, i64)>()
        .fetch_all(conn)
        .await?
        .into_iter()
        .map(|(kind, source, id)| ((kind, source), id))
        .collect())
}
/// Posts all of these entries with their lines, or none of them.
async fn post_together(pool: &MySqlPool, b: i64, postings: &[&Posting]) -> sqlx::Result<()> {
    let mut tx = pool.begin().await?;
    insert_entries(&mut tx, b, postings).await?;
    let ids = entry_ids(&mut tx, b, postings).await?;
    let mut lines = Vec::with_capacity(postings.len() * 2);
    for p in postings {
        let entry = *ids
            .get(&(p.kind.clone(), p.source))
            .ok_or(sqlx::Error::RowNotFound)?;
        lines.push((entry, p.debit, p.amount.as_str(), "0"));
        lines.push((entry, p.credit, "0", p.amount.as_str()));
    }
    QueryBuilder::<MySql>::new(
        "INSERT INTO finance_journal_lines(entry_id,account_id,debit,credit) ",
    )
    .push_values(lines, |mut row, (entry, account, debit, credit)| {
        row.push_bind(entry)
            .push_bind(account)
            .push_bind(debit)
            .push_bind(credit);
    })
    .build()
    .execute(&mut *tx)
    .await?;
    tx.commit().await
}
async fn post(pool: &MySqlPool, b: i64, postings: &[Posting]) -> sqlx::Result<bool> {
    // Two visits can post the same sources at once. Taking the unique keys in
    // ascending order keeps them from deadlocking on each other.
    let mut batch = postings.iter().collect::<Vec<_>>();
    batch.sort_by(|x, y| (&x.kind, x.source).cmp(&(&y.kind, y.source)));
    for _ in 0..3 {
        if batch.is_empty() {
            return Ok(false);
        }
        match post_together(pool, b, &batch).await {
            Ok(()) => return Ok(true),
            Err(e) if duplicate(&e) => {
                let mut conn = pool.acquire().await?;
                let done = entry_ids(&mut conn, b, &batch)
                    .await?
                    .into_keys()
                    .collect::<HashSet<_>>();
                batch.retain(|p| !done.contains(&(p.kind.clone(), p.source)));
            }
            Err(_) => break,
        }
    }
    // One entry can hold up the whole batch, so post up to it one at a time.
    let mut posted = false;
    for p in postings {
        match post_together(pool, b, &[p]).await {
            Ok(()) => posted = true,
            Err(e) if duplicate(&e) => {}
            Err(e) => return Err(e),
        }
    }
    Ok(posted)
}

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
        let rows=sqlx::query_as::<_,Source>("SELECT 'expense' kind,e.id,e.owner_id,DATE_FORMAT(e.expense_date,'%Y-%m-%d') day_key,CONCAT('Expense: ',e.description),CAST(e.amount AS CHAR),COALESCE(NULLIF(e.currency,''),'USD'),COALESCE(e.payment_method,'cash'),0 location FROM finance_expenses e LEFT JOIN finance_journal_entries j ON j.business_id=e.business_id AND j.source_type='expense' AND j.source_id=e.id WHERE e.business_id=? AND e.status='approved' AND e.source_type IS NULL AND j.id IS NULL
        UNION ALL SELECT 'invoice_payment',p.id,p.owner_id,DATE_FORMAT(p.payment_date,'%Y-%m-%d'),CONCAT('Payment for ',i.invoice_number,' · ',i.client_name),CAST(p.amount AS CHAR),COALESCE(NULLIF(p.currency,''),'USD'),p.method,COALESCE(p.location_id,0) FROM finance_payments p JOIN finance_invoices i ON i.id=p.invoice_id AND i.business_id=p.business_id LEFT JOIN finance_journal_entries j ON j.business_id=p.business_id AND j.source_type='invoice_payment' AND j.source_id=p.id WHERE p.business_id=? AND j.id IS NULL ORDER BY kind,day_key,id").bind(b).bind(b).fetch_all(&self.0).await?;
        let mut ledger = Ledger {
            pool: &self.0,
            business: b,
            accounts: HashMap::new(),
            drawers: HashMap::new(),
            customer_credit: HashMap::new(),
            three_places: false,
        };
        let mut posted = false;
        let mut batch = Vec::with_capacity(BATCH.min(rows.len()));
        let mut failure = None;
        for row in rows {
            match ledger.posting(row).await {
                Ok(Some(posting)) => batch.push(posting),
                Ok(None) => {}
                // Everything before the row that failed is still posted.
                Err(e) => {
                    failure = Some(e);
                    break;
                }
            }
            if batch.len() == BATCH {
                posted |= post(&self.0, b, &batch).await?;
                batch.clear();
            }
        }
        posted |= post(&self.0, b, &batch).await?;
        failure.map_or(Ok(posted), Err)
    }
}
type Source = (
    String,
    i64,
    i64,
    String,
    String,
    String,
    String,
    String,
    i64,
);
struct Ledger<'a> {
    pool: &'a MySqlPool,
    business: i64,
    accounts: HashMap<String, [i64; 4]>,
    drawers: HashMap<(String, i64), i64>,
    customer_credit: HashMap<String, i64>,
    three_places: bool,
}
impl Ledger<'_> {
    /// The Register drawer account of a till location, in this currency.
    async fn drawer(&mut self, currency: &str, location: i64) -> sqlx::Result<i64> {
        let key = (currency.to_string(), location);
        if let Some(id) = self.drawers.get(&key) {
            return Ok(*id);
        }
        let name: Option<String> =
            sqlx::query_scalar("SELECT name FROM pos_locations WHERE business_id=? AND id=?")
                .bind(self.business)
                .bind(location)
                .fetch_optional(self.pool)
                .await?;
        let b = self.business;
        let id = super::register::ensure_register_account(
            self.pool,
            b,
            b,
            currency,
            "drawer",
            location,
            name.as_deref().unwrap_or_default(),
        )
        .await
        .map_err(sqlx::Error::Protocol)?;
        self.drawers.insert(key, id);
        Ok(id)
    }
    /// Customer deposits and credit (2300), in this currency.
    async fn customer_credit(&mut self, currency: &str) -> sqlx::Result<i64> {
        if let Some(id) = self.customer_credit.get(currency) {
            return Ok(*id);
        }
        let b = self.business;
        let id = super::register::ensure_register_account(
            self.pool,
            b,
            b,
            currency,
            "customer_credit",
            0,
            "",
        )
        .await
        .map_err(sqlx::Error::Protocol)?;
        self.customer_credit.insert(currency.to_string(), id);
        Ok(id)
    }
    async fn posting(
        &mut self,
        (kind, source, owner, day, description, raw, currency, method, location): Source,
    ) -> sqlx::Result<Option<Posting>> {
        let payment = kind == "invoice_payment";
        let amount = if payment {
            onion_platform::money::from_string(&raw)
                .and_then(|v| v.checked_mul(10))
                .map(CurrencyAmount)
        } else {
            CurrencyAmount::parse(&raw).ok()
        }
        .ok_or_else(|| sqlx::Error::Protocol("invalid posting amount".into()))?;
        let [cash, bank, sales, expenses] = match self.accounts.get(&currency) {
            Some(ids) => *ids,
            None => {
                let mut conn = self.pool.acquire().await?;
                // A cancelled task must never return a named lock to the pool.
                conn.close_on_drop();
                let ids = accounts(&mut conn, self.business, &currency).await?;
                self.accounts.insert(currency.clone(), ids);
                ids
            }
        };
        if amount.0 <= 0 {
            return Ok(None);
        }
        if amount.0 % 10 != 0 && !self.three_places {
            let count:i64=sqlx::query_scalar("SELECT COUNT(*) FROM information_schema.columns WHERE table_schema=DATABASE() AND table_name='finance_journal_lines' AND column_name IN ('debit','credit') AND numeric_scale>=3").fetch_one(self.pool).await?;
            if count != 2 {
                return Err(sqlx::Error::Protocol(
                    "journal requires three decimal places".into(),
                ));
            }
            self.three_places = true;
        }
        // Only the till sets a location, so earlier payments keep Cash.
        let money = match method.as_str() {
            "cash" if payment && location > 0 => self.drawer(&currency, location).await?,
            "cash" => cash,
            // Paid with the customer's credit: the liability falls, no money moves.
            "store_credit" => self.customer_credit(&currency).await?,
            _ => bank,
        };
        let (debit, credit) = if payment {
            (money, sales)
        } else {
            (expenses, money)
        };
        Ok(Some(Posting {
            kind,
            source,
            owner,
            day,
            description,
            debit,
            credit,
            amount: amount.string(),
        }))
    }
}
