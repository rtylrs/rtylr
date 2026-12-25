use crate::{domain::advance, wire::*};
use chrono::NaiveDate;
use onion_finance_invoices::domain::draft::{price, Error};
use sqlx::{MySqlPool, Row};
use voxie_contracts::contracts::finance::invoices::v1::types::{CreateInvoiceRequest, InvoiceItem};

/// Returned when a schedule's template cannot be priced. The schedule is paused.
pub const UNPRICEABLE: &str = "recurring invoice template cannot be priced";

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
        let head = sqlx::query("SELECT client_name,COALESCE(client_email,''),COALESCE(client_address,''),COALESCE(client_tax_id,''),COALESCE(NULLIF(currency,''),'USD'),COALESCE(NULLIF(discount_type,''),'fixed'),CAST(COALESCE(discount_value,0) AS DOUBLE),CAST(COALESCE(tax_rate,0) AS DOUBLE),GREATEST(DATEDIFF(due_date,issue_date),0),COALESCE(notes,''),COALESCE(terms,''),customer_id FROM finance_invoices WHERE business_id=? AND id=?")
            .bind(b).bind(template).fetch_optional(&mut *tx).await?
            .ok_or_else(|| sqlx::Error::Protocol("missing or invalid invoice template".into()))?;
        let items = sqlx::query("SELECT l.description,CAST(l.quantity AS DOUBLE),COALESCE(l.unit,''),CAST(l.unit_price AS DOUBLE),CAST(COALESCE(l.tax_rate,0) AS DOUBLE),CAST(COALESCE(l.discount_pct,0) AS DOUBLE) FROM finance_invoice_items l JOIN finance_invoices i ON i.id=l.invoice_id AND i.business_id=? WHERE l.invoice_id=? ORDER BY l.sort_order,l.id")
            .bind(b).bind(template).fetch_all(&mut *tx).await?
            .into_iter()
            .map(|r| Ok(InvoiceItem {
                description: r.try_get(0)?,
                quantity: r.try_get(1)?,
                unit: r.try_get(2)?,
                unit_price: r.try_get(3)?,
                tax_rate: r.try_get(4)?,
                discount_pct: r.try_get(5)?,
                ..Default::default()
            }))
            .collect::<sqlx::Result<Vec<_>>>()?;
        let days: i64 = head.try_get(8)?;
        let mut draft = CreateInvoiceRequest {
            issue_date: date.to_string(),
            due_date: (date + chrono::Days::new(days.max(0) as u64)).to_string(),
            currency: head.try_get(4)?,
            discount_type: head.try_get(5)?,
            discount_value: head.try_get(6)?,
            tax_rate: head.try_get(7)?,
            items,
            ..Default::default()
        };
        // The old Portal saved its default rate on every line and on the invoice
        // as well, which taxed each line twice. With every line at the invoice's
        // rate the intent is plain, so the lines keep it and the invoice drops it.
        if draft.tax_rate > 0.
            && !draft.items.is_empty()
            && draft
                .items
                .iter()
                .all(|item| item.tax_rate == draft.tax_rate)
        {
            draft.tax_rate = 0.;
        }
        // Priced as a new invoice is: stored totals are never copied. The API
        // refuses a negative discount before price() sees it, so it is refused
        // here too, or a legacy one would be charged as a surcharge.
        let priced = if draft.discount_value < 0. {
            Err(Error::Invalid("discount must not be negative".into()))
        } else {
            price(&mut draft)
        };
        let totals = match priced {
            Ok(totals) => totals,
            Err(error) => {
                // Retried daily it would stay first in the due queue for ever,
                // so the schedule is paused instead, and no draft is made.
                sqlx::query("UPDATE finance_recurring_invoices SET is_active=0 WHERE business_id=? AND id=?")
                    .bind(b).bind(id).execute(&mut *tx).await?;
                tx.commit().await?;
                eprintln!("Paused recurring invoice schedule {id} of business {b}: its template cannot be priced: {error:?}");
                return Err(sqlx::Error::Protocol(UNPRICEABLE.into()));
            }
        };
        let money = |v: f64| format!("{v:.2}");
        let r=sqlx::query("INSERT INTO finance_invoices SET owner_id=?,business_id=?,invoice_number=?,customer_id=?,client_name=?,client_email=NULLIF(?,''),client_address=NULLIF(?,''),client_tax_id=NULLIF(?,''),status='draft',issue_date=?,due_date=?,currency=?,subtotal=?,discount_type=?,discount_value=?,discount_amount=?,tax_rate=?,tax_amount=?,total=?,amount_paid=0,amount_due=?,notes=NULLIF(?,''),terms=NULLIF(?,'')")
            .bind(b).bind(b).bind(number).bind(head.try_get::<Option<i64>, _>(11)?)
            .bind(head.try_get::<String, _>(0)?).bind(head.try_get::<String, _>(1)?).bind(head.try_get::<String, _>(2)?).bind(head.try_get::<String, _>(3)?)
            .bind(&draft.issue_date).bind(&draft.due_date).bind(&draft.currency)
            .bind(money(totals.subtotal)).bind(&draft.discount_type).bind(money(draft.discount_value)).bind(money(totals.discount))
            .bind(money(draft.tax_rate)).bind(money(totals.tax)).bind(money(totals.total)).bind(money(totals.total))
            .bind(head.try_get::<String, _>(9)?).bind(head.try_get::<String, _>(10)?)
            .execute(&mut *tx).await?;
        let invoice = r.last_insert_id();
        for item in &draft.items {
            sqlx::query("INSERT INTO finance_invoice_items(invoice_id,description,quantity,unit,unit_price,tax_rate,discount_pct,total,sort_order) VALUES(?,?,?,?,?,?,?,?,?)")
                .bind(invoice).bind(&item.description).bind(format!("{:.3}", item.quantity)).bind(&item.unit)
                .bind(money(item.unit_price)).bind(money(item.tax_rate)).bind(money(item.discount_pct)).bind(money(item.total)).bind(item.sort_order)
                .execute(&mut *tx).await?;
        }
        sqlx::query("UPDATE finance_recurring_invoices SET next_invoice_date=?,is_active=? WHERE business_id=? AND id=?").bind(next).bind(end.is_none_or(|d|next<=d)).bind(b).bind(id).execute(&mut *tx).await?;
        tx.commit().await
    }
}
