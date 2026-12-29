use super::{
    lock_products, post, post_one, warehouse_location_id, Entry, Movement, Products, References,
};
use sqlx::{MySql, MySqlConnection, QueryBuilder};
use std::collections::{BTreeMap, BTreeSet};

#[derive(serde::Deserialize, Default)]
pub struct Sale {
    #[serde(default)]
    branch_id: i64,
    #[serde(default)]
    items: Vec<Item>,
}
#[derive(serde::Deserialize, Default)]
struct Item {
    #[serde(default)]
    product_id: i64,
    #[serde(default)]
    quantity: f64,
}

const MAX: i64 = 99_999_999_999_999;
fn add(
    totals: &mut BTreeMap<i64, i64>,
    id: i64,
    quantity: i64,
    ratio: i64,
) -> Result<(), sqlx::Error> {
    if id <= 0 || !(0..=MAX).contains(&quantity) || !(0..=MAX).contains(&ratio) {
        return Err(sqlx::Error::Protocol("invalid POS recipe quantity".into()));
    }
    let used = (i128::from(quantity) * i128::from(ratio) + 500) / 1000;
    let total = totals.entry(id).or_default();
    let next = i128::from(*total) + used;
    if next > i128::from(MAX) {
        return Err(sqlx::Error::Protocol("POS recipe quantity overflow".into()));
    }
    *total = next as i64;
    Ok(())
}

// A link counts only while its warehouse is active in the same business, so a deleted or
// closed warehouse sends sales back to the automatic rules instead of failing every one.
const LINKED: &str = "FROM pos_locations l LEFT JOIN erp_warehouses w ON w.id=l.warehouse_id
    AND w.business_id=l.business_id AND COALESCE(w.is_active,1)=1";

async fn branch_warehouse(
    conn: &mut MySqlConnection,
    b: i64,
    branch: i64,
) -> sqlx::Result<Option<i64>> {
    let mut wh = None;
    if branch != 0 {
        let (name, explicit) = sqlx::query_as::<_, (String, Option<i64>)>(sqlx::AssertSqlSafe(
            format!("SELECT COALESCE(l.name,''),w.id {LINKED} WHERE l.business_id=? AND l.id=?"),
        ))
        .bind(b)
        .bind(branch)
        .fetch_one(&mut *conn)
        .await?;
        wh = explicit.filter(|id| *id > 0);
        if wh.is_none() && !name.trim().is_empty() {
            let matches=sqlx::query_scalar::<_,i64>("SELECT id FROM erp_warehouses WHERE business_id=? AND COALESCE(is_active,1)=1 AND LOWER(TRIM(name))=LOWER(?) LIMIT 2")
                .bind(b).bind(name.trim()).fetch_all(&mut *conn).await?;
            if let [id] = matches.as_slice() {
                wh = Some(*id)
            }
        }
    }
    if wh.is_none() {
        wh = default_warehouse(conn, b).await?;
    }
    if wh.is_none() && branch != 0 {
        wh = only_warehouse(conn, b).await?;
    }
    Ok(wh)
}

async fn default_warehouse(conn: &mut MySqlConnection, b: i64) -> sqlx::Result<Option<i64>> {
    sqlx::query_scalar("SELECT w.id FROM erp_business_settings s JOIN erp_warehouses w ON w.id=s.default_warehouse_id AND w.business_id=s.business_id WHERE s.business_id=? AND COALESCE(w.is_active,1)=1 LIMIT 1")
        .bind(b).fetch_optional(conn).await
}

async fn only_warehouse(conn: &mut MySqlConnection, b: i64) -> sqlx::Result<Option<i64>> {
    let ids = sqlx::query_scalar::<_, i64>(
        "SELECT id FROM erp_warehouses WHERE business_id=? AND COALESCE(is_active,1)=1 LIMIT 2",
    )
    .bind(b)
    .fetch_all(conn)
    .await?;
    Ok(match ids.as_slice() {
        [id] => Some(*id),
        _ => None,
    })
}

pub async fn lookup_location(conn: &mut MySqlConnection, b: i64, branch: i64) -> sqlx::Result<i64> {
    let warehouse = match branch_warehouse(conn, b, branch).await {
        Err(sqlx::Error::RowNotFound) => return Ok(0),
        result => result?,
    };
    let id = if let Some(wh) = warehouse {
        sqlx::query_scalar("SELECT l.id FROM stock_locations l JOIN erp_warehouses w ON w.id=l.source_id AND w.business_id=l.business_id
            WHERE l.owner_id=? AND l.business_id=? AND l.source_table='erp_warehouses' AND l.source_id=? LIMIT 1")
            .bind(b).bind(b).bind(wh).fetch_optional(conn).await?
    } else {
        sqlx::query_scalar("SELECT id FROM stock_locations WHERE owner_id=? AND business_id=? AND source_table='pos_locations' AND source_id=? LIMIT 1")
            .bind(b).bind(b).bind(branch).fetch_optional(conn).await?
    };
    Ok(id.unwrap_or_default())
}

/// [`lookup_location`] for many branches at once. Unknown branches are left out.
pub async fn lookup_locations(
    conn: &mut MySqlConnection,
    b: i64,
    branches: &[i64],
) -> sqlx::Result<BTreeMap<i64, i64>> {
    let warehouses = sale_warehouses(conn, b, branches).await?;

    let linked = warehouses
        .values()
        .flatten()
        .copied()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>();
    let native = warehouses
        .iter()
        .filter(|(_, warehouse)| warehouse.is_none())
        .map(|(branch, _)| *branch)
        .collect::<Vec<_>>();
    let mut by_warehouse = BTreeMap::new();
    for batch in linked.chunks(500) {
        let mut query = QueryBuilder::<MySql>::new("SELECT l.source_id,l.id FROM stock_locations l JOIN erp_warehouses w ON w.id=l.source_id AND w.business_id=l.business_id
            WHERE l.source_table='erp_warehouses' AND l.owner_id=");
        query.push_bind(b).push(" AND l.business_id=").push_bind(b);
        query.push(" AND l.source_id IN (");
        by_warehouse.extend(
            id_list(query, batch)
                .build_query_as::<(i64, i64)>()
                .fetch_all(&mut *conn)
                .await?,
        );
    }
    let mut by_branch = BTreeMap::new();
    for batch in native.chunks(500) {
        let mut query = QueryBuilder::<MySql>::new("SELECT source_id,id FROM stock_locations WHERE source_table='pos_locations' AND owner_id=");
        query.push_bind(b).push(" AND business_id=").push_bind(b);
        query.push(" AND source_id IN (");
        by_branch.extend(
            id_list(query, batch)
                .build_query_as::<(i64, i64)>()
                .fetch_all(&mut *conn)
                .await?,
        );
    }
    Ok(warehouses
        .into_iter()
        .map(|(branch, warehouse)| {
            let id = match warehouse {
                Some(id) => by_warehouse.get(&id),
                None => by_branch.get(&branch),
            };
            (branch, id.copied().unwrap_or_default())
        })
        .collect())
}

/// The warehouse each branch's POS sales take stock from, or `None` when they use a stock
/// location of the branch's own. Unknown branches are left out.
pub async fn sale_warehouses(
    conn: &mut MySqlConnection,
    b: i64,
    branches: &[i64],
) -> sqlx::Result<BTreeMap<i64, Option<i64>>> {
    let mut warehouses = BTreeMap::new();
    let mut names = BTreeMap::<String, Vec<i64>>::new();
    for batch in branches.chunks(500) {
        let mut query = QueryBuilder::<MySql>::new(format!(
            "SELECT l.id,COALESCE(l.name,''),w.id {LINKED} WHERE l.business_id="
        ));
        query.push_bind(b).push(" AND l.id IN (");
        for (id, name, explicit) in id_list(query, batch)
            .build_query_as::<(i64, String, Option<i64>)>()
            .fetch_all(&mut *conn)
            .await?
        {
            let explicit = explicit.filter(|id| *id > 0);
            if explicit.is_none() && !name.trim().is_empty() {
                names.entry(name.trim().into()).or_default().push(id);
            }
            warehouses.insert(id, explicit);
        }
    }
    // Names are compared in SQL so the column's collation decides which ones match.
    for batch in names.into_iter().collect::<Vec<_>>().chunks(100) {
        let mut query = QueryBuilder::<MySql>::new("");
        for (index, (name, _)) in batch.iter().enumerate() {
            if index > 0 {
                query.push(" UNION ALL ");
            }
            query
                .push(format!(
                    "(SELECT {index},id FROM erp_warehouses WHERE business_id="
                ))
                .push_bind(b)
                .push(" AND COALESCE(is_active,1)=1 AND LOWER(TRIM(name))=LOWER(")
                .push_bind(name)
                .push(") LIMIT 2)");
        }
        let mut matches = BTreeMap::<i64, Vec<i64>>::new();
        for (index, id) in query
            .build_query_as::<(i64, i64)>()
            .fetch_all(&mut *conn)
            .await?
        {
            matches.entry(index).or_default().push(id);
        }
        for (index, ids) in matches {
            if let [id] = ids.as_slice() {
                for branch in &batch[index as usize].1 {
                    warehouses.insert(*branch, Some(*id));
                }
            }
        }
    }
    if warehouses.values().any(Option::is_none) {
        let fallback = match default_warehouse(conn, b).await? {
            None => only_warehouse(conn, b).await?,
            id => id,
        };
        for warehouse in warehouses.values_mut() {
            *warehouse = warehouse.or(fallback);
        }
    }
    Ok(warehouses)
}

fn id_list<'a>(mut query: QueryBuilder<MySql>, ids: &[i64]) -> QueryBuilder<MySql> {
    let mut list = query.separated(",");
    for id in ids {
        list.push_bind(*id);
    }
    query.push(")");
    query
}

pub(super) async fn location(conn: &mut MySqlConnection, b: i64, branch: i64) -> sqlx::Result<i64> {
    if let Some(id) = branch_warehouse(conn, b, branch).await? {
        return warehouse_location_id(conn, b, id)
            .await
            .map_err(sqlx::Error::Protocol);
    }
    native_location(conn, b, branch).await
}
pub(super) async fn native_location(
    conn: &mut MySqlConnection,
    b: i64,
    branch: i64,
) -> sqlx::Result<i64> {
    let (kind, source, name) = if branch == 0 {
        ("warehouse", "native", "Default Warehouse")
    } else {
        ("pos_branch", "pos_locations", "POS Branch")
    };
    sqlx::query("INSERT INTO stock_locations(owner_id,business_id,kind,source_table,source_id,name,is_default,is_active)
        VALUES(?,?,?,?,?,?,?,TRUE) ON DUPLICATE KEY UPDATE id=id")
        .bind(b).bind(b).bind(kind).bind(source).bind(branch).bind(name).bind(branch==0).execute(&mut *conn).await?;
    sqlx::query_scalar("SELECT CAST(id AS SIGNED) FROM stock_locations WHERE owner_id=? AND business_id=? AND source_table=? AND source_id=? LIMIT 1")
        .bind(b).bind(b).bind(source).bind(branch).fetch_one(conn).await
}

async fn movements(
    conn: &mut MySqlConnection,
    b: i64,
    order: i64,
    products: &Products,
    changes: &[(i64, i64, f64)],
    references: References,
) -> sqlx::Result<()> {
    let entries = changes
        .iter()
        .map(|(location, product, change)| {
            let (entry_type, note) = if *change < 0.0 {
                ("sale", "order confirmation")
            } else {
                ("return", "order cancellation or refund")
            };
            Entry::from(Movement {
                created_by: None,
                employee: None,
                business_id: b,
                location_id: *location,
                product_id: *product,
                entry_type,
                change: *change,
                reference_id: Some(order),
                reference_type: "pos_order",
                transfer_group: None,
                channel: "pos",
                note,
                allow_negative: true,
            })
        })
        .collect::<Vec<_>>();
    post(conn, products, &entries, references)
        .await
        .map(|_| ())
        .map_err(sqlx::Error::Protocol)
}

async fn paid_pending(conn: &mut MySqlConnection, b: i64, order: i64) -> sqlx::Result<bool> {
    // The worker publishes before acknowledging the outbox. Read both in one snapshot.
    let key = format!("pos_order_paid:pos_order:{order}");
    sqlx::query_scalar(
        "SELECT EXISTS(
            SELECT 1 FROM pos_outbox
            WHERE business_id=? AND dedupe_key=? AND subject_type='pos_order'
              AND subject_id=? AND event_type='pos_order_paid' AND relayed_at IS NULL
            UNION ALL
            SELECT 1 FROM platform_events
            WHERE business_id=? AND dedupe_key=? AND subject_type='pos_order'
              AND subject_id=? AND event_type='pos_order_paid' AND dispatched_at IS NULL
        )",
    )
    .bind(b)
    .bind(&key)
    .bind(order)
    .bind(b)
    .bind(format!("pos:{key}"))
    .bind(order)
    .fetch_one(conn)
    .await
}

pub async fn apply(
    tx: &mut sqlx::Transaction<'_, sqlx::MySql>,
    b: i64,
    order: i64,
    sale: Sale,
    refund: bool,
) -> sqlx::Result<()> {
    apply_stock(tx, b, order, sale, refund)
        .await
        .inspect_err(|error| {
            eprintln!(
                "POS stock application failed business={b} order={order} refund={refund}: {error}"
            );
        })
}

async fn apply_stock(
    conn: &mut MySqlConnection,
    b: i64,
    order: i64,
    sale: Sale,
    refund: bool,
) -> sqlx::Result<()> {
    // Both delivery paths lock the sale before the ledger, even for an empty order.
    let completed = if refund {
        sqlx::query(
            "SELECT order_id FROM stock_pos_sales WHERE business_id=? AND order_id=? FOR UPDATE",
        )
        .bind(b)
        .bind(order)
        .fetch_optional(&mut *conn)
        .await?
        .is_some()
    } else {
        match sqlx::query("INSERT INTO stock_pos_sales(business_id,order_id) VALUES(?,?)")
            .bind(b)
            .bind(order)
            .execute(&mut *conn)
            .await
        {
            Ok(_) => false,
            Err(sqlx::Error::Database(error)) if error.is_unique_violation() => return Ok(()),
            Err(error) => return Err(error),
        }
    };
    // The sale's lock covers these rows. Locking them too would, when there are none yet, stop
    // every other new sale from adding its own.
    // Callers must not run a plain read earlier in the transaction, or this one could be out of date.
    let original=sqlx::query_as::<_,(i64,i64,f64)>("SELECT CAST(location_id AS SIGNED),CAST(product_id AS SIGNED),CAST(quantity_change AS DOUBLE)
        FROM stock_ledger WHERE owner_id=? AND business_id=? AND reference_type='pos_order' AND reference_id=? AND entry_type='sale'
        ORDER BY product_id,location_id").bind(b).bind(b).bind(order).fetch_all(&mut *conn).await?;
    if !original.is_empty() {
        if refund {
            let returns = original
                .into_iter()
                .filter(|(_, _, quantity)| *quantity != 0.0)
                .map(|(location, product, quantity)| (location, product, quantity.abs()))
                .collect::<Vec<_>>();
            let products = lock_products(conn, b, returns.iter().map(|line| line.1)).await?;
            let references = if completed {
                References::Guarded
            } else {
                References::Shared
            };
            movements(conn, b, order, &products, &returns, references).await?;
        }
        return Ok(());
    }
    if completed {
        return Ok(());
    }
    if refund && paid_pending(conn, b, order).await? {
        return Err(sqlx::Error::Protocol(
            "POS stock refund awaiting paid sale".into(),
        ));
    }
    if sale.items.is_empty() {
        return Ok(());
    }
    let loc = location(conn, b, sale.branch_id).await?;
    let totals = expand(conn, b, sale.items).await?.totals;
    let used = || totals.iter().filter(|(_, quantity)| **quantity != 0);
    let products = lock_products(conn, b, used().map(|(id, _)| *id)).await?;
    let changes = used()
        .filter(|(id, _)| products.tracked(**id))
        .map(|(id, quantity)| {
            let change = *quantity as f64 / 1000.0;
            (loc, *id, if refund { change } else { -change })
        })
        .collect::<Vec<_>>();
    // A refund without a recorded sale has no row to lock.
    let references = if refund {
        References::Shared
    } else {
        References::Guarded
    };
    movements(conn, b, order, &products, &changes, references).await
}

/// Applies a recorded POS sale or refund fact payload (`{"branch_id":..,
/// "items":[{product_id,quantity}]}`).
pub async fn apply_payload(
    conn: &mut sqlx::Transaction<'_, sqlx::MySql>,
    b: i64,
    order: i64,
    payload: &str,
    refund: bool,
) -> sqlx::Result<()> {
    let sale: Sale =
        serde_json::from_str(payload).map_err(|error| sqlx::Error::Decode(Box::new(error)))?;
    apply(conn, b, order, sale, refund).await
}

struct Expanded {
    /// Thousandths of each product taken.
    totals: BTreeMap<i64, i64>,
    /// A recipe names an ingredient that was deleted.
    missing: bool,
}

async fn expand(conn: &mut MySqlConnection, b: i64, items: Vec<Item>) -> sqlx::Result<Expanded> {
    let mut missing = false;
    let mut totals = BTreeMap::new();
    let products = items
        .iter()
        .map(|item| item.product_id)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>();
    let mut recipes = BTreeMap::<i64, Vec<(Option<i64>, i64)>>::new();
    for batch in products.chunks(500) {
        let mut query=QueryBuilder::<MySql>::new("SELECT r.product_id,ingredient.id,CAST(l.quantity*1000 AS SIGNED)
            FROM erp_recipes r JOIN erp_recipe_lines l ON l.business_id=r.business_id AND l.recipe_id=r.id
            LEFT JOIN erp_products ingredient ON ingredient.business_id=l.business_id AND ingredient.id=l.ingredient_product_id
            WHERE r.version=(SELECT MAX(v.version) FROM erp_recipes v WHERE v.business_id=r.business_id AND v.product_id=r.product_id) AND r.business_id=");
        query.push_bind(b).push(" AND r.product_id IN (");
        let mut list = query.separated(",");
        for id in batch {
            list.push_bind(*id);
        }
        for (product, ingredient, ratio) in query
            .push(") ORDER BY r.product_id,l.position")
            .build_query_as::<(i64, Option<i64>, i64)>()
            .fetch_all(&mut *conn)
            .await?
        {
            recipes
                .entry(product)
                .or_default()
                .push((ingredient, ratio));
        }
    }
    for item in items {
        if item.product_id <= 0 || item.quantity <= 0.0 || !item.quantity.is_finite() {
            return Err(sqlx::Error::Protocol("invalid POS inventory line".into()));
        }
        let qty = (item.quantity * 1000.0).round() as i64;
        // Missing ingredients still count as recipe lines when deciding whether to use the product.
        let Some(ingredients) = recipes.get(&item.product_id) else {
            add(&mut totals, item.product_id, qty, 1000)?;
            continue;
        };
        for (id, ratio) in ingredients {
            match id {
                Some(id) => add(&mut totals, *id, qty, *ratio)?,
                None => missing = true,
            }
        }
    }
    Ok(Expanded { totals, missing })
}
mod discards;
mod manual;
mod uses;
pub async fn set_menu_total(
    conn: &mut MySqlConnection,
    b: i64,
    product: i64,
    target: f64,
) -> sqlx::Result<()> {
    set_total(conn, b, product, target, true).await
}
pub(super) async fn set_total(
    conn: &mut MySqlConnection,
    b: i64,
    product: i64,
    target: f64,
    menu: bool,
) -> sqlx::Result<()> {
    let loc = location(conn, b, 0).await?;
    let products = lock_products(conn, b, [product]).await?;
    if !products.contains(product) {
        return Err(sqlx::Error::RowNotFound);
    }
    super::ensure_stock_level_row(conn, b, loc, product)
        .await
        .map_err(sqlx::Error::Protocol)?;
    let levels=sqlx::query_scalar::<_,f64>("SELECT CAST(on_hand AS DOUBLE) FROM stock_levels WHERE owner_id=? AND business_id=? AND product_id=? ORDER BY location_id FOR UPDATE")
        .bind(b).bind(b).bind(product).fetch_all(&mut *conn).await?;
    let change = target - levels.iter().sum::<f64>();
    if change != 0.0 {
        post_one(
            conn,
            &products,
            &Movement {
                created_by: None,
                business_id: b,
                location_id: loc,
                product_id: product,
                entry_type: "adjustment",
                change,
                reference_id: None,
                reference_type: if menu { "pos_menu" } else { "product" },
                transfer_group: None,
                channel: if menu { "pos" } else { "erp" },
                note: if menu {
                    "POS menu stock edit"
                } else {
                    "product stock edit"
                },
                employee: None,
                allow_negative: false,
            },
        )
        .await
        .map_err(sqlx::Error::Protocol)?;
    }
    Ok(())
}
pub use discards::{discard, Discard, DISCARDED};
pub use manual::{record, record_use, repeated_use, StockError};

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recipes_round_each_weighed_line_before_aggregation() {
        let mut totals = BTreeMap::new();
        add(&mut totals, 7, 500, 1).unwrap();
        add(&mut totals, 7, 500, 1).unwrap();
        add(&mut totals, 7, 1250, 2000).unwrap();
        assert_eq!(totals[&7], 2502);
        assert!(add(&mut totals, 7, MAX, 1000).is_err());
        assert!(add(&mut totals, 8, MAX, MAX).is_err());
    }
}
