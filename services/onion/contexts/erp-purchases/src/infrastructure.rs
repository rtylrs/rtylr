use crate::{
    domain::{self, Actor, Error},
    wire::*,
};
use onion_activity::infrastructure::entity_history;
use onion_erp_stock_transfers::infrastructure::adjustment;
use onion_platform::erp_outbox::Mutation;
use serde_json::{json, Value};
use sqlx::{mysql::MySqlRow, MySql, MySqlConnection, MySqlPool, QueryBuilder, Row};
use std::collections::{BTreeSet, HashMap};
pub struct Store(pub MySqlPool);
const SELECT:&str="SELECT id,owner_id,supplier_id,po_number,CAST(status AS CHAR),CAST(subtotal AS DOUBLE),CAST(tax_amount AS DOUBLE),CAST(total AS DOUBLE),
 DATE_FORMAT(expected_delivery,'%Y-%m-%d'),DATE_FORMAT(received_at,'%Y-%m-%dT%H:%i:%sZ'),notes,created_by,
 DATE_FORMAT(created_at,'%Y-%m-%dT%H:%i:%sZ'),DATE_FORMAT(updated_at,'%Y-%m-%dT%H:%i:%sZ'),currency FROM erp_purchase_orders WHERE business_id=?";
fn order(row: MySqlRow) -> sqlx::Result<PurchaseOrder> {
    let stamp = |i: usize| {
        row.try_get::<Option<String>, _>(i)
            .map(|v| v.unwrap_or_else(|| "0001-01-01T00:00:00Z".into()))
    };
    Ok(PurchaseOrder {
        id: row.try_get(0)?,
        owner_id: row.try_get(1)?,
        supplier_id: row.try_get(2)?,
        po_number: row.try_get(3)?,
        status: row.try_get::<Option<String>, _>(4)?.unwrap_or_default(),
        subtotal: row.try_get::<Option<f64>, _>(5)?.unwrap_or_default(),
        tax_amount: row.try_get::<Option<f64>, _>(6)?.unwrap_or_default(),
        total: row.try_get::<Option<f64>, _>(7)?.unwrap_or_default(),
        expected_delivery: row.try_get(8)?,
        received_at: row.try_get(9)?,
        notes: row.try_get::<Option<String>, _>(10)?.unwrap_or_default(),
        created_by: row.try_get::<Option<i64>, _>(11)?.unwrap_or_default(),
        created_at: stamp(12)?,
        updated_at: stamp(13)?,
        currency: row.try_get(14)?,
        items: vec![],
    })
}
async fn detail(
    conn: &mut MySqlConnection,
    b: i64,
    id: i64,
    lock: bool,
) -> Result<PurchaseOrder, Error> {
    let sql = format!("{SELECT} AND id=? {}", if lock { "FOR UPDATE" } else { "" });
    let mut po = order(
        sqlx::query(sqlx::AssertSqlSafe(sql.as_str()))
            .bind(b)
            .bind(id)
            .fetch_optional(&mut *conn)
            .await?
            .ok_or(Error::Missing)?,
    )?;
    let rows=sqlx::query_as::<_,(i64,i64,f64,Option<f64>,f64,f64)>("SELECT id,product_id,CAST(quantity_ordered AS DOUBLE),CAST(quantity_received AS DOUBLE),CAST(unit_cost AS DOUBLE),CAST(total_cost AS DOUBLE) FROM erp_purchase_order_items WHERE purchase_order_id=? ORDER BY id").bind(id).fetch_all(conn).await?;
    for (line, product_id, quantity_ordered, received, unit_cost, total_cost) in rows {
        po.items.push(PurchaseOrderItem {
            id: line,
            purchase_order_id: id,
            product_id,
            quantity_ordered,
            quantity_received: received.unwrap_or_default(),
            unit_cost,
            total_cost,
        });
    }
    Ok(po)
}
fn snapshot(b: i64, p: &PurchaseOrder) -> Value {
    let items=p.items.iter().map(|i|json!({"id":i.id,"purchase_order_id":p.id,"product_id":i.product_id,"quantity_ordered":i.quantity_ordered,"quantity_received":i.quantity_received,"unit_cost":i.unit_cost,"total_cost":i.total_cost})).collect::<Vec<_>>();
    json!({"id":p.id,"business_id":b,"owner_id":p.owner_id,"supplier_id":p.supplier_id,"po_number":p.po_number,"status":p.status,"subtotal":p.subtotal,"tax_amount":p.tax_amount,"total":p.total,"expected_delivery":p.expected_delivery.as_ref().map(|v|format!("{v}T00:00:00Z")),"received_at":p.received_at,"notes":p.notes,"created_by":p.created_by,"created_at":p.created_at,"updated_at":p.updated_at,"items":items})
}
async fn audit(
    conn: &mut MySqlConnection,
    a: &Actor<'_>,
    id: i64,
    action: &str,
    old: Value,
    new: Value,
) -> sqlx::Result<()> {
    Mutation {
        business_id: a.business,
        actor_id: a.id,
        ip: a.ip,
        entity: "purchase_order",
        entity_id: id,
        action,
        old,
        new,
    }
    .append(conn)
    .await
}
/// Refuses any product that is not the business's own.
async fn check_products(
    conn: &mut MySqlConnection,
    b: i64,
    items: &[CreatePurchaseOrderItemRequest],
) -> Result<(), Error> {
    let products = items
        .iter()
        .map(|line| line.product_id)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>();
    for batch in products.chunks(500) {
        let mut query =
            QueryBuilder::<MySql>::new("SELECT COUNT(*) FROM erp_products WHERE business_id=");
        query.push_bind(b).push(" AND id IN (");
        let mut ids = query.separated(",");
        for id in batch {
            ids.push_bind(*id);
        }
        let found: i64 = query
            .push(")")
            .build_query_scalar()
            .fetch_one(&mut *conn)
            .await?;
        if found != batch.len() as i64 {
            return Err(Error::Reference);
        }
    }
    Ok(())
}

/// Writes an order's lines and sets its subtotal to the sum of the stored line totals, so
/// the header always agrees with the lines once MySQL has rounded them.
async fn write_lines(
    conn: &mut MySqlConnection,
    b: i64,
    id: i64,
    items: &[CreatePurchaseOrderItemRequest],
) -> Result<(), Error> {
    for batch in items.chunks(500) {
        QueryBuilder::<MySql>::new("INSERT INTO erp_purchase_order_items(purchase_order_id,product_id,quantity_ordered,quantity_received,unit_cost,total_cost) ")
            .push_values(batch, |mut row, line| {
                let quantity = line.quantity_ordered.to_string();
                let cost = line.unit_cost.to_string();
                row.push_bind(id)
                    .push_bind(line.product_id)
                    .push("CAST(")
                    .push_bind_unseparated(quantity.clone())
                    .push_unseparated(" AS DECIMAL(10,3))")
                    .push("0")
                    .push("CAST(")
                    .push_bind_unseparated(cost.clone())
                    .push_unseparated(" AS DECIMAL(10,2))")
                    .push("ROUND(CAST(")
                    .push_bind_unseparated(quantity)
                    .push_unseparated(" AS DECIMAL(10,3))*CAST(")
                    .push_bind_unseparated(cost)
                    .push_unseparated(" AS DECIMAL(10,2)),2)");
            })
            .build()
            .execute(&mut *conn)
            .await?;
    }
    // Checked on MySQL's exact decimals, with the tax the order already has.
    let too_large: i64 = sqlx::query_scalar(
        "SELECT CAST((SELECT COALESCE(SUM(total_cost),0) FROM erp_purchase_order_items
           WHERE purchase_order_id=?)+tax_amount > 99999999.99 AS SIGNED)
         FROM erp_purchase_orders WHERE business_id=? AND id=?",
    )
    .bind(id)
    .bind(b)
    .bind(id)
    .fetch_one(&mut *conn)
    .await?;
    if too_large != 0 {
        return Err(Error::TooLarge);
    }
    sqlx::query(
        "UPDATE erp_purchase_orders SET subtotal=(SELECT COALESCE(SUM(total_cost),0)
           FROM erp_purchase_order_items WHERE purchase_order_id=?),total=subtotal+tax_amount
         WHERE business_id=? AND id=?",
    )
    .bind(id)
    .bind(b)
    .bind(id)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

fn lines_json(p: &PurchaseOrder) -> Value {
    let items = p
        .items
        .iter()
        .map(|i| json!({"product_id":i.product_id,"quantity_ordered":i.quantity_ordered,"unit_cost":i.unit_cost,"total_cost":i.total_cost}))
        .collect::<Vec<_>>();
    json!({"items":items,"subtotal":p.subtotal,"total":p.total})
}

impl Store {
    pub async fn list(
        &self,
        b: i64,
        status: &str,
        page: i32,
        size: i32,
    ) -> sqlx::Result<ListPurchaseOrdersResponse> {
        let offset = (page - 1).wrapping_mul(size);
        let sql = format!(
            "{SELECT} AND (?='' OR status=?) ORDER BY created_at DESC,id DESC LIMIT ? OFFSET ?"
        );
        let mut rows = sqlx::query(sqlx::AssertSqlSafe(sql.as_str()))
            .bind(b)
            .bind(status)
            .bind(status)
            .bind(size + 1)
            .bind(offset)
            .fetch_all(&self.0)
            .await?;
        let has_more = rows.len() > size as usize;
        rows.truncate(size as usize);
        let purchase_orders = rows.into_iter().map(order).collect::<sqlx::Result<_>>()?;
        Ok(ListPurchaseOrdersResponse {
            purchase_orders,
            page,
            page_size: size,
            has_more,
        })
    }
    pub async fn get(&self, b: i64, id: i64) -> Result<PurchaseOrder, Error> {
        let mut conn = self.0.acquire().await?;
        detail(&mut conn, b, id, false).await
    }
    /// The order with the names a reader needs. The creator is named only
    /// while they own or belong to the business, and the location only when
    /// it is one of the business's own.
    pub async fn view(&self, b: i64, id: i64) -> Result<GetPurchaseOrderResponse, Error> {
        let mut conn = self.0.acquire().await?;
        let po = detail(&mut conn, b, id, false).await?;
        let (creator, location) = sqlx::query_as::<_, (Option<String>, Option<String>)>(
            "SELECT (SELECT NULLIF(TRIM(u.full_name),'') FROM users u WHERE u.id=po.created_by
                 AND (b.owner_id=u.id OR EXISTS(SELECT 1 FROM authorization_business_members m
                   WHERE m.business_id=po.business_id AND m.user_id=u.id))),
               (SELECT l.name FROM pos_locations l WHERE l.id=po.destination_location_id AND l.business_id=po.business_id)
             FROM erp_purchase_orders po LEFT JOIN businesses b ON b.id=po.business_id
             WHERE po.business_id=? AND po.id=?",
        )
        .bind(b)
        .bind(id)
        .fetch_optional(&mut *conn)
        .await?
        .unwrap_or_default();
        Ok(GetPurchaseOrderResponse {
            purchase_order: Some(Box::new(po)),
            created_by_name: creator,
            destination_location_name: location,
        })
    }
    /// The order's recorded changes, from the activity log the worker fills from
    /// `erp_outbox`, so a change can take a few seconds to appear.
    pub async fn history(&self, b: i64, id: i64) -> Result<GetPurchaseOrderHistoryResponse, Error> {
        sqlx::query("SELECT id FROM erp_purchase_orders WHERE business_id=? AND id=?")
            .bind(b)
            .bind(id)
            .fetch_optional(&self.0)
            .await?
            .ok_or(Error::Missing)?;
        let events = entity_history(&self.0, b, "erp", "purchase_order", id, 200)
            .await?
            .into_iter()
            .map(|event| PurchaseOrderHistoryEvent {
                kind: domain::history_kind(&event.action, event.status.as_deref()).into(),
                has_actor: event.user_id > 0,
                actor_name: event.user_name,
                occurred_at: event
                    .created_at
                    .map(|at| at.format("%Y-%m-%dT%H:%M:%SZ").to_string()),
            })
            .collect();
        Ok(GetPurchaseOrderHistoryResponse { events })
    }
    pub async fn create(&self, a: &Actor<'_>, f: CreatePurchaseOrderRequest) -> Result<i64, Error> {
        let b = a.business;
        let mut tx = self.0.begin().await?;
        sqlx::query("SELECT id FROM erp_suppliers WHERE business_id=? AND id=?")
            .bind(b)
            .bind(f.supplier_id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(Error::Reference)?;
        check_products(&mut tx, b, &f.items).await?;
        let items = f
            .items
            .iter()
            .map(|line| json!({"product_id":line.product_id,"quantity_ordered":line.quantity_ordered,"unit_cost":line.unit_cost}))
            .collect::<Vec<_>>();
        let rate = match &f.currency {
            None => "1".to_owned(),
            Some(code) => {
                if code.len() != 3 || !code.bytes().all(|c| c.is_ascii_uppercase()) {
                    return Err(Error::Invalid);
                }
                let base = sqlx::query_scalar::<_, String>(
                    "SELECT COALESCE(NULLIF(UPPER(TRIM(currency)),''),'USD') FROM businesses WHERE id=?",
                )
                .bind(b)
                .fetch_one(&mut *tx)
                .await?;
                if code == &base {
                    "1".to_owned()
                } else {
                    if !onion_platform::feature_flags::enabled(
                        &mut tx,
                        "app.erp.purchaseCurrency",
                        b,
                        a.id,
                    )
                    .await?
                    {
                        return Err(Error::CurrencyDisabled);
                    }
                    sqlx::query_scalar::<_, String>(
                        "SELECT CAST(COALESCE(r.manual_rate,r.auto_rate) AS CHAR)
                         FROM business_currencies c JOIN business_exchange_rates r
                           ON r.business_id=c.business_id AND r.code=c.code
                         WHERE c.business_id=? AND c.code=? AND c.removed_at IS NULL
                           AND COALESCE(r.manual_rate,r.auto_rate)>0",
                    )
                    .bind(b)
                    .bind(code)
                    .fetch_optional(&mut *tx)
                    .await?
                    .ok_or(Error::Invalid)?
                }
            }
        };
        let result=sqlx::query("INSERT INTO erp_purchase_orders(owner_id,business_id,supplier_id,po_number,currency,exchange_rate,status,subtotal,tax_amount,total,expected_delivery,notes,created_by) VALUES(?,?,?,?,?,?,'draft',0,?,?,?,NULLIF(?,''),?)")
        .bind(a.id).bind(b).bind(f.supplier_id).bind(&f.po_number).bind(&f.currency).bind(&rate).bind(format!("{:.2}",f.tax_amount)).bind(format!("{:.2}",f.tax_amount)).bind(&f.expected_delivery).bind(&f.notes).bind(a.id).execute(&mut *tx).await?;
        let id = i64::try_from(result.last_insert_id()).map_err(|_| Error::Storage)?;
        write_lines(&mut tx, b, id, &f.items).await?;
        audit(&mut tx,a,id,"created",Value::Null,json!({"supplier_id":f.supplier_id,"po_number":f.po_number,"currency":f.currency,"exchange_rate":rate,"tax_amount":f.tax_amount,"expected_delivery":f.expected_delivery,"notes":f.notes,"items":items})).await?;
        tx.commit().await?;
        Ok(id)
    }
    /// Replaces a draft's lines. Returns false when they already match, so a repeated save
    /// writes nothing and adds nothing to the history.
    pub async fn replace_items(
        &self,
        a: &Actor<'_>,
        id: i64,
        items: &[CreatePurchaseOrderItemRequest],
    ) -> Result<bool, Error> {
        let b = a.business;
        let mut tx = self.0.begin().await?;
        let po = detail(&mut tx, b, id, true).await?;
        if po.status != "draft" || po.items.iter().any(|line| line.quantity_received > 0.) {
            return Err(Error::NotDraft);
        }
        check_products(&mut tx, b, items).await?;
        sqlx::query(
            "DELETE i FROM erp_purchase_order_items i JOIN erp_purchase_orders po
               ON po.id=i.purchase_order_id WHERE po.business_id=? AND po.id=?",
        )
        .bind(b)
        .bind(id)
        .execute(&mut *tx)
        .await?;
        write_lines(&mut tx, b, id, items).await?;
        // Compared with what MySQL stored, so its rounding decides: when nothing changed,
        // the rollback leaves the lines, the editor and the history as they were.
        let after = detail(&mut tx, b, id, false).await?;
        let line = |l: &PurchaseOrderItem| (l.product_id, l.quantity_ordered, l.unit_cost);
        if after.items.len() == po.items.len()
            && after
                .items
                .iter()
                .zip(&po.items)
                .all(|(new, old)| line(new) == line(old))
        {
            return Ok(false);
        }
        sqlx::query("UPDATE erp_purchase_orders SET last_edited_by=?,updated_at=CURRENT_TIMESTAMP WHERE business_id=? AND id=?")
            .bind(a.id)
            .bind(b)
            .bind(id)
            .execute(&mut *tx)
            .await?;
        audit(
            &mut tx,
            a,
            id,
            "items_changed",
            lines_json(&po),
            lines_json(&after),
        )
        .await?;
        tx.commit().await?;
        Ok(true)
    }
    pub async fn change(
        &self,
        a: &Actor<'_>,
        id: i64,
        f: UpdatePurchaseOrderStatusBody,
        approving: bool,
    ) -> Result<(), Error> {
        let b = a.business;
        let mut tx = self.0.begin().await?;
        let po = detail(&mut tx, b, id, true).await?;
        if approving {
            // Whoever wrote the lines, at creation or by a later edit, cannot approve them.
            let editor: i64 = sqlx::query_scalar(
                "SELECT COALESCE(last_edited_by,0) FROM erp_purchase_orders WHERE business_id=? AND id=? FOR UPDATE",
            )
            .bind(b)
            .bind(id)
            .fetch_one(&mut *tx)
            .await?;
            if po.created_by == a.id || editor == a.id {
                return Err(Error::SelfApproval);
            }
        }
        let (next, action, old) = if f.status == "received" {
            match po.status.as_str() {
                "received" => return Err(Error::Received),
                "cancelled" => return Err(Error::Invalid),
                _ => {}
            }
            let location =
                adjustment::receiving_location(&mut tx, b, f.warehouse_id.unwrap_or_default())
                    .await?;
            let mut plan = record_receipt(&mut tx, &po, &f.items).await?;
            let rate = receipt_rate(&mut tx, b, &po).await?;
            for line in plan.lines.values_mut() {
                line.cost /= rate;
            }
            adjustment::receive(&mut tx, b, location, id, plan.lines.into_values()).await?;
            (plan.status, "received", snapshot(b, &po))
        } else {
            if !domain::transition(&po.status, &f.status, approving)? {
                return Ok(());
            }
            (
                f.status.as_str(),
                if approving {
                    "approved"
                } else {
                    "status_changed"
                },
                json!({"status":po.status}),
            )
        };
        settle(&mut tx, a, id, next, action, old).await?;
        tx.commit().await?;
        Ok(())
    }
}
// Both receiving paths value stock in base units at the order's original quote.
async fn receipt_rate(
    conn: &mut MySqlConnection,
    business: i64,
    po: &PurchaseOrder,
) -> Result<f64, Error> {
    if po.currency.is_none() {
        return Ok(1.);
    }
    let rate = sqlx::query_scalar::<_, f64>(
        "SELECT CAST(exchange_rate AS DOUBLE) FROM erp_purchase_orders WHERE business_id=? AND id=?",
    )
    .bind(business)
    .bind(po.id)
    .fetch_one(conn)
    .await?;
    if rate <= 0. {
        return Err(Error::Invalid);
    }
    Ok(rate)
}
/// Writes the quantities received so far on a purchase order the caller has locked.
async fn record_receipt(
    conn: &mut MySqlConnection,
    po: &PurchaseOrder,
    submitted: &[PurchaseOrderItem],
) -> Result<domain::Plan, Error> {
    let plan = domain::plan(&po.items, submitted)?;
    for batch in plan.updates.chunks(200) {
        let mut query = QueryBuilder::<MySql>::new(
            "UPDATE erp_purchase_order_items SET quantity_received=CASE id",
        );
        for (line, qty) in batch {
            query
                .push(" WHEN ")
                .push_bind(*line)
                .push(" THEN ")
                .push_bind(qty.to_string());
        }
        query
            .push(" END WHERE purchase_order_id=")
            .push_bind(po.id)
            .push(" AND id IN (");
        let mut ids = query.separated(",");
        for (line, _) in batch {
            ids.push_bind(*line);
        }
        query.push(")").build().execute(&mut *conn).await?;
    }
    Ok(plan)
}
async fn settle(
    conn: &mut MySqlConnection,
    a: &Actor<'_>,
    id: i64,
    next: &str,
    action: &str,
    old: Value,
) -> Result<(), Error> {
    sqlx::query("UPDATE erp_purchase_orders SET status=?,received_at=IF(?='received',NOW(),received_at) WHERE business_id=? AND id=?").bind(next).bind(next).bind(a.business).bind(id).execute(&mut *conn).await?;
    audit(conn, a, id, action, old, json!({"status":next})).await?;
    Ok(())
}
/// Goods of a purchase order checked in at a till.
pub struct TillReceipt {
    /// Why nothing counted against the order: it was already received in full or cancelled
    /// (`closed`), it goes to another location (`location`), or it is another supplier's
    /// (`supplier`).
    pub skipped: Option<&'static str>,
    /// How much of what arrived counted against each order line.
    pub counted: HashMap<i64, f64>,
    /// The product and unit cost of each order line.
    pub lines: HashMap<i64, (i64, f64)>,
}
fn thousandths(value: f64) -> f64 {
    (value * 1000.).round() / 1000.
}
/// Counts goods that arrived at POS location `location` against a purchase order, inside the
/// caller's transaction. `arrived` names order lines with the product and quantity that came;
/// what goes past a line's ordered quantity is left out. Nothing counts when the order goes to
/// another location, or to another supplier than `supplier` when one is given.
pub async fn receive_at_till(
    conn: &mut MySqlConnection,
    a: &Actor<'_>,
    id: i64,
    location: i64,
    supplier: Option<i64>,
    arrived: &[(i64, i64, f64)],
) -> Result<TillReceipt, Error> {
    let b = a.business;
    let po = detail(conn, b, id, true).await?;
    let (owner, destination) = sqlx::query_as::<_, (i64, Option<i64>)>(
        "SELECT supplier_id,destination_location_id FROM erp_purchase_orders WHERE business_id=? AND id=?",
    )
    .bind(b)
    .bind(id)
    .fetch_one(&mut *conn)
    .await?;
    let rate = receipt_rate(conn, b, &po).await?;
    let lines = po
        .items
        .iter()
        .map(|line| (line.id, (line.product_id, line.unit_cost / rate)))
        .collect::<HashMap<_, _>>();
    let mut wanted = HashMap::<i64, f64>::new();
    for &(line, product, quantity) in arrived {
        if lines.get(&line).is_none_or(|(owned, _)| *owned != product) {
            return Err(Error::Reference);
        }
        *wanted.entry(line).or_default() += quantity;
    }
    let mut receipt = TillReceipt {
        skipped: if matches!(po.status.as_str(), "received" | "cancelled") {
            Some("closed")
        } else if destination.is_some_and(|to| to != location) {
            Some("location")
        } else if supplier.is_some_and(|id| id != owner) {
            Some("supplier")
        } else {
            None
        },
        counted: HashMap::new(),
        lines,
    };
    if receipt.skipped.is_some() {
        return Ok(receipt);
    }
    let mut submitted = po.items.clone();
    for line in &mut submitted {
        let open = thousandths((line.quantity_ordered - line.quantity_received).max(0.));
        let take = thousandths(wanted.get(&line.id).copied().unwrap_or_default().min(open));
        if take > 0. {
            receipt.counted.insert(line.id, take);
            line.quantity_received = thousandths(line.quantity_received + take);
        }
    }
    if receipt.counted.is_empty() {
        return Ok(receipt);
    }
    let plan = record_receipt(conn, &po, &submitted).await?;
    settle(conn, a, id, plan.status, "received", snapshot(b, &po)).await?;
    Ok(receipt)
}
