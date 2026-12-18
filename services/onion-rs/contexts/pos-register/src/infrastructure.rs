use crate::domain::{overdue, pattern, Page};
use onion_platform::money::{format_cents, from_string};
use sqlx::{MySqlPool, Row};
use voxie_contracts::contracts::pos::{
    bill::v1::types::{ListRegisterOpenBillsResponse, RegisterBill},
    expense_category::v1::types::{ListRegisterExpenseCategoriesResponse, RegisterExpenseCategory},
    invoice::v1::types::{ListRegisterOpenInvoicesResponse, RegisterInvoice},
    purchase_order::v1::types::{
        ListRegisterOpenPurchaseOrdersResponse, RegisterPurchaseOrder, RegisterPurchaseOrderItem,
    },
    supplier::v1::types::{ListRegisterSuppliersResponse, RegisterSupplier},
};
pub struct Catalog(pub MySqlPool);
fn money(raw: &str) -> sqlx::Result<String> {
    from_string(raw)
        .map(format_cents)
        .ok_or_else(|| sqlx::Error::Protocol("invalid register balance".into()))
}
impl Catalog {
    pub async fn categories(&self, p: Page) -> sqlx::Result<ListRegisterExpenseCategoriesResponse> {
        let mut categories=sqlx::query_as::<_,(i64,String,String)>("SELECT id,name,COALESCE(color,'') FROM finance_expense_categories WHERE business_id=? ORDER BY name,id LIMIT ? OFFSET ?")
            .bind(p.business).bind(p.limit+1).bind(p.offset).fetch_all(&self.0).await?.into_iter().map(|(id,name,color)|RegisterExpenseCategory{id,name,color}).collect();
        let has_more = p.trim(&mut categories);
        Ok(ListRegisterExpenseCategoriesResponse {
            categories,
            has_more,
        })
    }
    pub async fn find_supplier(
        &self,
        b: i64,
        name: &str,
    ) -> sqlx::Result<Option<RegisterSupplier>> {
        Ok(sqlx::query_as::<_,(i64,String,String)>("SELECT id,name,COALESCE(phone,'') FROM erp_suppliers WHERE business_id=? AND is_active=TRUE AND name=? ORDER BY id LIMIT 1")
            .bind(b).bind(name).fetch_optional(&self.0).await?.map(|(id,name,phone)|RegisterSupplier{id,name,phone}))
    }
    pub async fn suppliers(
        &self,
        p: Page,
        query: &str,
    ) -> sqlx::Result<ListRegisterSuppliersResponse> {
        let mut suppliers=sqlx::query_as::<_,(i64,String,String)>("SELECT id,name,COALESCE(phone,'') FROM erp_suppliers WHERE business_id=? AND is_active=TRUE AND name LIKE ? ORDER BY name,id LIMIT ? OFFSET ?")
            .bind(p.business).bind(pattern(query)).bind(p.limit+1).bind(p.offset).fetch_all(&self.0).await?.into_iter().map(|(id,name,phone)|RegisterSupplier{id,name,phone}).collect();
        let has_more = p.trim(&mut suppliers);
        Ok(ListRegisterSuppliersResponse {
            suppliers,
            has_more,
        })
    }
    pub async fn invoices(&self, p: Page) -> sqlx::Result<ListRegisterOpenInvoicesResponse> {
        let rows=sqlx::query("SELECT id,invoice_number,CAST(amount_due AS CHAR) due,COALESCE(currency,'USD') currency,due_date,status FROM finance_invoices
            WHERE business_id=? AND customer_id=? AND status IN ('sent','viewed','partial','overdue') AND amount_due>0 ORDER BY due_date,id LIMIT ? OFFSET ?")
            .bind(p.business).bind(p.party).bind(p.limit+1).bind(p.offset).fetch_all(&self.0).await?;
        let today = chrono::Utc::now().date_naive();
        let mut invoices = Vec::new();
        for r in rows {
            let date: chrono::NaiveDate = r.try_get("due_date")?;
            invoices.push(RegisterInvoice {
                id: r.try_get("id")?,
                invoice_number: r.try_get("invoice_number")?,
                amount_due: money(r.try_get("due")?)?,
                currency: r.try_get("currency")?,
                due_date: date.to_string(),
                overdue: overdue(r.try_get("status")?, date, today),
            });
        }
        let has_more = p.trim(&mut invoices);
        Ok(ListRegisterOpenInvoicesResponse { invoices, has_more })
    }
    pub async fn bills(&self, p: Page) -> sqlx::Result<ListRegisterOpenBillsResponse> {
        let rows=sqlx::query("SELECT id,purchase_order_id,CAST(amount AS CHAR) owed,COALESCE(currency,'USD') currency,due_date,status,COALESCE(description,'') description FROM finance_bills
            WHERE business_id=? AND supplier_id=? AND status IN ('pending','overdue') ORDER BY due_date,id LIMIT ? OFFSET ?")
            .bind(p.business).bind(p.party).bind(p.limit+1).bind(p.offset).fetch_all(&self.0).await?;
        let today = chrono::Utc::now().date_naive();
        let mut bills = Vec::new();
        for r in rows {
            let date: chrono::NaiveDate = r.try_get("due_date")?;
            bills.push(RegisterBill {
                id: r.try_get("id")?,
                purchase_order_id: r.try_get("purchase_order_id")?,
                description: r.try_get("description")?,
                amount_owed: money(r.try_get("owed")?)?,
                currency: r.try_get("currency")?,
                due_date: date.to_string(),
                overdue: overdue(r.try_get("status")?, date, today),
            });
        }
        let has_more = p.trim(&mut bills);
        Ok(ListRegisterOpenBillsResponse { bills, has_more })
    }
    pub async fn purchases(&self, p: Page) -> sqlx::Result<ListRegisterOpenPurchaseOrdersResponse> {
        let mut rows=sqlx::query_as::<_,(i64,String,Option<chrono::NaiveDate>)>("SELECT id,po_number,expected_delivery FROM erp_purchase_orders
            WHERE business_id=? AND supplier_id=? AND status IN ('sent','approved','partial') AND (destination_location_id IS NULL OR destination_location_id=?)
            ORDER BY expected_delivery IS NULL,expected_delivery,id LIMIT ? OFFSET ?")
            .bind(p.business).bind(p.party).bind(p.location).bind(p.limit+1).bind(p.offset).fetch_all(&self.0).await?;
        let has_more = p.trim(&mut rows);
        let mut purchase_orders = Vec::new();
        for (id, po_number, delivery) in rows {
            let lines=sqlx::query("SELECT i.id,i.product_id,COALESCE(pr.name,'') product_name,COALESCE(pr.unit,'') unit,
                CAST(i.quantity_ordered AS CHAR) qty,CAST(COALESCE(i.quantity_received,0) AS CHAR) received,
                CAST(CAST(GREATEST(i.quantity_ordered-COALESCE(i.quantity_received,0),0) AS DECIMAL(19,3)) AS CHAR) remaining
                FROM erp_purchase_order_items i JOIN erp_purchase_orders po ON po.id=i.purchase_order_id
                LEFT JOIN erp_products pr ON pr.business_id=po.business_id AND pr.id=i.product_id
                WHERE po.business_id=? AND i.purchase_order_id=? ORDER BY i.id LIMIT 500").bind(p.business).bind(id).fetch_all(&self.0).await?;
            let mut items = Vec::new();
            for r in lines {
                items.push(RegisterPurchaseOrderItem {
                    id: r.try_get("id")?,
                    product_id: r.try_get("product_id")?,
                    product_name: r.try_get("product_name")?,
                    unit: r.try_get("unit")?,
                    quantity_ordered: r.try_get("qty")?,
                    quantity_received: r.try_get("received")?,
                    quantity_expected: r.try_get("remaining")?,
                });
            }
            purchase_orders.push(RegisterPurchaseOrder {
                id,
                po_number,
                expected_delivery: delivery.map(|d| d.to_string()).unwrap_or_default(),
                items,
            });
        }
        Ok(ListRegisterOpenPurchaseOrdersResponse {
            purchase_orders,
            has_more,
        })
    }
}
