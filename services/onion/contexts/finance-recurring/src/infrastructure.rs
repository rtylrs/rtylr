use crate::{domain::advance, wire::*};
use chrono::NaiveDate;
use sqlx::{MySqlPool, Row};
pub struct Store(pub MySqlPool);
impl Store {
    pub async fn read(
        &self,
        b: i64,
        id: Option<i64>,
        limit: i64,
        offset: i64,
    ) -> sqlx::Result<Vec<RecurringInvoice>> {
        let rows=sqlx::query("SELECT id,owner_id,template_invoice_id,frequency,DATE_FORMAT(next_invoice_date,'%Y-%m-%d'),DATE_FORMAT(end_date,'%Y-%m-%d'),is_active,COALESCE(DATE_FORMAT(created_at,'%Y-%m-%dT%H:%i:%sZ'),'0001-01-01T00:00:00Z') FROM finance_recurring_invoices WHERE business_id=? AND (? IS NULL OR id=?) ORDER BY next_invoice_date,id LIMIT ? OFFSET ?").bind(b).bind(id).bind(id).bind(limit).bind(offset).fetch_all(&self.0).await?;
        rows.into_iter()
            .map(|r| {
                Ok(RecurringInvoice {
                    id: r.try_get(0)?,
                    owner_id: r.try_get(1)?,
                    template_invoice_id: r.try_get(2)?,
                    frequency: r.try_get(3)?,
                    next_invoice_date: r.try_get(4)?,
                    end_date: r.try_get(5)?,
                    is_active: r.try_get::<Option<bool>, _>(6)?.unwrap_or_default(),
                    created_at: r.try_get(7)?,
                })
            })
            .collect()
    }
    pub async fn save(
        &self,
        b: i64,
        id: Option<i64>,
        f: UpdateRecurringInvoiceBody,
    ) -> sqlx::Result<i64> {
        let end = f.end_date.as_deref().filter(|v| !v.is_empty());
        if let Some(id) = id {
            let result=sqlx::query("UPDATE finance_recurring_invoices SET template_invoice_id=COALESCE(?,template_invoice_id),frequency=?,next_invoice_date=?,end_date=IF(?,?,end_date),is_active=COALESCE(?,is_active) WHERE business_id=? AND id=?").bind(f.template_invoice_id).bind(f.frequency).bind(f.next_invoice_date).bind(f.end_date.is_some()).bind(end).bind(f.is_active).bind(b).bind(id).execute(&self.0).await?;
            if result.rows_affected() == 0 {
                return Err(sqlx::Error::RowNotFound);
            }
            Ok(id)
        } else {
            let r=sqlx::query("INSERT INTO finance_recurring_invoices(owner_id,business_id,template_invoice_id,frequency,next_invoice_date,end_date,is_active) VALUES(?,?,?,?,?,?,?)").bind(b).bind(b).bind(f.template_invoice_id).bind(f.frequency).bind(f.next_invoice_date).bind(end).bind(f.is_active.unwrap_or(true)).execute(&self.0).await?;
            Ok(r.last_insert_id() as i64)
        }
    }
    pub async fn active(&self, b: i64, id: i64, on: bool) -> sqlx::Result<()> {
        if sqlx::query(
            "UPDATE finance_recurring_invoices SET is_active=? WHERE business_id=? AND id=?",
        )
        .bind(on)
        .bind(b)
        .bind(id)
        .execute(&self.0)
        .await?
        .rows_affected()
            == 0
        {
            return Err(sqlx::Error::RowNotFound);
        }
        Ok(())
    }
    pub async fn due(&self, today: NaiveDate) -> sqlx::Result<Vec<(i64, i64)>> {
        sqlx::query_as("SELECT r.id,r.business_id FROM finance_recurring_invoices r JOIN finance_invoices i ON i.id=r.template_invoice_id AND i.business_id=r.business_id WHERE r.is_active AND r.next_invoice_date<=? AND (r.end_date IS NULL OR r.end_date>=?) ORDER BY r.next_invoice_date,r.id LIMIT 100").bind(today).bind(today).fetch_all(&self.0).await
    }
    pub async fn generate(&self, b: i64, id: i64, today: NaiveDate) -> sqlx::Result<()> {
        let mut tx = self.0.begin().await?;
        let (template,frequency,date,end)=sqlx::query_as::<_,(i64,String,NaiveDate,Option<NaiveDate>)>("SELECT template_invoice_id,frequency,next_invoice_date,end_date FROM finance_recurring_invoices WHERE id=? AND business_id=? AND is_active AND next_invoice_date<=? AND (end_date IS NULL OR end_date>=?) FOR UPDATE").bind(id).bind(b).bind(today).bind(today).fetch_one(&mut *tx).await?;
        let next = advance(date, &frequency)
            .ok_or_else(|| sqlx::Error::Protocol("invalid invoice frequency".into()))?;
        let number = format!("REC-{id}-{}", date.format("%Y%m%d"));
        let r=sqlx::query("INSERT INTO finance_invoices(owner_id,business_id,invoice_number,customer_id,client_name,client_email,client_address,client_tax_id,status,issue_date,due_date,currency,subtotal,discount_type,discount_value,discount_amount,tax_rate,tax_amount,total,amount_paid,amount_due,notes,terms)
        SELECT business_id,business_id,?,customer_id,client_name,client_email,client_address,client_tax_id,'draft',?,ADDDATE(?,DATEDIFF(due_date,issue_date)),currency,subtotal,discount_type,discount_value,discount_amount,tax_rate,tax_amount,total,0,total,notes,terms FROM finance_invoices WHERE business_id=? AND id=? AND subtotal IS NOT NULL AND discount_value IS NOT NULL AND discount_amount IS NOT NULL AND tax_rate IS NOT NULL AND tax_amount IS NOT NULL AND total IS NOT NULL")
            .bind(number).bind(date).bind(date).bind(b).bind(template).execute(&mut *tx).await?;
        if r.rows_affected() != 1 {
            return Err(sqlx::Error::Protocol(
                "missing or invalid invoice template".into(),
            ));
        }
        sqlx::query("INSERT INTO finance_invoice_items(invoice_id,description,quantity,unit,unit_price,tax_rate,discount_pct,total,sort_order) SELECT ?,description,quantity,unit,unit_price,tax_rate,discount_pct,total,sort_order FROM finance_invoice_items WHERE invoice_id=?").bind(r.last_insert_id()).bind(template).execute(&mut *tx).await?;
        sqlx::query("UPDATE finance_recurring_invoices SET next_invoice_date=?,is_active=? WHERE business_id=? AND id=?").bind(next).bind(end.is_none_or(|d|next<=d)).bind(b).bind(id).execute(&mut *tx).await?;
        tx.commit().await
    }
}
