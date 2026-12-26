//! Goods that arrive with a Register entry: its item lines, the purchase order they count
//! against and the stock they add at the till's location. All of it runs in the entry's own
//! transaction after its insert, so a retried entry is a duplicate before any of it.

use super::{history, CashMovement, CurrencyAmount, Failure};
use onion_erp_purchases::{domain, infrastructure::receive_at_till};
use onion_erp_stock_transfers::infrastructure::adjustment::{self, Arrival, Receipt};
use serde_json::json;
use sqlx::{MySql, MySqlConnection, MySqlPool, QueryBuilder};
use std::collections::{BTreeSet, HashMap};
use voxie_contracts::contracts::pos::cash::v1::types::RegisterEntryItem;

/// A million units, in thousandths: the most of one product an entry may bring.
const MAX_QUANTITY: i64 = 1_000_000_000;
/// The largest stock total a product holds (`erp_products.stock_quantity` is decimal(10,3)), in
/// thousandths.
const MAX_STOCK: i64 = 9_999_999_999;
/// One billion, in thousandths.
const MAX_COST: i64 = 1_000_000_000_000;
pub(super) const MAX_LINES: usize = 100;

pub(super) struct Line {
    product: i64,
    quantity: CurrencyAmount,
    cost: Option<CurrencyAmount>,
    order_line: Option<i64>,
}

/// The item lines of a request, or None when one is malformed or a product's lines together
/// pass [`MAX_QUANTITY`].
pub(super) fn lines(items: &[RegisterEntryItem], order: Option<i64>) -> Option<Vec<Line>> {
    if items.len() > MAX_LINES {
        return None;
    }
    let lines = items
        .iter()
        .map(|item| {
            let quantity = CurrencyAmount::parse(item.quantity.as_deref()?)
                .ok()
                .filter(|q| q.0 > 0 && q.0 <= MAX_QUANTITY)?;
            let cost = match item.unit_cost.as_deref().map(str::trim) {
                None | Some("") => None,
                Some(raw) => Some(
                    CurrencyAmount::parse(raw)
                        .ok()
                        .filter(|c| (0..=MAX_COST).contains(&c.0))?,
                ),
            };
            let order_line = match item.purchase_order_item_id {
                None => None,
                Some(id) if id > 0 && order.is_some() => Some(id),
                Some(_) => return None,
            };
            Some(Line {
                product: item.product_id.filter(|id| *id > 0)?,
                quantity,
                cost,
                order_line,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    let mut totals = HashMap::<i64, i64>::new();
    for line in &lines {
        let total = totals.entry(line.product).or_default();
        *total += line.quantity.0;
        if *total > MAX_QUANTITY {
            return None;
        }
    }
    Some(lines)
}

/// The products of the arrivals as they stand once locked.
pub(super) struct Locked {
    /// Products whose stock total would pass [`MAX_STOCK`] with what arrived.
    pub(super) full: BTreeSet<i64>,
    /// Products still there. One deleted since the entry's products were first read is not.
    pub(super) found: BTreeSet<i64>,
}

/// Locks the arrivals' products in id order, as the stock write that follows does, and reads
/// them again under the lock.
pub(super) async fn overflowing(
    conn: &mut MySqlConnection,
    b: i64,
    arrivals: &[Arrival],
) -> sqlx::Result<Locked> {
    let mut incoming = HashMap::<i64, i64>::new();
    for line in arrivals {
        *incoming.entry(line.product).or_default() += (line.quantity * 1000.0).round() as i64;
    }
    let products = incoming.keys().copied().collect::<BTreeSet<_>>();
    let mut query = QueryBuilder::new(
        "SELECT id,CAST(stock_quantity AS CHAR) FROM erp_products FORCE INDEX (PRIMARY) WHERE business_id=",
    );
    query.push_bind(b).push(" AND id IN (");
    ids(&mut query, &products);
    let mut full = BTreeSet::new();
    let mut found = BTreeSet::new();
    for (id, total) in query
        .push(" ORDER BY id FOR UPDATE")
        .build_query_as::<(i64, String)>()
        .fetch_all(conn)
        .await?
    {
        let held = CurrencyAmount::parse(&total)
            .map(|v| v.0)
            .unwrap_or(MAX_STOCK);
        if held + incoming[&id] > MAX_STOCK {
            full.insert(id);
        }
        found.insert(id);
    }
    Ok(Locked { full, found })
}

fn ids(query: &mut QueryBuilder<MySql>, ids: &BTreeSet<i64>) {
    let mut list = query.separated(",");
    for id in ids {
        list.push_bind(*id);
    }
    query.push(")");
}

/// A cost the till gave in the entry's currency, in the business's currency. Unknown without
/// the entry's rate.
fn base_cost(e: &CashMovement, cost: CurrencyAmount) -> Option<f64> {
    if e.currency == e.base_currency {
        return Some(cost.float64());
    }
    let rate = e.exchange_rate.as_deref()?.parse::<f64>().ok()?;
    (rate > 0.0).then(|| cost.float64() / rate)
}

/// Whether a cost in the business currency fits a stored cost (below [`MAX_COST`]).
fn storable(cost: f64) -> bool {
    cost.is_finite() && (cost * 1000.0).round() < MAX_COST as f64
}

fn order_failure(error: domain::Error) -> Failure {
    match error {
        domain::Error::Missing => Failure::Missing("Purchase order not found"),
        domain::Error::Reference => Failure::Missing("Purchase order line not found"),
        _ => Failure::Storage,
    }
}

/// Records the goods of the stored entry `e` and adds them to stock. A product or purchase order
/// that is not the business's, or a line not on the order, refuses the entry. An entry may have
/// been made offline, so anything that can change after it was made does not: a purchase order
/// closed, sent to another location or of another supplier, a product deleted, or a stock total
/// that cannot hold more. The goods are kept as lines and History flags them. Returns the
/// purchase order the goods counted against: none when the entry named none or its order was
/// skipped.
pub(super) async fn receive(
    conn: &mut MySqlConnection,
    e: &mut CashMovement,
    items: &[RegisterEntryItem],
    order: Option<i64>,
) -> Result<Option<i64>, Failure> {
    let lines = lines(items, order).ok_or(Failure::Invalid)?;
    // An order without lines is refused when the entry is drafted.
    if lines.is_empty() {
        return Ok(None);
    }
    let b = e.business_id;
    let products = lines
        .iter()
        .map(|line| line.product)
        .collect::<BTreeSet<_>>();
    let mut query = QueryBuilder::new("SELECT id FROM erp_products WHERE business_id=");
    query.push_bind(b).push(" AND id IN (");
    ids(&mut query, &products);
    let own = query
        .build_query_scalar::<i64>()
        .fetch_all(&mut *conn)
        .await?
        .into_iter()
        .collect::<BTreeSet<_>>();
    let gone = products.difference(&own).copied().collect::<BTreeSet<_>>();
    if !gone.is_empty() {
        let mut query = QueryBuilder::new("SELECT COUNT(*) FROM erp_products WHERE id IN (");
        ids(&mut query, &gone);
        if query
            .build_query_scalar::<i64>()
            .fetch_one(&mut *conn)
            .await?
            > 0
        {
            return Err(Failure::Missing("Product not found"));
        }
    }

    let mut flags = Vec::new();
    let flag = |name: &'static str, flags: &mut Vec<&'static str>| {
        if !flags.contains(&name) {
            flags.push(name);
        }
    };
    let mut skipped = false;
    let mut counted = HashMap::new();
    let mut order_lines = HashMap::new();
    if let Some(id) = order {
        let arrived = lines
            .iter()
            .filter_map(|line| Some((line.order_line?, line.product, line.quantity.float64())))
            .collect::<Vec<_>>();
        let actor = domain::Actor {
            business: b,
            id: e.recorded_by_user_id.unwrap_or_default(),
            ip: "",
        };
        let receipt = receive_at_till(conn, &actor, id, e.branch_id, e.supplier_id, &arrived)
            .await
            .map_err(order_failure)?;
        match receipt.skipped {
            Some("closed") => flag("purchase_order_closed", &mut flags),
            Some("location") => flag("purchase_order_location", &mut flags),
            Some(_) => flag("purchase_order_supplier", &mut flags),
            None => {}
        }
        skipped = receipt.skipped.is_some();
        counted = receipt
            .counted
            .into_iter()
            .map(|(line, quantity)| (line, CurrencyAmount((quantity * 1000.0).round() as i64)))
            .collect();
        order_lines = receipt.lines;
    }

    let mut stored = Vec::with_capacity(lines.len());
    let mut arrivals = Vec::with_capacity(lines.len());
    for line in &lines {
        let left = line.order_line.and_then(|id| counted.get_mut(&id));
        let order_line = match left {
            Some(left) if left.0 > 0 => {
                let take = left.0.min(line.quantity.0);
                left.0 -= take;
                if take < line.quantity.0 {
                    flag("purchase_order_exceeded", &mut flags);
                }
                line.order_line
            }
            _ => {
                if line.order_line.is_some() && !skipped {
                    flag("purchase_order_exceeded", &mut flags);
                }
                None
            }
        };
        stored.push(RegisterEntryItem {
            product_id: Some(line.product),
            quantity: Some(line.quantity.format(3)),
            unit_cost: line.cost.map(|cost| cost.format(3)),
            purchase_order_item_id: order_line,
        });
        if own.contains(&line.product) {
            let ordered = line
                .order_line
                .and_then(|id| order_lines.get(&id))
                .map(|(_, cost)| *cost);
            // A till cost converted at a tiny rate may not fit: the order's or product's cost
            // is used instead and a manager is told.
            let converted = line.cost.and_then(|cost| base_cost(e, cost));
            let cost = converted.filter(|cost| storable(*cost));
            if converted.is_some() && cost.is_none() {
                flag("unit_cost_out_of_range", &mut flags);
            }
            arrivals.push(Arrival {
                product: line.product,
                quantity: line.quantity.float64(),
                cost: cost.or(ordered),
            });
        }
    }
    // The till's location is resolved before the products are locked: a POS sale locks the
    // location first, and resolving it may create the row.
    let till = if arrivals.is_empty() {
        None
    } else {
        Some(
            adjustment::till_location(conn, b, e.branch_id)
                .await
                .map_err(|_| Failure::Storage)?,
        )
    };
    if !gone.is_empty() {
        flag("product_missing", &mut flags);
    }
    if lines
        .iter()
        .any(|line| line.cost.is_some_and(|cost| cost.0 == 0))
    {
        flag("unit_cost_zero", &mut flags);
    }
    // An entry may have been queued offline, so a product that cannot hold more is flagged for
    // a manager instead of refusing the entry or failing it on every retry.
    if !arrivals.is_empty() {
        let locked = overflowing(conn, b, &arrivals).await?;
        // The products were first read without a lock, so one may have been deleted since. It
        // gets no stock, like a product already gone when the entry came in.
        if arrivals
            .iter()
            .any(|line| !locked.found.contains(&line.product))
        {
            arrivals.retain(|line| locked.found.contains(&line.product));
            flag("product_missing", &mut flags);
        }
        if !locked.full.is_empty() {
            arrivals.retain(|line| !locked.full.contains(&line.product));
            flag("stock_overflow", &mut flags);
        }
    }

    if !stored.is_empty() {
        let mut insert = QueryBuilder::<MySql>::new(
            "INSERT INTO pos_register_entry_items
             (business_id,entry_id,line_no,product_id,quantity,unit_cost,purchase_order_item_id) ",
        );
        insert.push_values(stored.iter().enumerate(), |mut row, (index, item)| {
            row.push_bind(b)
                .push_bind(e.id)
                .push_bind(index as i64 + 1)
                .push_bind(item.product_id)
                .push_bind(item.quantity.as_deref())
                .push_bind(item.unit_cost.as_deref())
                .push_bind(item.purchase_order_item_id);
        });
        insert.build().execute(&mut *conn).await?;
    }
    if let Some(id) = order {
        sqlx::query(
            "INSERT INTO pos_register_entry_links(business_id,entry_id,kind,record_id)
             VALUES(?,?,'purchase_order',?)",
        )
        .bind(b)
        .bind(e.id)
        .bind(id)
        .execute(&mut *conn)
        .await?;
    }
    let mut location = None;
    if let (Some(at), false) = (till, arrivals.is_empty()) {
        let note = format!("Register entry {}", e.id);
        let receipt = Receipt {
            reference_type: "pos_register_entry",
            reference_id: e.id,
            channel: "pos",
            note: &note,
            employee: Some(e.employee_id),
        };
        adjustment::receive_for(conn, b, at, &receipt, arrivals)
            .await
            .map_err(|_| Failure::Storage)?;
        location = Some(at);
    }
    e.purchase_order_id = order;
    e.items = stored;
    let state = json!({
        "purchase_order_id": order,
        "stock_location_id": location,
        "items": e.items.iter().map(|item| json!({
            "product_id": item.product_id,
            "quantity": item.quantity,
            "unit_cost": item.unit_cost,
            "purchase_order_item_id": item.purchase_order_item_id,
        })).collect::<Vec<_>>(),
    });
    history::goods(conn, e, &flags, history::compact(state)).await?;
    Ok(order.filter(|_| !skipped))
}

/// Fills in the goods of an entry recorded earlier.
pub(super) async fn load(pool: &MySqlPool, e: &mut CashMovement) -> sqlx::Result<()> {
    let rows = sqlx::query_as::<_, (i64, String, Option<String>, Option<i64>)>(
        "SELECT product_id,CAST(quantity AS CHAR),CAST(unit_cost AS CHAR),purchase_order_item_id
         FROM pos_register_entry_items WHERE business_id=? AND entry_id=? ORDER BY line_no",
    )
    .bind(e.business_id)
    .bind(e.id)
    .fetch_all(pool)
    .await?;
    e.items = rows
        .into_iter()
        .map(|(product, quantity, cost, order_line)| RegisterEntryItem {
            product_id: Some(product),
            quantity: Some(quantity),
            unit_cost: cost,
            purchase_order_item_id: order_line,
        })
        .collect();
    e.purchase_order_id = sqlx::query_scalar(
        "SELECT record_id FROM pos_register_entry_links
         WHERE business_id=? AND entry_id=? AND kind='purchase_order' ORDER BY id LIMIT 1",
    )
    .bind(e.business_id)
    .bind(e.id)
    .fetch_optional(pool)
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_till_cost_is_kept_in_the_business_currency() {
        let entry = |currency: &str, rate: Option<&str>| CashMovement {
            currency: currency.into(),
            base_currency: "USD".into(),
            exchange_rate: rate.map(Into::into),
            ..Default::default()
        };
        let cost = CurrencyAmount::parse("179000").unwrap();
        assert_eq!(base_cost(&entry("USD", None), cost), Some(179000.0));
        assert_eq!(base_cost(&entry("LBP", Some("89500")), cost), Some(2.0));
        assert_eq!(base_cost(&entry("LBP", None), cost), None);
        assert_eq!(base_cost(&entry("LBP", Some("0")), cost), None);
    }

    #[test]
    fn a_till_cost_too_large_to_store_is_not_kept() {
        assert!(storable(999_999_999.999));
        assert!(!storable(1_000_000_000.0));
        assert!(!storable(f64::INFINITY));
        assert!(!storable(f64::NAN));
        let entry = CashMovement {
            currency: "LBP".into(),
            base_currency: "USD".into(),
            exchange_rate: Some("0.000001".into()),
            ..Default::default()
        };
        let cost = CurrencyAmount::parse("179000").unwrap();
        assert!(base_cost(&entry, cost).is_some_and(|cost| !storable(cost)));
    }
}
