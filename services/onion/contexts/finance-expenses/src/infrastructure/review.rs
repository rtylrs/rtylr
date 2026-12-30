use super::{
    records::{expense, SELECT},
    Store,
};
use crate::{
    domain::review::{decide, kept_by_register, till_currency, Failure, Record},
    wire::*,
};
use onion_pos_sessions::domain::{minor_units, CurrencyAmount};
use serde_json::{json, Value};
use sqlx::{mysql::MySqlRow, MySqlConnection, Row};
fn compact(mut v: Value) -> Value {
    if let Some(obj) = v.as_object_mut() {
        obj.retain(|_, v| !v.is_null() && v.as_str() != Some(""))
    }
    v
}
fn key(id: i64, version: i32) -> String {
    format!("register_expense_reviewed:{id}:v{version}")
}
async fn state(conn: &mut MySqlConnection, b: i64, r: &Record) -> sqlx::Result<Value> {
    let e = &r.expense;
    let name = if let Some(id) = e.category_id {
        sqlx::query_scalar::<_, String>(
            "SELECT name FROM finance_expense_categories WHERE business_id=? AND id=?",
        )
        .bind(b)
        .bind(id)
        .fetch_optional(conn)
        .await?
    } else {
        None
    };
    let valued = e.original_currency.as_ref() != Some(&e.currency);
    Ok(compact(
        json!({"base_amount":valued.then(||r.amount.string()),"base_currency":valued.then_some(&e.currency),"exchange_rate":e.exchange_rate,"category_id":e.category_id,"category_name":name,"description":e.description,"vendor":e.vendor,"reference":e.reference,"review_status":e.review_status}),
    ))
}
/// Whether money can come back to this account: an active asset account of the
/// business, in the currency that was paid.
async fn takes_money(
    conn: &mut MySqlConnection,
    b: i64,
    account: i64,
    currency: &str,
) -> sqlx::Result<bool> {
    let code = sqlx::query_scalar::<_, String>(
        "SELECT COALESCE(code,'') FROM finance_accounts WHERE business_id=? AND id=? AND type='asset' AND is_active=TRUE AND COALESCE(NULLIF(TRIM(currency),''),'USD')=? FOR SHARE",
    )
    .bind(b)
    .bind(account)
    .bind(currency)
    .fetch_optional(conn)
    .await?;
    Ok(code.is_some_and(|code| !kept_by_register(&code)))
}
impl Store {
    pub async fn entry(
        &self,
        b: i64,
        id: i64,
    ) -> sqlx::Result<Option<(Option<i64>, Option<String>, Option<String>)>> {
        sqlx::query_as("SELECT m.employee_id,NULLIF(l.name,''),NULLIF(u.name,'') FROM pos_cash_movements m LEFT JOIN pos_locations l ON l.business_id=m.business_id AND l.id=m.branch_id LEFT JOIN pos_users u ON u.business_id=m.business_id AND u.user_id=m.employee_id AND u.location_id=m.branch_id WHERE m.business_id=? AND m.id=?").bind(b).bind(id).fetch_optional(&self.0).await
    }
    pub async fn detail(&self, b: i64, id: i64) -> Result<MySqlRow, Failure> {
        sqlx::query(sqlx::AssertSqlSafe(format!("{SELECT} AND id=?")))
            .bind(b)
            .bind(id)
            .fetch_optional(&self.0)
            .await?
            .ok_or(Failure::Missing)
    }
    pub async fn base(&self, b: i64) -> sqlx::Result<String> {
        sqlx::query_scalar(
            "SELECT COALESCE(NULLIF(UPPER(TRIM(currency)),''),'USD') FROM businesses WHERE id=?",
        )
        .bind(b)
        .fetch_one(&self.0)
        .await
    }
    pub async fn review(
        &self,
        b: i64,
        id: i64,
        actor: i64,
        name: &str,
        f: ReviewRegisterExpenseBody,
    ) -> Result<(), Failure> {
        let mut tx = self.0.begin().await?;
        let row = sqlx::query(sqlx::AssertSqlSafe(format!("{SELECT} AND id=? FOR UPDATE")))
            .bind(b)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(Failure::Missing)?;
        let e = expense(&row)?;
        if e.source_type.as_deref() != Some(crate::domain::REGISTER) {
            return Err(Failure::NotRegister);
        }
        let base = sqlx::query_scalar(
            "SELECT COALESCE(NULLIF(UPPER(TRIM(currency)),''),'USD') FROM businesses WHERE id=?",
        )
        .bind(b)
        .fetch_one(&mut *tx)
        .await?;
        let parse = |s: String| CurrencyAmount::parse(&s).map_err(|_| Failure::Storage);
        let old = Record {
            expense: e,
            amount: parse(row.try_get("exact_amount")?)?,
            paid: row
                .try_get::<Option<String>, _>("exact_paid")?
                .map(parse)
                .transpose()?,
            reason: row.try_get("review_reason")?,
        };
        let (action, account) = (f.action.clone(), f.account_id);
        let Some(next) = decide(&old, f, base)? else {
            return Ok(());
        };
        let currency = till_currency(&next.expense);
        if let Some(account) = account {
            if !takes_money(&mut tx, b, account, &currency).await? {
                return Err(Failure::Account);
            }
        }
        let before = state(&mut tx, b, &old).await?;
        let after = state(&mut tx, b, &next).await?;
        let e = &next.expense;
        if e.category_id.is_some()
            && e.category_id != old.expense.category_id
            && after.get("category_name").is_none()
        {
            return Err(Failure::Category);
        }
        let version = e.review_version.ok_or(Failure::Storage)?;
        let entry = e.source_id.ok_or(Failure::Storage)?;
        let at = chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string();
        let stamp = at[..19].replace('T', " ");
        let changed=sqlx::query("UPDATE finance_expenses SET category_id=?,description=?,vendor=NULLIF(?,''),reference=?,amount=?,currency=?,exchange_rate=?,status=?,review_status=?,review_version=review_version+1,reviewed_by=?,reviewed_at=?,review_reason=? WHERE business_id=? AND id=? AND review_version=? AND source_type='pos_register_entry'")
            .bind(e.category_id).bind(&e.description).bind(&e.vendor).bind(&e.reference).bind(next.amount.string()).bind(&e.currency).bind(&e.exchange_rate).bind(&e.status).bind(&e.review_status).bind(actor).bind(&stamp).bind(&next.reason).bind(b).bind(id).bind(version-1).execute(&mut *tx).await?;
        if changed.rows_affected() != 1 {
            return Err(Failure::Stale);
        }
        let event=sqlx::query("INSERT INTO finance_expense_review_events(business_id,expense_id,review_version,action,amount,currency,account_id,actor_id,created_at) VALUES(?,?,?,?,?,?,?,?,?)")
            .bind(b).bind(id).bind(version).bind(&action).bind(next.paid.unwrap_or(next.amount).string()).bind(&currency).bind(account).bind(actor).bind(&stamp).execute(&mut *tx).await?.last_insert_id();
        let fact = compact(
            json!({"expense_id":id,"entry_id":entry,"review_event_id":event,"action":action,"version":version,"reviewed_by":actor,"reviewer_name":name,"reviewed_at":at,"reason":next.reason,"before":before,"after":after}),
        );
        sqlx::query("INSERT INTO finance_outbox(business_id,event_type,subject_type,subject_id,payload,dedupe_key,occurred_at) VALUES(?,'finance_register_expense_reviewed','finance_expense',?,?,?,?)").bind(b).bind(id).bind(fact.to_string()).bind(key(id,version)).bind(stamp).execute(&mut *tx).await?;
        tx.commit().await?;
        Ok(())
    }
    pub async fn sync(&self, b: i64, e: &Expense) -> sqlx::Result<()> {
        let Some(entry) = e.source_id else {
            return Ok(());
        };
        let target = e.review_version.unwrap_or_default();
        if target < 1 {
            return Ok(());
        }
        let mut tx = self.0.begin().await?;
        let Some((version,branch,terminal,person,amount,currency))=sqlx::query_as::<_,(i32,i64,Option<i64>,Option<i64>,String,String)>("SELECT review_version,branch_id,terminal_id,pos_user_id,CAST(amount AS CHAR),currency FROM pos_cash_movements WHERE business_id=? AND id=? AND type='expense' FOR UPDATE").bind(b).bind(entry).fetch_optional(&mut *tx).await? else{return Ok(())};
        let amount = CurrencyAmount::parse(&amount)
            .map_err(|_| sqlx::Error::Protocol("invalid till amount".into()))?
            .format(minor_units(&currency));
        for n in version..target {
            let v = n + 1;
            let fact:Value=sqlx::query_scalar("SELECT payload FROM finance_outbox WHERE business_id=? AND subject_id=? AND dedupe_key=?").bind(b).bind(e.id).bind(key(e.id,v)).fetch_one(&mut *tx).await?;
            let invalid = || sqlx::Error::Protocol("invalid expense review".into());
            let status = fact["after"]["review_status"].as_str().unwrap_or_default();
            if fact["entry_id"] != entry
                || fact["expense_id"] != e.id
                || fact["version"] != v
                || !matches!(status, "approved" | "rejected" | "settled" | "written_off")
            {
                return Err(invalid());
            }
            let actor = fact["reviewed_by"].as_i64().ok_or_else(invalid)?;
            let stamp = chrono::DateTime::parse_from_rfc3339(
                fact["reviewed_at"].as_str().ok_or_else(invalid)?,
            )
            .map_err(|_| invalid())?
            .naive_utc();
            let snapshot = |s: &Value, reviewer: Option<&str>| {
                let base = s["base_amount"]
                    .as_str()
                    .and_then(|a| CurrencyAmount::parse(a).ok())
                    .map(|a| {
                        a.format(minor_units(s["base_currency"].as_str().unwrap_or_default()))
                    });
                compact(
                    json!({"type":"expense","currency":currency,"amount":amount,"base_amount":base,"base_currency":s["base_currency"],"exchange_rate":s["exchange_rate"],"category_id":s["category_id"],"category":s["category_name"],"reference_number":s["reference"],"receipt_name":s["vendor"],"description":s["description"],"review_status":s["review_status"],"reviewed_by":reviewer,"without_pin":person.is_none().then_some(true)}),
                )
            };
            let after = &fact["after"];
            let previous = if n == 0 {
                format!("register.entry.recorded:{entry}")
            } else {
                format!("register.entry.reviewed:{entry}:v{n}")
            };
            let corrects: Option<i64> = sqlx::query_scalar(
                "SELECT id FROM pos_audit_log WHERE business_id=? AND history_key=?",
            )
            .bind(b)
            .bind(previous)
            .fetch_optional(&mut *tx)
            .await?;
            // The line belongs to the register of its entry, wherever it was reviewed.
            sqlx::query("INSERT INTO pos_audit_log(business_id,branch_id,terminal_id,employee_id,recorded_by_user_id,action,entity_type,entity_id,details,reason,before_state,after_state,history_key,corrects_id) VALUES(?,?,?,?,?,'register.entry.reviewed','register_entry',?,'{}',?,?,?,?,?) ON DUPLICATE KEY UPDATE id=id")
                .bind(b).bind(branch).bind(terminal).bind(actor).bind(actor).bind(entry).bind(fact["reason"].as_str().unwrap_or_default()).bind(snapshot(&fact["before"],None).to_string()).bind(snapshot(after,fact["reviewer_name"].as_str()).to_string()).bind(format!("register.entry.reviewed:{entry}:v{v}")).bind(corrects).execute(&mut *tx).await?;
            sqlx::query("UPDATE pos_cash_movements SET base_amount=COALESCE(?,base_amount),base_currency=COALESCE(?,base_currency),exchange_rate=COALESCE(?,exchange_rate),category_id=?,review_status=IF(review_status='voided',review_status,?),reviewed_by=?,reviewed_at=?,review_version=? WHERE business_id=? AND id=? AND review_version=?")
                .bind(after["base_amount"].as_str()).bind(after["base_currency"].as_str()).bind(after["exchange_rate"].as_str()).bind(after["category_id"].as_i64()).bind(status).bind(actor).bind(stamp).bind(v).bind(b).bind(entry).bind(n).execute(&mut *tx).await?;
        }
        tx.commit().await
    }
}
