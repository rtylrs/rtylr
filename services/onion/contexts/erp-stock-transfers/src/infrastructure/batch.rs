//! Applies many stock movements with a fixed number of statements.
//!
//! Every writer locks its products first, in id order, and only then their levels and cost
//! layers. Requests that move the same products queue behind each other instead of deadlocking.

use super::{fifo_layer_consumption, format_qty, inbound_layer_quantity, null_str, parse_qty};
use super::{CostSlice, Movement, INSUFFICIENT_STOCK};
use sqlx::{MySql, MySqlConnection, QueryBuilder};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::ops::Range;

pub(super) const BATCH: usize = 500;

/// Products locked for the rest of the transaction.
pub(super) struct Products {
    rows: HashMap<i64, (bool, Option<String>)>,
    id_step: i64,
}

impl Products {
    pub(super) fn contains(&self, id: i64) -> bool {
        self.rows.contains_key(&id)
    }
    pub(super) fn tracked(&self, id: i64) -> bool {
        self.rows.get(&id).is_some_and(|(tracked, _)| *tracked)
    }
    pub(super) fn cost(&self, id: i64) -> Result<f64, String> {
        match self.rows.get(&id) {
            Some((_, Some(cost))) => Ok(parse_qty(cost)?.max(0.0)),
            _ => Ok(0.0),
        }
    }
}

pub(super) async fn lock_products(
    conn: &mut MySqlConnection,
    business: i64,
    ids: impl IntoIterator<Item = i64>,
) -> sqlx::Result<Products> {
    let ids = ids.into_iter().collect::<BTreeSet<_>>();
    let ids = ids.into_iter().collect::<Vec<_>>();
    let mut products = Products {
        rows: HashMap::with_capacity(ids.len()),
        id_step: 1,
    };
    for batch in ids.chunks(BATCH) {
        // Another index would take the locks in a different order.
        let mut query = QueryBuilder::<MySql>::new(
            "SELECT id,CAST(COALESCE(track_inventory,0) AS SIGNED),CAST(cost_price AS CHAR),
             CAST(@@auto_increment_increment AS SIGNED) FROM erp_products FORCE INDEX (PRIMARY)
             WHERE business_id=",
        );
        query.push_bind(business).push(" AND id IN (");
        list(&mut query, batch);
        for (id, tracked, cost, step) in query
            .push(") ORDER BY id FOR UPDATE")
            .build_query_as::<(i64, i64, Option<String>, i64)>()
            .fetch_all(&mut *conn)
            .await?
        {
            products.rows.insert(id, (tracked == 1, cost));
            products.id_step = step;
        }
    }
    Ok(products)
}

#[derive(Clone, Copy)]
pub(super) enum Cost {
    /// The product's current cost price.
    Product,
    Unit(f64),
    /// The cost layers used by the movement just before this one, then the product's cost price.
    Carried,
}

pub(super) struct Entry<'a> {
    pub(super) movement: Movement<'a>,
    pub(super) cost: Cost,
    /// Sets the level to this quantity instead of adding `movement.change`.
    pub(super) counted: Option<f64>,
}

impl<'a> From<Movement<'a>> for Entry<'a> {
    fn from(movement: Movement<'a>) -> Self {
        Self {
            movement,
            cost: Cost::Product,
            counted: None,
        }
    }
}

impl Entry<'_> {
    fn key(&self) -> (i64, i64) {
        (self.movement.location_id, self.movement.product_id)
    }
    fn reference(&self) -> Option<(&str, i64)> {
        let kind = self.movement.reference_type;
        self.movement
            .reference_id
            .filter(|_| !kind.is_empty() && self.counted.is_none())
            .map(|id| (kind, id))
    }
}

pub(super) struct Posted {
    pub(super) before: f64,
    pub(super) after: f64,
    pub(super) change: f64,
    pub(super) id: i64,
    /// The cost layers an outgoing movement used up.
    pub(super) used: Vec<CostSlice>,
    /// False when this reference had already moved the product.
    applied: bool,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum References {
    /// The caller holds a lock that every writer of this reference takes first.
    Guarded,
    /// Nothing guards the reference, so earlier movements are read with a lock.
    Shared,
}

/// Applies the entries in order. They must belong to one business and share one reference, and
/// `products` must hold all of their products.
pub(super) async fn post(
    conn: &mut MySqlConnection,
    products: &Products,
    entries: &[Entry<'_>],
    references: References,
) -> Result<Vec<Posted>, String> {
    let mut posted = Vec::with_capacity(entries.len());
    for round in rounds(entries) {
        posted.extend(post_round(conn, products, &entries[round], references).await?);
    }
    Ok(posted)
}

/// Splits the entries so each round touches a level once. Later rounds then see earlier ones.
fn rounds(entries: &[Entry<'_>]) -> Vec<Range<usize>> {
    let mut rounds = Vec::new();
    let mut seen = HashSet::new();
    let (mut start, mut index) = (0, 0);
    while index < entries.len() {
        let mut end = index + 1;
        while end < entries.len() && matches!(entries[end].cost, Cost::Carried) {
            end += 1;
        }
        let unit = &entries[index..end];
        if index > start
            && (end - start > BATCH || unit.iter().any(|entry| seen.contains(&entry.key())))
        {
            rounds.push(start..index);
            seen.clear();
            start = index;
        }
        seen.extend(unit.iter().map(Entry::key));
        index = end;
    }
    if start < entries.len() {
        rounds.push(start..entries.len());
    }
    rounds
}

async fn post_round(
    conn: &mut MySqlConnection,
    products: &Products,
    entries: &[Entry<'_>],
    references: References,
) -> Result<Vec<Posted>, String> {
    let business = entries[0].movement.business_id;
    let earlier = prepare_levels(conn, business, entries, references).await?;
    let levels = lock_levels(conn, business, entries).await?;

    let mut posted = Vec::with_capacity(entries.len());
    for entry in entries {
        let movement = &entry.movement;
        let (_, before) = levels[&entry.key()];
        let reference = (movement.entry_type.to_string(), entry.key());
        if let Some(id) = earlier
            .get(&reference)
            .filter(|_| entry.reference().is_some())
        {
            posted.push(Posted {
                before,
                after: before,
                change: movement.change,
                id: *id,
                used: Vec::new(),
                applied: false,
            });
            continue;
        }
        let (after, change) = match entry.counted {
            Some(target) => (target, target - before),
            None => (before + movement.change, movement.change),
        };
        if after < 0.0 && !movement.allow_negative {
            return Err(INSUFFICIENT_STOCK.to_string());
        }
        posted.push(Posted {
            before,
            after,
            change,
            id: 0,
            used: Vec::new(),
            applied: true,
        });
    }

    let applied = posted.iter().filter(|line| line.applied).count();
    if applied > 0 {
        write_levels(conn, entries, &posted, &levels).await?;
        write_ledger(conn, products, entries, &mut posted).await?;
        write_product_totals(conn, business, entries, &posted).await?;
        write_costs(conn, business, products, entries, &mut posted).await?;
    }
    Ok(posted)
}

type Earlier = HashMap<(String, (i64, i64)), i64>;

/// Creates missing level rows and returns the movements this reference already made.
async fn prepare_levels(
    conn: &mut MySqlConnection,
    business: i64,
    entries: &[Entry<'_>],
    references: References,
) -> Result<Earlier, String> {
    let (locations, products) = scope(entries.iter());
    let reference = entries.iter().find_map(Entry::reference);
    let ledger = |query: &mut QueryBuilder<'_, MySql>, (kind, id): (&str, i64)| {
        query
            .push(
                "SELECT location_id,product_id,CAST(entry_type AS CHAR),id FROM stock_ledger
                 WHERE owner_id=",
            )
            .push_bind(business)
            .push(" AND business_id=")
            .push_bind(business)
            .push(" AND reference_type=")
            .push_bind(kind.to_string())
            .push(" AND reference_id=")
            .push_bind(id);
        within(query, &locations, &products);
    };
    // A locking read for a missing row would also block other sales from adding theirs.
    let mut query = QueryBuilder::<MySql>::new(
        "SELECT location_id,product_id,CAST(NULL AS CHAR),CAST(NULL AS SIGNED) FROM stock_levels
         WHERE owner_id=",
    );
    query
        .push_bind(business)
        .push(" AND business_id=")
        .push_bind(business);
    within(&mut query, &locations, &products);
    if let Some(reference) = reference.filter(|_| references == References::Guarded) {
        query.push(" UNION ALL ");
        ledger(&mut query, reference);
    }
    let mut rows = query
        .build_query_as::<(i64, i64, Option<String>, Option<i64>)>()
        .fetch_all(&mut *conn)
        .await
        .map_err(|error| format!("stock_core: read levels: {error}"))?;
    if let Some(reference) = reference.filter(|_| references == References::Shared) {
        let mut query = QueryBuilder::<MySql>::new("");
        ledger(&mut query, reference);
        rows.extend(
            query
                .push(" FOR UPDATE")
                .build_query_as::<(i64, i64, Option<String>, Option<i64>)>()
                .fetch_all(&mut *conn)
                .await
                .map_err(|error| format!("stock_core: check movement reference: {error}"))?,
        );
    }

    let mut present = HashSet::new();
    let mut earlier = Earlier::new();
    for (location, product, entry_type, id) in rows {
        match (entry_type, id) {
            (Some(entry_type), Some(id)) => {
                earlier.insert((entry_type, (location, product)), id);
            }
            _ => {
                present.insert((location, product));
            }
        }
    }
    let missing = entries
        .iter()
        .map(Entry::key)
        .filter(|key| !present.contains(key))
        .collect::<Vec<_>>();
    if !missing.is_empty() {
        let counted = entries.iter().any(|entry| entry.counted.is_some());
        // Updating duplicates locks the end of the table, where two requests that both add rows
        // would block each other. `lock_levels` reports any row that is still missing.
        let mut query = QueryBuilder::<MySql>::new(if counted {
            "INSERT INTO "
        } else {
            "INSERT IGNORE INTO "
        });
        query.push("stock_levels(owner_id,business_id,location_id,product_id,on_hand) ");
        query.push_values(missing, |mut row, (location, product)| {
            row.push_bind(business)
                .push_bind(business)
                .push_bind(location)
                .push_bind(product)
                .push("0");
        });
        if counted {
            query.push(" ON DUPLICATE KEY UPDATE business_id=VALUES(business_id),on_hand=on_hand");
        }
        query
            .build()
            .execute(&mut *conn)
            .await
            .map_err(|error| format!("stock_core: ensure level row: {error}"))?;
    }
    Ok(earlier)
}

type Levels = HashMap<(i64, i64), (i64, f64)>;

async fn lock_levels(
    conn: &mut MySqlConnection,
    business: i64,
    entries: &[Entry<'_>],
) -> Result<Levels, String> {
    let (locations, products) = scope(entries.iter());
    // This index names each row exactly, so no gaps or other products are locked.
    let mut query = QueryBuilder::<MySql>::new(
        "SELECT id,location_id,product_id,CAST(on_hand AS CHAR) FROM stock_levels
         FORCE INDEX (uq_level) WHERE owner_id=",
    );
    query
        .push_bind(business)
        .push(" AND business_id=")
        .push_bind(business);
    within(&mut query, &locations, &products);
    let mut levels = Levels::with_capacity(entries.len());
    for (id, location, product, on_hand) in query
        .push(" FOR UPDATE")
        .build_query_as::<(i64, i64, i64, String)>()
        .fetch_all(conn)
        .await
        .map_err(|error| format!("stock_core: lock level row: {error}"))?
    {
        levels.insert((location, product), (id, parse_qty(&on_hand)?));
    }
    if entries
        .iter()
        .any(|entry| !levels.contains_key(&entry.key()))
    {
        return Err(format!(
            "stock_core: lock level row: {}",
            sqlx::Error::RowNotFound
        ));
    }
    Ok(levels)
}

async fn write_levels(
    conn: &mut MySqlConnection,
    entries: &[Entry<'_>],
    posted: &[Posted],
    levels: &Levels,
) -> Result<(), String> {
    let values = applied(entries, posted)
        .map(|(entry, line)| (levels[&entry.key()].0, format_qty(line.after)))
        .collect::<Vec<_>>();
    let mut query = QueryBuilder::<MySql>::new("UPDATE stock_levels SET on_hand=");
    by_id(&mut query, &values);
    query
        .build()
        .execute(conn)
        .await
        .map_err(|error| format!("stock_core: update level: {error}"))?;
    Ok(())
}

async fn write_ledger(
    conn: &mut MySqlConnection,
    products: &Products,
    entries: &[Entry<'_>],
    posted: &mut [Posted],
) -> Result<(), String> {
    let mut query = QueryBuilder::<MySql>::new(
        "INSERT INTO stock_ledger(owner_id,business_id,location_id,product_id,entry_type,
         quantity_change,quantity_before,quantity_after,reference_id,reference_type,transfer_group,
         channel,note,employee_id,created_by) ",
    );
    query.push_values(applied(entries, posted), |mut row, (entry, line)| {
        let movement = &entry.movement;
        let channel = null_str(movement.channel).unwrap_or("erp");
        row.push_bind(movement.business_id)
            .push_bind(movement.business_id)
            .push_bind(movement.location_id)
            .push_bind(movement.product_id)
            .push_bind(movement.entry_type)
            .push_bind(format_qty(line.change))
            .push_bind(format_qty(line.before))
            .push_bind(format_qty(line.after))
            .push_bind(movement.reference_id)
            .push_bind(null_str(movement.reference_type))
            .push_bind(movement.transfer_group)
            .push_bind(channel)
            .push_bind(null_str(movement.note))
            .push_bind(movement.employee)
            .push_bind(movement.created_by);
    });
    let mut id = query
        .build()
        .execute(conn)
        .await
        .map_err(|error| format!("stock_core: insert ledger: {error}"))?
        .last_insert_id() as i64;
    // MySQL reserves one run of ids for the statement and reports the first.
    for line in posted.iter_mut().filter(|line| line.applied) {
        line.id = id;
        id += products.id_step;
    }
    Ok(())
}

async fn write_product_totals(
    conn: &mut MySqlConnection,
    business: i64,
    entries: &[Entry<'_>],
    posted: &[Posted],
) -> Result<(), String> {
    // A transfer moves one product twice. Each pass updates a product once.
    let mut passes = Vec::<Vec<(i64, String)>>::new();
    let mut updates = HashMap::<i64, usize>::new();
    for (entry, line) in applied(entries, posted) {
        let product = entry.movement.product_id;
        let pass = updates.entry(product).or_default();
        if passes.len() == *pass {
            passes.push(Vec::new());
        }
        passes[*pass].push((product, format_qty(line.after - line.before)));
        *pass += 1;
    }
    for values in passes {
        let mut query = QueryBuilder::<MySql>::new(
            "UPDATE erp_products FORCE INDEX (PRIMARY) SET stock_quantity=stock_quantity+",
        );
        by_id(&mut query, &values);
        query
            .push(" AND business_id=")
            .push_bind(business)
            .build()
            .execute(&mut *conn)
            .await
            .map_err(|error| format!("stock_core: sync scalar cache: {error}"))?;
    }
    Ok(())
}

async fn write_costs(
    conn: &mut MySqlConnection,
    business: i64,
    products: &Products,
    entries: &[Entry<'_>],
    posted: &mut [Posted],
) -> Result<(), String> {
    let outbound = |line: &Posted| line.change < 0.0;
    let (locations, ids) = scope(
        applied(entries, posted)
            .filter(|(_, line)| outbound(line))
            .map(|(entry, _)| entry),
    );
    let mut layers = HashMap::<(i64, i64), Vec<(i64, f64, f64)>>::new();
    if !ids.is_empty() {
        // For long lists MySQL prefers an index that reads, and locks, the business's every layer.
        let mut query = QueryBuilder::<MySql>::new(
            "SELECT id,location_id,product_id,CAST(quantity_remaining AS CHAR),
             CAST(unit_cost AS CHAR) FROM inventory_cost_layers
             FORCE INDEX (idx_cost_layers_owner_product_location) WHERE owner_id=",
        );
        query
            .push_bind(business)
            .push(" AND business_id=")
            .push_bind(business);
        within(&mut query, &locations, &ids);
        for (id, location, product, remaining, cost) in query
            .push(" AND quantity_remaining>0 ORDER BY received_at,id FOR UPDATE")
            .build_query_as::<(i64, i64, i64, String, String)>()
            .fetch_all(&mut *conn)
            .await
            .map_err(|error| format!("stock_core: lock cost layers: {error}"))?
        {
            layers.entry((location, product)).or_default().push((
                id,
                parse_qty(&remaining)?,
                parse_qty(&cost)?,
            ));
        }
    }

    let mut used = Vec::new();
    let mut opened = Vec::new();
    let mut carried = Vec::new();
    for (entry, line) in entries.iter().zip(posted) {
        let sources = std::mem::take(&mut carried);
        if !line.applied {
            continue;
        }
        if outbound(line) {
            let layers = layers.remove(&entry.key()).unwrap_or_default();
            let available = layers.iter().map(|layer| layer.1).collect::<Vec<_>>();
            for ((id, _, unit_cost), quantity) in layers
                .into_iter()
                .zip(fifo_layer_consumption(&available, -line.change))
            {
                if quantity > 0.0 {
                    used.push((id, format_qty(quantity)));
                    carried.push(CostSlice {
                        quantity,
                        unit_cost,
                    });
                }
            }
            line.used.clone_from(&carried);
            continue;
        }
        let sources = match entry.cost {
            Cost::Carried => sources,
            _ => Vec::new(),
        };
        let quantity = inbound_layer_quantity(line.before, line.after);
        let (slices, rest) = carry(quantity, &sources);
        opened.extend(slices.into_iter().map(|slice| (entry, slice)));
        if rest > 0.0 {
            let unit_cost = match entry.cost {
                Cost::Unit(cost) => cost,
                _ => products.cost(entry.movement.product_id)?,
            };
            opened.push((
                entry,
                CostSlice {
                    quantity: rest,
                    unit_cost,
                },
            ));
        }
    }

    for values in used.chunks(BATCH) {
        let mut query = QueryBuilder::<MySql>::new(
            "UPDATE inventory_cost_layers SET quantity_remaining=quantity_remaining-",
        );
        by_id(&mut query, values);
        query
            .build()
            .execute(&mut *conn)
            .await
            .map_err(|error| format!("stock_core: deplete cost layers: {error}"))?;
    }
    for values in opened.chunks(BATCH) {
        QueryBuilder::<MySql>::new(
            "INSERT INTO inventory_cost_layers(owner_id,business_id,product_id,location_id,
             quantity_remaining,unit_cost,reference_id,reference_type) ",
        )
        .push_values(values, |mut row, (entry, slice)| {
            let movement = &entry.movement;
            row.push_bind(business)
                .push_bind(business)
                .push_bind(movement.product_id)
                .push_bind(movement.location_id)
                .push_bind(format_qty(slice.quantity))
                .push_bind(format_qty(slice.unit_cost))
                .push_bind(movement.reference_id)
                .push_bind(null_str(movement.reference_type).unwrap_or(movement.entry_type));
        })
        .build()
        .execute(&mut *conn)
        .await
        .map_err(|error| format!("stock_core: open cost layer: {error}"))?;
    }
    Ok(())
}

/// Splits an incoming quantity over the layers it came from, and returns what they do not cover.
fn carry(quantity: f64, sources: &[CostSlice]) -> (Vec<CostSlice>, f64) {
    let mut slices = Vec::new();
    let mut rest = quantity;
    for source in sources {
        let quantity = source.quantity.min(rest);
        if quantity > 0.0 {
            slices.push(CostSlice {
                quantity,
                unit_cost: source.unit_cost,
            });
            rest -= quantity;
        }
    }
    (slices, rest)
}

fn applied<'a, 'b>(
    entries: &'a [Entry<'b>],
    posted: &'a [Posted],
) -> impl Iterator<Item = (&'a Entry<'b>, &'a Posted)> {
    entries.iter().zip(posted).filter(|(_, line)| line.applied)
}

fn scope<'a, 'b: 'a>(entries: impl Iterator<Item = &'a Entry<'b>>) -> (Vec<i64>, Vec<i64>) {
    let (locations, products): (BTreeSet<_>, BTreeSet<_>) = entries.map(Entry::key).unzip();
    (
        locations.into_iter().collect(),
        products.into_iter().collect(),
    )
}

fn within(query: &mut QueryBuilder<'_, MySql>, locations: &[i64], products: &[i64]) {
    query.push(" AND location_id IN (");
    list(query, locations);
    query.push(") AND product_id IN (");
    list(query, products);
    query.push(")");
}

/// `CASE id WHEN .. THEN .. END WHERE id IN (..)`
fn by_id(query: &mut QueryBuilder<'_, MySql>, values: &[(i64, String)]) {
    query.push("CASE id");
    for (id, value) in values {
        query
            .push(" WHEN ")
            .push_bind(*id)
            .push(" THEN ")
            .push_bind(value.clone());
    }
    query.push(" END WHERE id IN (");
    let mut ids = query.separated(",");
    for (id, _) in values {
        ids.push_bind(*id);
    }
    query.push(")");
}

fn list(query: &mut QueryBuilder<'_, MySql>, ids: &[i64]) {
    let mut list = query.separated(",");
    for id in ids {
        list.push_bind(*id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(location_id: i64, product_id: i64, cost: Cost) -> Entry<'static> {
        Entry {
            movement: Movement {
                created_by: None,
                employee: None,
                business_id: 1,
                location_id,
                product_id,
                entry_type: "sale",
                change: 1.0,
                reference_id: None,
                reference_type: "",
                transfer_group: None,
                channel: "erp",
                note: "",
                allow_negative: false,
            },
            cost,
            counted: None,
        }
    }

    #[test]
    fn a_round_touches_each_level_once_and_keeps_transfer_legs_together() {
        let out = |product| entry(1, product, Cost::Product);
        let inbound = |product| entry(2, product, Cost::Carried);
        assert!(rounds(&[]).is_empty());
        assert_eq!(
            rounds(&[out(7), inbound(7), out(8), inbound(8), out(7), inbound(7)]),
            [0..4, 4..6]
        );
        // The incoming leg repeats a level, so its outgoing leg moves with it.
        assert_eq!(
            rounds(&[out(7), inbound(7), entry(3, 7, Cost::Product), inbound(7)]),
            [0..2, 2..4]
        );
        let many = (0..BATCH as i64)
            .flat_map(|id| [out(id), inbound(id)])
            .collect::<Vec<_>>();
        assert_eq!(rounds(&many), [0..BATCH, BATCH..2 * BATCH]);
    }

    #[test]
    fn incoming_stock_keeps_the_costs_it_came_from() {
        let source = |quantity, unit_cost| CostSlice {
            quantity,
            unit_cost,
        };
        let (slices, rest) = carry(5.0, &[source(2.0, 1.5), source(1.0, 4.0)]);
        let slices = slices
            .iter()
            .map(|slice| (slice.quantity, slice.unit_cost))
            .collect::<Vec<_>>();
        assert_eq!((slices, rest), (vec![(2.0, 1.5), (1.0, 4.0)], 2.0));
        // Filling a negative level first leaves less stock to carry a cost.
        let (slices, rest) = carry(1.0, &[source(2.0, 1.5), source(1.0, 4.0)]);
        assert_eq!((slices.len(), slices[0].quantity, rest), (1, 1.0, 0.0));
    }
}
