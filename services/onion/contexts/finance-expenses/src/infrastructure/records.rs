use super::Store;
use crate::{
    domain::{Change, Error, REGISTER},
    wire::*,
};
use sqlx::{mysql::MySqlRow, MySqlConnection, Row};
pub const SELECT:&str="SELECT id,owner_id,category_id,CAST(amount AS DOUBLE) amount,COALESCE(currency,'') currency,description,COALESCE(vendor,'') vendor,supplier_id,(SELECT NULLIF(s.name,'') FROM erp_suppliers s WHERE s.business_id=finance_expenses.business_id AND s.id=finance_expenses.supplier_id) supplier_name,COALESCE(receipt_url,'') receipt_url,COALESCE(payment_method,'cash') payment_method,is_tax_deductible,CAST(COALESCE(tax_amount,0) AS DOUBLE) tax_amount,COALESCE(notes,'') notes,DATE_FORMAT(expense_date,'%Y-%m-%d') expense_date,COALESCE(status,'') status,NULLIF(reference,'') reference,NULLIF(source_type,'') source_type,source_id,review_status,review_version,CAST(original_amount AS DOUBLE) original_amount,NULLIF(original_currency,'') original_currency,CAST(exchange_rate AS CHAR) exchange_rate,
 CAST(finance_expenses.amount AS CHAR) exact_amount,CAST(finance_expenses.original_amount AS CHAR) exact_paid,
 COALESCE(DATE_FORMAT(created_at,'%Y-%m-%dT%H:%i:%sZ'),'0001-01-01T00:00:00Z') created,COALESCE(DATE_FORMAT(updated_at,'%Y-%m-%dT%H:%i:%sZ'),'0001-01-01T00:00:00Z') updated,reviewed_by,DATE_FORMAT(reviewed_at,'%Y-%m-%dT%H:%i:%sZ') reviewed_at,NULLIF(review_reason,'') review_reason FROM finance_expenses WHERE business_id=?";
pub fn expense(r: &MySqlRow) -> sqlx::Result<Expense> {
    let exchange_rate = r.try_get::<Option<String>, _>("exchange_rate")?.map(|v| {
        if v.contains('.') {
            v.trim_end_matches('0').trim_end_matches('.').to_owned()
        } else {
            v
        }
    });
    Ok(Expense {
        id: r.try_get("id")?,
        owner_id: r.try_get("owner_id")?,
        category_id: r.try_get("category_id")?,
        amount: r.try_get("amount")?,
        currency: r.try_get("currency")?,
        description: r.try_get("description")?,
        vendor: r.try_get("vendor")?,
        supplier_id: r.try_get("supplier_id")?,
        supplier_name: r.try_get("supplier_name")?,
        receipt_url: r.try_get("receipt_url")?,
        payment_method: r.try_get("payment_method")?,
        is_tax_deductible: r
            .try_get::<Option<bool>, _>("is_tax_deductible")?
            .unwrap_or_default(),
        tax_amount: r.try_get("tax_amount")?,
        notes: r.try_get("notes")?,
        expense_date: r.try_get("expense_date")?,
        status: r.try_get("status")?,
        reference: r.try_get("reference")?,
        source_type: r.try_get("source_type")?,
        source_id: r.try_get("source_id")?,
        review_status: r.try_get("review_status")?,
        review_version: r.try_get("review_version")?,
        original_amount: r.try_get("original_amount")?,
        original_currency: r.try_get("original_currency")?,
        exchange_rate,
        created_at: r.try_get("created")?,
        updated_at: r.try_get("updated")?,
    })
}
async fn write(
    conn: &mut MySqlConnection,
    b: i64,
    actor: i64,
    id: Option<i64>,
    f: &CreateExpenseRequest,
) -> Result<i64, Error> {
    let decimals = onion_pos_sessions::domain::minor_units(&f.currency).max(2) as usize;
    // An omitted supplier keeps the stored one (none on insert); 0 removes it.
    let values="category_id=?,description=?,amount=?,currency=?,expense_date=?,vendor=NULLIF(?,''),supplier_id=IF(?,NULLIF(?,0),supplier_id),payment_method=NULLIF(?,''),receipt_url=NULLIF(?,''),is_tax_deductible=?,tax_amount=?,notes=NULLIF(?,'')";
    let sql = if id.is_some() {
        format!("UPDATE finance_expenses SET {values} WHERE business_id=? AND id=? AND status<>'approved'")
    } else {
        format!(
            "INSERT INTO finance_expenses SET {values},business_id=?,owner_id=?,status='pending'"
        )
    };
    let r = sqlx::query(sqlx::AssertSqlSafe(sql.as_str()))
        .bind(f.category_id.filter(|v| *v != 0))
        .bind(&f.description)
        .bind(format!("{:.*}", decimals, f.amount))
        .bind(&f.currency)
        .bind(&f.expense_date)
        .bind(&f.vendor)
        .bind(f.supplier_id.is_some())
        .bind(f.supplier_id.unwrap_or_default())
        .bind(&f.payment_method)
        .bind(&f.receipt_url)
        .bind(f.is_tax_deductible)
        .bind(format!("{:.*}", decimals, f.tax_amount))
        .bind(&f.notes)
        .bind(b)
        .bind(id.unwrap_or(actor))
        .execute(conn)
        .await?;
    Ok(id.unwrap_or(r.last_insert_id() as i64))
}
impl Store {
    pub async fn list(
        &self,
        b: i64,
        supplier: Option<i64>,
        limit: i64,
        offset: i64,
    ) -> sqlx::Result<Vec<Expense>> {
        // Qualified: the formatted expense_date alias cannot use the date index.
        let sql = format!(
            "{SELECT}{} ORDER BY finance_expenses.expense_date DESC,id DESC LIMIT ? OFFSET ?",
            if supplier.is_some() {
                " AND supplier_id=?"
            } else {
                ""
            }
        );
        let mut query = sqlx::query(sqlx::AssertSqlSafe(sql.as_str())).bind(b);
        if let Some(id) = supplier {
            query = query.bind(id);
        }
        query
            .bind(limit)
            .bind(offset)
            .fetch_all(&self.0)
            .await?
            .iter()
            .map(expense)
            .collect()
    }
    /// Whether the supplier is one of this business's Operations suppliers.
    pub async fn supplier(&self, b: i64, id: i64) -> sqlx::Result<bool> {
        Ok(
            sqlx::query("SELECT 1 FROM erp_suppliers WHERE business_id=? AND id=?")
                .bind(b)
                .bind(id)
                .fetch_optional(&self.0)
                .await?
                .is_some(),
        )
    }
    /// One page of the active suppliers an expense or a bill can name.
    pub async fn suppliers(
        &self,
        b: i64,
        page_size: i64,
        offset: i64,
    ) -> sqlx::Result<(Vec<ExpenseSupplier>, bool)> {
        let mut conn = self.0.acquire().await?;
        let (suppliers, has_more) =
            onion_erp_suppliers::named::active_names(&mut conn, b, page_size, offset).await?;
        let suppliers = suppliers
            .into_iter()
            .map(|(id, name)| ExpenseSupplier { id, name })
            .collect();
        Ok((suppliers, has_more))
    }
    pub async fn create(&self, b: i64, actor: i64, f: &CreateExpenseRequest) -> Result<i64, Error> {
        let mut conn = self.0.acquire().await?;
        write(&mut conn, b, actor, None, f).await
    }
    pub async fn change(&self, b: i64, id: i64, change: Change<'_>) -> Result<(), Error> {
        let mut tx = self.0.begin().await?;
        let (source,status)=sqlx::query_as::<_,(String,String)>("SELECT COALESCE(source_type,''),COALESCE(status,'') FROM finance_expenses WHERE business_id=? AND id=? FOR UPDATE").bind(b).bind(id).fetch_optional(&mut *tx).await?.ok_or(Error::Missing)?;
        match change {
            Change::Update(f) => {
                if source == REGISTER {
                    return Err(Error::NeedsReview);
                }
                if status == "approved" {
                    return Err(Error::Immutable);
                }
                write(&mut tx, b, 0, Some(id), f).await?;
            }
            Change::Delete => {
                if !source.is_empty() {
                    return Err(Error::Kept);
                }
                if status == "approved" {
                    return Err(Error::Immutable);
                }
                let rows=sqlx::query("DELETE FROM finance_expenses WHERE business_id=? AND id=? AND status<>'approved' AND source_type IS NULL").bind(b).bind(id).execute(&mut *tx).await?;
                if rows.rows_affected() == 0 {
                    return Err(Error::Missing);
                }
            }
            Change::Status(next) => {
                if source == REGISTER {
                    return Err(if next == "rejected" {
                        Error::Reject
                    } else {
                        Error::NeedsReview
                    });
                }
                if next != status && status != "pending" {
                    return Err(Error::Transition);
                }
                sqlx::query("UPDATE finance_expenses SET status=? WHERE business_id=? AND id=?")
                    .bind(next)
                    .bind(b)
                    .bind(id)
                    .execute(&mut *tx)
                    .await?;
            }
        }
        tx.commit().await?;
        Ok(())
    }
}
