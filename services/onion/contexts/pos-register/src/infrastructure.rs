use crate::domain::{overdue, pattern, Page};
mod menu;
#[cfg(test)]
mod menu_tests;
pub use menu::MenuWriteError;
mod stock;
use onion_platform::money::CurrencyAmount;
use sqlx::{MySql, MySqlPool, QueryBuilder, Row};
use std::collections::HashMap;
use voxie_contracts::contracts::pos::{
    bill::v1::types::{ListRegisterOpenBillsResponse, RegisterBill},
    customer::v1::types::Customer,
    expense_category::v1::types::{ListRegisterExpenseCategoriesResponse, RegisterExpenseCategory},
    invoice::v1::types::{ListRegisterOpenInvoicesResponse, RegisterInvoice},
    product::v1::types::{ListRegisterProductsResponse, RegisterProduct},
    purchase_order::v1::types::{
        ListRegisterOpenPurchaseOrdersResponse, RegisterPurchaseOrder, RegisterPurchaseOrderItem,
    },
    supplier::v1::types::{ListRegisterSuppliersResponse, RegisterSupplier},
};
pub struct Catalog(pub MySqlPool);
fn money(raw: &str) -> sqlx::Result<String> {
    CurrencyAmount::from_column(raw)
        .map(CurrencyAmount::plain)
        .map_err(|_| sqlx::Error::Protocol("invalid register balance".into()))
}
/// Selling or wasting the product takes something out of stock: a counted ingredient of its current
/// recipe, or itself when it has none.
const TAKES_STOCK: &str = " AND IF(
    EXISTS (SELECT 1 FROM erp_recipes r JOIN erp_recipe_lines l ON l.business_id=r.business_id AND l.recipe_id=r.id
        WHERE r.business_id=erp_products.business_id AND r.product_id=erp_products.id
        AND r.version=(SELECT MAX(v.version) FROM erp_recipes v WHERE v.business_id=r.business_id AND v.product_id=r.product_id)),
    EXISTS (SELECT 1 FROM erp_recipes r JOIN erp_recipe_lines l ON l.business_id=r.business_id AND l.recipe_id=r.id
        JOIN erp_products i ON i.business_id=l.business_id AND i.id=l.ingredient_product_id AND i.track_inventory=TRUE
        WHERE r.business_id=erp_products.business_id AND r.product_id=erp_products.id AND l.quantity>0
        AND r.version=(SELECT MAX(v.version) FROM erp_recipes v WHERE v.business_id=r.business_id AND v.product_id=r.product_id)),
    COALESCE(track_inventory,FALSE)=TRUE)";
impl Catalog {
    pub async fn products(
        &self,
        p: Page,
        query: &str,
        takes_stock: bool,
    ) -> sqlx::Result<ListRegisterProductsResponse> {
        let search = pattern(query);
        let filter = if takes_stock { TAKES_STOCK } else { "" };
        let mut products=sqlx::query_as::<_,(i64,String,String,String,bool)>(sqlx::AssertSqlSafe(format!("SELECT id,name,COALESCE(sku,''),COALESCE(unit,''),is_supply FROM erp_products
            WHERE business_id=? AND is_active=TRUE AND (name LIKE ? OR sku LIKE ?){filter} ORDER BY is_supply DESC,name,id LIMIT ? OFFSET ?")))
            .bind(p.business).bind(&search).bind(&search).bind(p.limit+1).bind(p.offset).fetch_all(&self.0).await?.into_iter()
            .map(|(id,name,sku,unit,is_supply)|RegisterProduct{id,name,sku,unit,is_supply}).collect();
        let has_more = p.trim(&mut products);
        Ok(ListRegisterProductsResponse { products, has_more })
    }
    pub async fn contacts(&self, b: i64, query: &str) -> sqlx::Result<Vec<Customer>> {
        let base="SELECT id,first_name,COALESCE(last_name,''),COALESCE(email,''),COALESCE(phone,''),CAST(COALESCE(loyalty_points,0) AS SIGNED) FROM crm_customers WHERE business_id=?";
        let filter = if query.is_empty() {
            ""
        } else {
            r" AND (phone=? OR email=? OR first_name LIKE ? ESCAPE '\\' OR last_name LIKE ? ESCAPE '\\' OR email LIKE ? ESCAPE '\\' OR phone LIKE ? ESCAPE '\\' OR (?<>'' AND MATCH(first_name,last_name,email,phone) AGAINST (? IN BOOLEAN MODE)))"
        };
        let sql = format!("{base}{filter} ORDER BY first_name LIMIT 20");
        let mut stmt = sqlx::query_as::<_, (i64, String, String, String, String, i64)>(
            sqlx::AssertSqlSafe(sql.as_str()),
        )
        .bind(b);
        let like = pattern(query);
        let terms = crate::domain::prefix(query);
        if !query.is_empty() {
            stmt = stmt
                .bind(query)
                .bind(query)
                .bind(&like)
                .bind(&like)
                .bind(&like)
                .bind(&like)
                .bind(&terms)
                .bind(&terms);
        }
        stmt.fetch_all(&self.0)
            .await?
            .into_iter()
            .map(|(id, first_name, last_name, email, phone, points)| {
                let loyalty_points =
                    Some(i32::try_from(points).map_err(|e| sqlx::Error::Decode(e.into()))?);
                Ok(Customer {
                    id,
                    first_name,
                    last_name,
                    email,
                    phone,
                    loyalty_points,
                })
            })
            .collect()
    }
    pub async fn create_contact(
        &self,
        b: i64,
        owner: i64,
        c: &Customer,
        marketing_opt_in: bool,
    ) -> sqlx::Result<i64> {
        let mut tx = self.0.begin().await?;
        let result=sqlx::query("INSERT INTO crm_customers(owner_id,business_id,first_name,last_name,email,phone,tags,loyalty_tier,is_active)
            VALUES(?,?,?,NULLIF(?,''),NULLIF(?,''),NULLIF(?,''),'null','bronze',TRUE)")
            .bind(owner).bind(b).bind(&c.first_name).bind(&c.last_name).bind(&c.email).bind(&c.phone).execute(&mut *tx).await?;
        let id =
            i64::try_from(result.last_insert_id()).map_err(|e| sqlx::Error::Decode(e.into()))?;
        if marketing_opt_in {
            onion_platform::customers::opt_in(&mut tx, b, id).await?;
        }
        tx.commit().await?;
        Ok(id)
    }
    pub async fn categories(&self, p: Page) -> sqlx::Result<ListRegisterExpenseCategoriesResponse> {
        let mut categories=sqlx::query_as::<_,(i64,String,String)>("SELECT id,name,COALESCE(color,'') FROM finance_expense_categories WHERE business_id=? ORDER BY name,id LIMIT ? OFFSET ?")
            .bind(p.business).bind(p.limit+1).bind(p.offset).fetch_all(&self.0).await?.into_iter().map(|(id,name,color)|RegisterExpenseCategory{id,name,color}).collect();
        let has_more = p.trim(&mut categories);
        Ok(ListRegisterExpenseCategoriesResponse {
            categories,
            has_more,
        })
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
        let mut items = self
            .purchase_items(p.business, rows.iter().map(|(id, ..)| *id))
            .await?;
        let purchase_orders = rows
            .into_iter()
            .map(|(id, po_number, delivery)| RegisterPurchaseOrder {
                id,
                po_number,
                expected_delivery: delivery.map(|d| d.to_string()).unwrap_or_default(),
                items: items.remove(&id).unwrap_or_default(),
            })
            .collect();
        Ok(ListRegisterOpenPurchaseOrdersResponse {
            purchase_orders,
            has_more,
        })
    }
    async fn purchase_items(
        &self,
        b: i64,
        orders: impl Iterator<Item = i64>,
    ) -> sqlx::Result<HashMap<i64, Vec<RegisterPurchaseOrderItem>>> {
        let mut items = HashMap::<i64, Vec<_>>::new();
        let mut query = QueryBuilder::<MySql>::new(
            "SELECT i.purchase_order_id,i.id,i.product_id,COALESCE(pr.name,'') product_name,COALESCE(pr.unit,'') unit,
            CAST(i.quantity_ordered AS CHAR) qty,CAST(COALESCE(i.quantity_received,0) AS CHAR) received,
            CAST(CAST(GREATEST(i.quantity_ordered-COALESCE(i.quantity_received,0),0) AS DECIMAL(19,3)) AS CHAR) remaining
            FROM (SELECT l.*,ROW_NUMBER() OVER (PARTITION BY l.purchase_order_id ORDER BY l.id) line
                FROM erp_purchase_order_items l WHERE l.purchase_order_id IN (",
        );
        let mut ids = query.separated(",");
        let mut any = false;
        for id in orders {
            any = true;
            ids.push_bind(id);
        }
        if !any {
            return Ok(items);
        }
        query
            .push(
                ")) i JOIN erp_purchase_orders po ON po.id=i.purchase_order_id
            LEFT JOIN erp_products pr ON pr.business_id=po.business_id AND pr.id=i.product_id
            WHERE i.line<=500 AND po.business_id=",
            )
            .push_bind(b)
            .push(" ORDER BY i.purchase_order_id,i.id");
        for r in query.build().fetch_all(&self.0).await? {
            items
                .entry(r.try_get("purchase_order_id")?)
                .or_default()
                .push(RegisterPurchaseOrderItem {
                    id: r.try_get("id")?,
                    product_id: r.try_get("product_id")?,
                    product_name: r.try_get("product_name")?,
                    unit: r.try_get("unit")?,
                    quantity_ordered: r.try_get("qty")?,
                    quantity_received: r.try_get("received")?,
                    quantity_expected: r.try_get("remaining")?,
                });
        }
        Ok(items)
    }
}
