use crate::{domain::Page, wire::*};
use onion_platform::search;
use sqlx::{mysql::MySqlRow, MySqlPool, QueryBuilder, Row};
mod draft;
pub mod pos_charge;
pub struct Store(pub MySqlPool);
const SUMMARY: &str = "SELECT id,invoice_number,client_name,COALESCE(status,'') status,
 DATE_FORMAT(issue_date,'%Y-%m-%d') issued,DATE_FORMAT(due_date,'%Y-%m-%d') due,
 COALESCE(DATE_FORMAT(paid_date,'%Y-%m-%d'),'') paid,COALESCE(currency,'') currency,
 CAST(COALESCE(total,0) AS DOUBLE) total,CAST(COALESCE(amount_paid,0) AS DOUBLE) amount_paid,
 CAST(COALESCE(amount_due,0) AS DOUBLE) amount_due,project_id,
 COALESCE(DATE_FORMAT(created_at,'%Y-%m-%dT%H:%i:%sZ'),'0001-01-01T00:00:00Z') created";
fn summary(r: &MySqlRow) -> sqlx::Result<InvoiceSummary> {
    Ok(InvoiceSummary {
        id: r.try_get("id")?,
        invoice_number: r.try_get("invoice_number")?,
        client_name: r.try_get("client_name")?,
        status: r.try_get("status")?,
        issue_date: r.try_get("issued")?,
        due_date: r.try_get("due")?,
        paid_date: r.try_get("paid")?,
        currency: r.try_get("currency")?,
        total: r.try_get("total")?,
        amount_paid: r.try_get("amount_paid")?,
        amount_due: r.try_get("amount_due")?,
        created_at: r.try_get("created")?,
        project_id: r.try_get("project_id")?,
    })
}
impl Store {
    pub async fn candidates(
        &self,
        today: chrono::NaiveDate,
    ) -> sqlx::Result<Vec<crate::domain::Candidate>> {
        // The same days as `Candidate::stage`, so invoices already notified do not come back.
        sqlx::query("SELECT id,business_id,invoice_number,client_name,COALESCE(currency,''),CAST(amount_due AS DOUBLE),due_date,created_by,overdue_notice_stage FROM finance_invoices WHERE status IN ('sent','viewed','partial','overdue') AND amount_due>0 AND overdue_notice_stage<CASE WHEN DATEDIFF(?,due_date) BETWEEN 1 AND 3 THEN 1 WHEN DATEDIFF(?,due_date) BETWEEN 7 AND 9 THEN 2 WHEN DATEDIFF(?,due_date) BETWEEN 30 AND 32 THEN 3 ELSE 0 END ORDER BY business_id,id")
            .bind(today).bind(today).bind(today).fetch_all(&self.0).await?.into_iter().map(|r|Ok(crate::domain::Candidate{id:r.try_get(0)?,business:r.try_get(1)?,number:r.try_get(2)?,client:r.try_get(3)?,currency:r.try_get(4)?,amount:r.try_get(5)?,due:r.try_get(6)?,creator:r.try_get(7)?,previous:r.try_get(8)?})).collect()
    }
    /// Invoices, with their business, that still wait as overdue although they are paid or cancelled.
    pub async fn settled_overdue(&self) -> sqlx::Result<Vec<(i64, i64)>> {
        sqlx::query_as(
            "SELECT DISTINCT n.business_id,n.subject_id FROM hub_notifications n
             JOIN finance_invoices i ON i.business_id=n.business_id AND i.id=n.subject_id
             WHERE n.app='finance' AND n.subject_type='finance_invoice' AND n.event_type='finance.invoice.overdue'
               AND n.needs_action=TRUE AND n.resolved_at IS NULL
               AND (i.amount_due<=0 OR i.status IN ('void','cancelled'))
             ORDER BY n.business_id,n.subject_id LIMIT 1000",
        )
        .fetch_all(&self.0)
        .await
    }
    pub async fn claim(&self, b: i64, id: i64, stage: i8) -> sqlx::Result<bool> {
        Ok(sqlx::query("UPDATE finance_invoices SET overdue_notice_stage=?,updated_at=updated_at WHERE business_id=? AND id=? AND overdue_notice_stage<?").bind(stage).bind(b).bind(id).bind(stage).execute(&self.0).await?.rows_affected()==1)
    }
    pub async fn send(&self, b: i64, i: &InvoiceDetail) -> sqlx::Result<()> {
        use onion_notifications::domain::{
            delivery::html,
            email::{layout, text},
        };
        use onion_platform::email::queue::{enqueue, Message};
        sqlx::query("UPDATE finance_invoices SET status='sent' WHERE business_id=? AND id=? AND status NOT IN ('paid','partial','void','cancelled')").bind(b).bind(i.id).execute(&self.0).await?;
        if i.client_email.is_empty() {
            return Ok(());
        }
        let subject = format!("Invoice {} from rtylr", i.invoice_number);
        let content=format!("<h1>Invoice {}</h1>\n<p>Hi {}, here's your invoice for <strong>{:.2} {}</strong>.</p>\n<p>Due by <strong>{}</strong>.</p>\n\n<p class=\"muted\">Questions? Reply to this email and we'll help you out.</p>",html(&i.invoice_number),html(&i.client_name),i.total,html(&i.currency),html(&i.due_date));
        let body = layout("en", "ltr", &subject, &content);
        enqueue(
            &self.0,
            &Message {
                priority: 5,
                to: i.client_email.clone(),
                subject,
                text: text(&body),
                html: body,
                ..Default::default()
            },
        )
        .await
    }
    pub async fn notice(
        &self,
        b: i64,
        id: i64,
    ) -> sqlx::Result<(Option<i64>, String, String, bool)> {
        sqlx::query_as("SELECT created_by,invoice_number,client_name,COALESCE(amount_due,0)<=0 FROM finance_invoices WHERE business_id=? AND id=?").bind(b).bind(id).fetch_one(&self.0).await
    }
    pub async fn pay(
        &self,
        b: i64,
        p: crate::payments::RecordPaymentRequest,
    ) -> Result<RecordPaymentResponsePayload, crate::domain::PaymentError> {
        use crate::domain::PaymentError;
        use onion_platform::money::{cents_from_column, format_cents};
        let invoice_id = p.invoice_id;
        let mut tx = self.0.begin().await?;
        let (status,total,paid)=sqlx::query_as::<_,(String,String,String)>("SELECT COALESCE(status,''),CAST(COALESCE(total,0) AS CHAR),CAST(COALESCE(amount_paid,0) AS CHAR) FROM finance_invoices WHERE business_id=? AND id=? FOR UPDATE").bind(b).bind(invoice_id).fetch_optional(&mut *tx).await?.ok_or(PaymentError::Missing)?;
        if !p.reference.trim().is_empty() {
            if let Some(r)=sqlx::query("SELECT id,CAST(amount AS DOUBLE),COALESCE(currency,''),DATE_FORMAT(payment_date,'%Y-%m-%d'),method,reference,COALESCE(notes,'') FROM finance_payments WHERE business_id=? AND invoice_id=? AND reference=?").bind(b).bind(invoice_id).bind(&p.reference).fetch_optional(&mut *tx).await?{
                return Ok(RecordPaymentResponsePayload{id:r.try_get(0)?,invoice_id,amount:r.try_get(1)?,currency:r.try_get(2)?,payment_date:r.try_get(3)?,method:r.try_get(4)?,reference:r.try_get(5)?,notes:r.try_get(6)?})
            }
        }
        if matches!(status.as_str(), "paid" | "cancelled" | "void") {
            return Err(PaymentError::Closed);
        }
        let read = |raw: &str| cents_from_column(raw).ok_or(PaymentError::Storage);
        let (total, paid) = (read(&total)?, read(&paid)?);
        let cents = (p.amount * 100.).round() as i64;
        if cents > total - paid {
            return Err(PaymentError::Excess);
        }
        let due = total - paid - cents;
        let id=sqlx::query("INSERT INTO finance_payments(owner_id,business_id,invoice_id,amount,currency,payment_date,method,reference,notes) VALUES(?,?,?,?,?,?,?,?,NULLIF(?,''))").bind(b).bind(b).bind(invoice_id).bind(format!("{:.2}",p.amount)).bind(&p.currency).bind(&p.payment_date).bind(&p.method).bind(&p.reference).bind(&p.notes).execute(&mut *tx).await?.last_insert_id() as i64;
        sqlx::query("UPDATE finance_invoices SET amount_paid=?,amount_due=?,status=?,paid_date=IF(?,?,paid_date) WHERE business_id=? AND id=?").bind(format_cents(paid+cents)).bind(format_cents(due)).bind(if due==0{"paid"}else{"partial"}).bind(due==0).bind(&p.payment_date).bind(b).bind(invoice_id).execute(&mut *tx).await?;
        tx.commit().await?;
        Ok(RecordPaymentResponsePayload {
            id,
            invoice_id,
            amount: p.amount,
            currency: p.currency,
            payment_date: p.payment_date,
            method: p.method,
            reference: p.reference,
            notes: p.notes,
        })
    }
    /// What a customer's payment at the till paid on each invoice, by its Register entry.
    pub async fn till_payments(
        &self,
        b: i64,
        entry: i64,
    ) -> sqlx::Result<Vec<RecordPaymentResponsePayload>> {
        sqlx::query("SELECT id,invoice_id,CAST(amount AS DOUBLE),COALESCE(currency,''),DATE_FORMAT(payment_date,'%Y-%m-%d'),method,reference,COALESCE(notes,'') FROM finance_payments WHERE business_id=? AND reference=? ORDER BY id LIMIT 500")
            .bind(b)
            .bind(format!("pos-register-{entry}"))
            .fetch_all(&self.0)
            .await?
            .iter()
            .map(|r| {
                Ok(RecordPaymentResponsePayload {
                    id: r.try_get(0)?,
                    invoice_id: r.try_get(1)?,
                    amount: r.try_get(2)?,
                    currency: r.try_get(3)?,
                    payment_date: r.try_get(4)?,
                    method: r.try_get(5)?,
                    reference: r.try_get(6)?,
                    notes: r.try_get(7)?,
                })
            })
            .collect()
    }
    pub async fn status(&self, b: i64, id: i64, to: &str) -> sqlx::Result<bool> {
        let mut tx = self.0.begin().await?;
        let from=sqlx::query_scalar::<_,String>("SELECT COALESCE(status,'') FROM finance_invoices WHERE business_id=? AND id=? FOR UPDATE").bind(b).bind(id).fetch_one(&mut *tx).await?;
        if !crate::domain::transition(&from, to) {
            return Ok(false);
        }
        // Transitions from partial are accepted, but the payment guard leaves the row unchanged.
        if from != "partial" {
            sqlx::query("UPDATE finance_invoices SET status=? WHERE business_id=? AND id=?")
                .bind(to)
                .bind(b)
                .bind(id)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        Ok(true)
    }
    pub async fn project(
        &self,
        b: i64,
        id: i64,
        project: i64,
    ) -> Result<(), crate::domain::ProjectError> {
        use crate::domain::{editable_project, ProjectError};
        let mut tx = self.0.begin().await?;
        if project > 0 {
            sqlx::query("SELECT id FROM flow_projects WHERE business_id=? AND id=? FOR SHARE")
                .bind(b)
                .bind(project)
                .fetch_optional(&mut *tx)
                .await?
                .ok_or(ProjectError::Missing)?;
        }
        let status=sqlx::query_scalar::<_,String>("SELECT COALESCE(status,'') FROM finance_invoices WHERE business_id=? AND id=? FOR UPDATE").bind(b).bind(id).fetch_optional(&mut *tx).await?.ok_or(ProjectError::Invoice)?;
        editable_project(&status)?;
        sqlx::query("UPDATE finance_invoices SET project_id=? WHERE business_id=? AND id=?")
            .bind((project > 0).then_some(project))
            .bind(b)
            .bind(id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(())
    }
    pub async fn delete_draft(&self, b: i64, id: i64) -> sqlx::Result<()> {
        sqlx::query("DELETE FROM finance_invoices WHERE business_id=? AND id=? AND status='draft'")
            .bind(b)
            .bind(id)
            .execute(&self.0)
            .await?;
        Ok(())
    }
    pub async fn list(&self, b: i64, f: ListInvoicesRequest) -> sqlx::Result<ListInvoicesResponse> {
        let p = Page::new(f.page, f.page_size);
        let mut q = QueryBuilder::new(SUMMARY);
        q.push(" FROM finance_invoices WHERE business_id=")
            .push_bind(b);
        if let Some(id) = f.customer_id.filter(|v| *v > 0) {
            q.push(" AND customer_id=").push_bind(id);
        } else if let Some(id) = f.project_id.filter(|v| *v > 0) {
            q.push(" AND project_id=").push_bind(id);
        }
        for (condition, value) in [
            (" AND status=", f.status),
            (" AND issue_date>=", f.date_from),
            (" AND issue_date<=", f.date_to),
        ] {
            if !value.is_empty() {
                q.push(condition).push_bind(value);
            }
        }
        let term = f.search.trim();
        if !term.is_empty() {
            q.push(" AND (invoice_number=")
                .push_bind(term)
                .push(" OR client_email=")
                .push_bind(term);
            let prefix = search::prefix(term);
            if !prefix.is_empty() {
                q.push(" OR MATCH(invoice_number,client_name,client_email) AGAINST (")
                    .push_bind(prefix)
                    .push(" IN BOOLEAN MODE)");
            }
            q.push(")");
        }
        q.push(" ORDER BY created_at DESC,id DESC LIMIT ")
            .push_bind(p.limit + 1)
            .push(" OFFSET ")
            .push_bind(p.offset);
        let mut invoices = q
            .build()
            .fetch_all(&self.0)
            .await?
            .iter()
            .map(summary)
            .collect::<sqlx::Result<Vec<_>>>()?;
        let has_more = p.trim(&mut invoices);
        Ok(ListInvoicesResponse {
            invoices,
            page: p.number,
            page_size: p.size,
            has_more,
        })
    }
    pub async fn billable(&self, b: i64, p: Page) -> sqlx::Result<ListBillableTimeEntriesResponse> {
        let filter="FROM hr_time_entries WHERE business_id=? AND is_billable=TRUE AND status='approved' AND billable_invoice_id IS NULL";
        let page=format!("SELECT id,employee_id,project_id,task_id,DATE_FORMAT(date,'%Y-%m-%d'),CAST(duration_minutes AS SIGNED),COALESCE(description,''),COALESCE(source,'') {filter} ORDER BY date,id LIMIT ? OFFSET ?");
        let summary =
            format!("SELECT COUNT(*),CAST(COALESCE(SUM(duration_minutes),0) AS SIGNED) {filter}");
        let (rows, (total, total_minutes)) = tokio::try_join!(
            sqlx::query(sqlx::AssertSqlSafe(page.as_str()))
                .bind(b)
                .bind(p.limit + 1)
                .bind(p.offset)
                .fetch_all(&self.0),
            sqlx::query_as::<_, (i64, i64)>(sqlx::AssertSqlSafe(summary.as_str()))
                .bind(b)
                .fetch_one(&self.0),
        )?;
        let mut entries = rows
            .into_iter()
            .map(|r| {
                Ok(BillableTimeEntry {
                    id: r.try_get(0)?,
                    employee_id: r.try_get(1)?,
                    project_id: r.try_get(2)?,
                    task_id: r.try_get(3)?,
                    date: r.try_get(4)?,
                    duration_minutes: r.try_get(5)?,
                    description: r.try_get(6)?,
                    source: r.try_get(7)?,
                    is_billable: true,
                    status: "approved".into(),
                })
            })
            .collect::<sqlx::Result<Vec<_>>>()?;
        let has_more = p.trim(&mut entries);
        Ok(ListBillableTimeEntriesResponse {
            entries,
            total,
            total_minutes,
            page: p.number,
            page_size: p.size,
            has_more,
        })
    }
    pub async fn detail(&self, b: i64, id: i64) -> sqlx::Result<GetInvoiceResponse> {
        let r=sqlx::query(sqlx::AssertSqlSafe(format!("{SUMMARY},owner_id,customer_id,COALESCE(client_email,'') email,COALESCE(client_address,'') address,COALESCE(client_tax_id,'') tax_id,
        CAST(COALESCE(subtotal,0) AS DOUBLE) subtotal,COALESCE(discount_type,'') discount_type,
        CAST(COALESCE(discount_value,0) AS DOUBLE) discount_value,CAST(COALESCE(discount_amount,0) AS DOUBLE) discount_amount,
        CAST(COALESCE(tax_rate,0) AS DOUBLE) tax_rate,CAST(COALESCE(tax_amount,0) AS DOUBLE) tax_amount,
        COALESCE(notes,'') notes,COALESCE(terms,'') terms,COALESCE(DATE_FORMAT(updated_at,'%Y-%m-%dT%H:%i:%sZ'),'0001-01-01T00:00:00Z') updated
        FROM finance_invoices WHERE business_id=? AND id=?"))).bind(b).bind(id).fetch_one(&self.0).await?;
        let v = summary(&r)?;
        let items = async {
            sqlx::query("SELECT description,CAST(quantity AS DOUBLE),COALESCE(unit,''),CAST(unit_price AS DOUBLE),CAST(COALESCE(tax_rate,0) AS DOUBLE),CAST(COALESCE(discount_pct,0) AS DOUBLE),CAST(COALESCE(sort_order,0) AS SIGNED),CAST(total AS DOUBLE) FROM finance_invoice_items WHERE invoice_id=? ORDER BY sort_order,id LIMIT 500").bind(id).fetch_all(&self.0).await
        };
        let payments = async {
            sqlx::query("SELECT id,CAST(amount AS DOUBLE),COALESCE(currency,''),DATE_FORMAT(payment_date,'%Y-%m-%d'),COALESCE(method,''),COALESCE(reference,''),COALESCE(notes,'') FROM finance_payments WHERE business_id=? AND invoice_id=? ORDER BY payment_date,id LIMIT 500").bind(b).bind(id).fetch_all(&self.0).await
        };
        let (items, payments) = tokio::try_join!(items, payments)?;
        let items = items
            .into_iter()
            .map(|r| {
                Ok(InvoiceItem {
                    description: r.try_get(0)?,
                    quantity: r.try_get(1)?,
                    unit: r.try_get(2)?,
                    unit_price: r.try_get(3)?,
                    tax_rate: r.try_get(4)?,
                    discount_pct: r.try_get(5)?,
                    sort_order: r.try_get(6)?,
                    total: r.try_get(7)?,
                })
            })
            .collect::<sqlx::Result<_>>()?;
        let payments = payments
            .into_iter()
            .map(|r| {
                Ok(Payment {
                    id: r.try_get(0)?,
                    amount: r.try_get(1)?,
                    currency: r.try_get(2)?,
                    payment_date: r.try_get(3)?,
                    method: r.try_get(4)?,
                    reference: r.try_get(5)?,
                    notes: r.try_get(6)?,
                })
            })
            .collect::<sqlx::Result<_>>()?;
        let invoice = InvoiceDetail {
            id,
            owner_id: r.try_get("owner_id")?,
            customer_id: r.try_get("customer_id")?,
            project_id: v.project_id,
            invoice_number: v.invoice_number,
            client_name: v.client_name,
            client_email: r.try_get("email")?,
            client_address: r.try_get("address")?,
            client_tax_id: r.try_get("tax_id")?,
            status: v.status,
            issue_date: v.issue_date,
            due_date: v.due_date,
            paid_date: v.paid_date,
            currency: v.currency,
            subtotal: r.try_get("subtotal")?,
            discount_type: r.try_get("discount_type")?,
            discount_value: r.try_get("discount_value")?,
            discount_amount: r.try_get("discount_amount")?,
            tax_rate: r.try_get("tax_rate")?,
            tax_amount: r.try_get("tax_amount")?,
            total: v.total,
            amount_paid: v.amount_paid,
            amount_due: v.amount_due,
            notes: r.try_get("notes")?,
            terms: r.try_get("terms")?,
            created_at: v.created_at,
            updated_at: r.try_get("updated")?,
            items,
        };
        Ok(GetInvoiceResponse {
            invoice: Some(Box::new(invoice)),
            payments,
        })
    }
}
