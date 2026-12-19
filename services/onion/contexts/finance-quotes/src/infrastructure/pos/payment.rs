use onion_platform::money::{format_cents, from_string};
use sqlx::{MySqlPool, Row};

const NOTE: &str = "Paid at the POS till";
pub struct Payment<'a> {
    pub business: i64,
    pub customer: i64,
    pub cents: i64,
    pub currency: &'a str,
    pub method: &'a str,
    pub reference: &'a str,
    pub day: chrono::NaiveDate,
}
fn invalid() -> sqlx::Error {
    sqlx::Error::Protocol("inconsistent POS customer payment".into())
}

pub async fn apply(pool: &MySqlPool, p: Payment<'_>) -> sqlx::Result<i64> {
    let (b, c) = (p.business, p.customer);
    if c <= 0
        || p.cents <= 0
        || !matches!(p.method, "cash" | "card" | "whish" | "omt")
        || p.reference.is_empty()
    {
        return Err(invalid());
    }
    let mut tx = pool.begin().await?;
    sqlx::query("SELECT id FROM finance_invoices WHERE business_id=? AND customer_id=? ORDER BY id LIMIT 1 FOR UPDATE")
        .bind(b).bind(c).fetch_optional(&mut *tx).await?;
    let recorded=sqlx::query("SELECT customer_id,CAST(amount AS CHAR) amount,currency,method FROM finance_customer_payments WHERE business_id=? AND reference=? FOR UPDATE")
        .bind(b).bind(p.reference).fetch_optional(&mut *tx).await?;
    let existing=sqlx::query("SELECT CAST(p.amount AS CHAR) amount,p.notes,i.customer_id FROM finance_payments p JOIN finance_invoices i ON p.invoice_id=i.id AND p.business_id=i.business_id
        WHERE p.business_id=? AND p.reference=? ORDER BY p.id LIMIT 500")
        .bind(b).bind(p.reference).fetch_all(&mut *tx).await?;
    let mut left = p.cents;
    if let Some(r) = recorded {
        if r.try_get::<i64, _>("customer_id")? != c
            || from_string(r.try_get("amount")?) != Some(p.cents)
            || !r
                .try_get::<&str, _>("currency")?
                .eq_ignore_ascii_case(p.currency)
            || r.try_get::<&str, _>("method")? != p.method
        {
            return Err(invalid());
        }
        for row in existing {
            if row.try_get::<Option<&str>, _>("notes")? != Some(NOTE)
                || row.try_get::<Option<i64>, _>("customer_id")? != Some(c)
            {
                return Err(invalid());
            }
            left = left
                .checked_sub(from_string(row.try_get("amount")?).ok_or_else(invalid)?)
                .ok_or_else(invalid)?;
        }
        return Ok(left.max(0));
    }
    if !existing.is_empty() {
        return Err(invalid());
    }
    sqlx::query("INSERT INTO finance_customer_payments(business_id,customer_id,reference,amount,currency,method) VALUES(?,?,?,?,?,?)")
        .bind(b).bind(c).bind(p.reference).bind(format_cents(left)).bind(p.currency).bind(p.method).execute(&mut *tx).await?;
    let dues=sqlx::query("SELECT id,CAST(amount_due AS CHAR) due,CAST(COALESCE(total,0) AS CHAR) total,CAST(COALESCE(amount_paid,0) AS CHAR) paid
        FROM finance_invoices WHERE business_id=? AND customer_id=? AND COALESCE(currency,'USD')=? AND status IN ('sent','viewed','partial','overdue')
        AND amount_due>0 ORDER BY due_date,id LIMIT 500 FOR UPDATE")
        .bind(b).bind(c).bind(p.currency).fetch_all(&mut *tx).await?;
    for row in dues {
        if left == 0 {
            break;
        }
        let id: i64 = row.try_get("id")?;
        let cents = |key: &str| from_string(row.try_get(key)?).ok_or_else(invalid);
        let share = left.min(cents("due")?);
        let paid = cents("paid")?.checked_add(share).ok_or_else(invalid)?;
        let due = cents("total")?.checked_sub(paid).ok_or_else(invalid)?;
        if due < 0 || share <= 0 {
            return Err(invalid());
        }
        sqlx::query("INSERT INTO finance_payments(owner_id,business_id,invoice_id,amount,currency,payment_date,method,reference,notes) VALUES(?,?,?,?,?,?,?,?,?)")
            .bind(b).bind(b).bind(id).bind(format_cents(share)).bind(p.currency).bind(p.day).bind(p.method).bind(p.reference).bind(NOTE).execute(&mut *tx).await?;
        sqlx::query("UPDATE finance_invoices SET amount_paid=?,amount_due=?,status=?,paid_date=COALESCE(?,paid_date) WHERE id=? AND business_id=?")
            .bind(format_cents(paid)).bind(format_cents(due)).bind(if due==0{"paid"}else{"partial"}).bind((due==0).then_some(p.day)).bind(id).bind(b).execute(&mut *tx).await?;
        left -= share;
    }
    tx.commit().await?;
    Ok(left)
}
