use super::Store;
use crate::{
    domain::draft::{price, round, Error},
    wire::CreateInvoiceRequest,
};
use onion_finance_quotes::infrastructure::allocate_invoice_number;
use onion_platform::booking_outbox::{contact_dedupe_key, contact_payload, CustomerContact};

async fn publish_invoice_contact(
    tx: &mut sqlx::mysql::MySqlTransaction<'_>,
    business_id: i64,
    invoice_id: i64,
    name: &str,
    email: &str,
) -> Result<(), Error> {
    let contact = CustomerContact {
        name,
        email,
        phone: "",
    };
    let payload = contact_payload(&contact);
    let dedupe_key = contact_dedupe_key("finance_invoice", invoice_id, &payload);
    if dedupe_key.len() > 183 {
        return Err(Error::Storage);
    }
    sqlx::query(
        "INSERT INTO finance_outbox \
           (business_id, event_type, subject_type, subject_id, payload, dedupe_key, occurred_at) \
         VALUES (?, 'customer_contact_captured', 'finance_invoice', ?, ?, ?, ?) \
         ON DUPLICATE KEY UPDATE id = id",
    )
    .bind(business_id)
    .bind(invoice_id)
    .bind(payload)
    .bind(dedupe_key)
    .bind(chrono::Utc::now().naive_utc())
    .execute(&mut **tx)
    .await?;
    Ok(())
}
impl Store {
    pub async fn save(
        &self,
        b: i64,
        actor: i64,
        id: Option<i64>,
        mut f: CreateInvoiceRequest,
    ) -> Result<i64, Error> {
        let mut tx = self.0.begin().await?;
        let mut paid = 0.;
        let mut project = f.project_id.filter(|v| *v > 0);
        let mut customer = f.customer_id.filter(|v| *v > 0);
        if let Some(id) = id {
            let (status,prior,linked,amount)=sqlx::query_as::<_,(String,Option<i64>,Option<i64>,f64)>("SELECT COALESCE(status,''),project_id,customer_id,CAST(COALESCE(amount_paid,0) AS DOUBLE) FROM finance_invoices WHERE business_id=? AND id=? FOR UPDATE").bind(b).bind(id).fetch_optional(&mut *tx).await?.ok_or(Error::Missing)?;
            if status != "draft" {
                return Err(Error::Locked);
            }
            if f.project_id.is_none() {
                project = prior
            }
            customer = linked;
            paid = amount;
        } else if let Some(c) = customer {
            let (name,email,address)=sqlx::query_as::<_,(String,String,String)>("SELECT CONCAT_WS(' ',first_name,last_name),COALESCE(email,''),COALESCE(address,'') FROM crm_customers WHERE business_id=? AND id=? AND is_active=TRUE").bind(b).bind(c).fetch_optional(&mut *tx).await?.ok_or(Error::Customer)?;
            f.client_name = name.trim().into();
            f.client_email = email;
            if !address.is_empty() {
                f.client_address = address
            }
        }
        if let Some(p) = f.project_id.filter(|v| *v > 0) {
            sqlx::query("SELECT id FROM flow_projects WHERE business_id=? AND id=? FOR SHARE")
                .bind(b)
                .bind(p)
                .fetch_optional(&mut *tx)
                .await?
                .ok_or(Error::Project)?;
        }
        let totals = price(&mut f)?;
        let contact_name = f.client_name.clone();
        let contact_email = f.client_email.clone();
        let fields="client_name=?,client_email=NULLIF(?,''),client_address=NULLIF(?,''),client_tax_id=NULLIF(?,''),customer_id=?,project_id=?,issue_date=?,due_date=?,currency=?,subtotal=?,discount_type=?,discount_value=?,discount_amount=?,tax_rate=?,tax_amount=?,total=?,amount_due=?,notes=NULLIF(?,''),terms=NULLIF(?,'')";
        let statement = if id.is_some() {
            format!("UPDATE finance_invoices SET {fields} WHERE business_id=? AND id=? AND status='draft'")
        } else {
            format!("INSERT INTO finance_invoices SET {fields},business_id=?,owner_id=?,created_by=?,invoice_number=?,status='draft',amount_paid=0")
        };
        let money = |v: f64| format!("{v:.2}");
        let query = sqlx::query(sqlx::AssertSqlSafe(statement.as_str()))
            .bind(f.client_name)
            .bind(f.client_email)
            .bind(f.client_address)
            .bind(f.client_tax_id)
            .bind(customer)
            .bind(project)
            .bind(f.issue_date)
            .bind(f.due_date)
            .bind(f.currency)
            .bind(money(totals.subtotal))
            .bind(f.discount_type)
            .bind(money(f.discount_value))
            .bind(money(totals.discount))
            .bind(money(f.tax_rate))
            .bind(money(totals.tax))
            .bind(money(totals.total))
            .bind(money(round(totals.total - paid)))
            .bind(f.notes)
            .bind(f.terms)
            .bind(b);
        let id = if let Some(id) = id {
            query.bind(id).execute(&mut *tx).await?;
            sqlx::query("DELETE FROM finance_invoice_items WHERE invoice_id=?")
                .bind(id)
                .execute(&mut *tx)
                .await?;
            id
        } else {
            let number = allocate_invoice_number(&mut tx, b, totals.year)
                .await
                .map_err(|_| Error::Storage)?;
            query
                .bind(b)
                .bind(actor)
                .bind(number)
                .execute(&mut *tx)
                .await?
                .last_insert_id() as i64
        };
        for batch in f.items.chunks(500) {
            sqlx::QueryBuilder::<sqlx::MySql>::new("INSERT INTO finance_invoice_items(invoice_id,description,quantity,unit,unit_price,tax_rate,discount_pct,total,sort_order) ")
                .push_values(batch, |mut row, item| {
                    row.push_bind(id)
                        .push_bind(&item.description)
                        // quantity is decimal(10,3): two decimals would round 2.125 to 2.12.
                        .push_bind(format!("{:.3}", item.quantity))
                        .push_bind(&item.unit)
                        .push_bind(money(item.unit_price))
                        .push_bind(money(item.tax_rate))
                        .push_bind(money(item.discount_pct))
                        .push_bind(money(item.total))
                        .push_bind(item.sort_order);
                })
                .build()
                .execute(&mut *tx)
                .await?;
        }
        publish_invoice_contact(&mut tx, b, id, &contact_name, &contact_email).await?;
        tx.commit().await?;
        Ok(id)
    }
}
