use super::uses::{self, Record, Taken, Used};
use super::{expand, location, lock_products, post, Entry, Item, Movement, References};
use crate::{
    domain::{StockAction, StockChange, StockUse, StockUseRecorded, INSUFFICIENT_STOCK},
    infrastructure::{begin_move, single_movement, transfer_legs},
};
use onion_platform::feature_flags::register_enabled;
use sqlx::{MySqlConnection, MySqlPool};
use std::collections::BTreeMap;

#[derive(Debug, PartialEq)]
pub enum StockError {
    Missing,
    Insufficient,
    /// The client key was already recorded for a different entry.
    KeyReused,
    /// The Register is off for this business.
    RegisterOff,
    /// Nobody by that id works, or worked, at this location.
    UnknownStaff,
    /// This location has no such order.
    UnknownOrder,
    Storage,
}
impl From<sqlx::Error> for StockError {
    fn from(e: sqlx::Error) -> Self {
        match e {
            // A location or product of another business is not found.
            sqlx::Error::RowNotFound => Self::Missing,
            _ => Self::Storage,
        }
    }
}
impl From<String> for StockError {
    fn from(e: String) -> Self {
        if e == INSUFFICIENT_STOCK {
            Self::Insufficient
        } else {
            Self::Storage
        }
    }
}
pub async fn record(pool: &MySqlPool, b: i64, input: StockChange) -> Result<i64, StockError> {
    let mut conn = pool.acquire().await?;
    let mut tx = begin_move(&mut conn).await?;
    let id = apply(&mut tx, b, &input).await?;
    tx.commit().await?;
    Ok(id)
}

/// Records stock used without a sale once per client key, with what it cost. A repeat answers with
/// the first result and moves nothing; a repeat with other details is refused.
pub async fn record_use(
    pool: &MySqlPool,
    b: i64,
    input: StockChange,
    stock_use: StockUse,
) -> Result<StockUseRecorded, StockError> {
    if input.action != StockAction::Waste {
        return Err(StockError::Storage);
    }
    let mut conn = pool.acquire().await?;
    let mut tx = begin_move(&mut conn).await?;
    // Written first, so a concurrent repeat of the key waits here until this entry ends.
    let header = match sqlx::query(
        "INSERT INTO pos_stock_uses(business_id,client_key,use_kind,location_id,product_id,quantity,reason,actor_id,actor_verified,recorded_by,related_user_id,order_id,occurred_at)
         VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?)",
    )
    .bind(b)
    .bind(&stock_use.client_key)
    .bind(stock_use.kind)
    .bind(input.branch)
    .bind(input.product)
    .bind(input.quantity)
    .bind(&stock_use.reason)
    .bind(input.employee)
    .bind(stock_use.actor_verified)
    .bind(stock_use.recorded_by)
    .bind(stock_use.related_user)
    .bind(stock_use.order)
    .bind(stock_use.occurred_at)
    .execute(&mut *tx)
    .await
    {
        Ok(done) => done.last_insert_id() as i64,
        Err(sqlx::Error::Database(e)) if e.is_unique_violation() => {
            return recorded(&mut tx, b, &input, &stock_use)
                .await?
                .ok_or(StockError::Storage);
        }
        Err(e) => return Err(e.into()),
    };
    // Asked after the repeat, so a lost answer stays the same once the Register is turned off.
    let register = register_enabled(&mut tx, b, 0).await?;
    if !register && (stock_use.register || stock_use.kind != "waste") {
        return Err(StockError::RegisterOff);
    }
    let named = uses::named(&mut tx, b, input.branch, &stock_use).await?;
    let (product, taken) = take(&mut tx, b, &input, Some((header, &stock_use))).await?;
    let movement_id = Record {
        business: b,
        id: header,
        input: &input,
        stock_use: &stock_use,
        named,
        product,
        taken,
        register,
    }
    .finish(&mut tx)
    .await?;
    tx.commit().await?;
    Ok(StockUseRecorded {
        movement_id,
        duplicate: false,
    })
}

/// The first result of an entry that is already recorded, or None when its client key is new. It
/// moves nothing.
pub async fn repeated_use(
    pool: &MySqlPool,
    b: i64,
    input: &StockChange,
    stock_use: &StockUse,
) -> Result<Option<StockUseRecorded>, StockError> {
    let mut conn = pool.acquire().await?;
    // The first send may still be writing the entry. Reading past it would call the key new, so
    // this fails instead, and the till asks again.
    sqlx::query(
        "SELECT id FROM pos_stock_uses WHERE business_id=? AND client_key=? FOR SHARE NOWAIT",
    )
    .bind(b)
    .bind(&stock_use.client_key)
    .fetch_optional(&mut *conn)
    .await
    .map_err(|_| StockError::Storage)?;
    recorded(&mut conn, b, input, stock_use).await
}

/// The entry with this client key. One with other details is refused. The note changes neither the
/// stock nor the cost, so it is not compared. The Inventory form keeps its key while its reason is
/// still being typed, so a reason is only compared for the Register, which resends what it stored.
async fn recorded(
    conn: &mut MySqlConnection,
    b: i64,
    input: &StockChange,
    stock_use: &StockUse,
) -> Result<Option<StockUseRecorded>, StockError> {
    // The column keeps three decimals, so MySQL rounds the retried quantity
    // the way it rounded the stored one: 1.2345 is 1.235 both times. The time
    // is rounded to seconds likewise. An entry kept without a time by a server
    // that did not store it yet matches any.
    let Some((kind, location, product, same_details, movement, staff, order)) = sqlx::query_as::<
        _,
        (
            String,
            i64,
            i64,
            bool,
            Option<i64>,
            Option<i64>,
            Option<i64>,
        ),
    >(
        "SELECT CAST(use_kind AS CHAR),location_id,product_id,quantity=CAST(? AS DECIMAL(14,3)) AND (? OR reason<=>?)
                AND (occurred_at IS NULL OR occurred_at<=>CAST(? AS DATETIME)),movement_id,related_user_id,order_id
             FROM pos_stock_uses WHERE business_id=? AND client_key=?",
    )
    .bind(input.quantity)
    .bind(!stock_use.register)
    .bind(&stock_use.reason)
    .bind(stock_use.occurred_at)
    .bind(b)
    .bind(&stock_use.client_key)
    .fetch_optional(conn)
    .await
    .map_err(|_| StockError::Storage)?
    else {
        return Ok(None);
    };
    if kind != stock_use.kind
        || location != input.branch
        || product != input.product
        || !same_details
        || staff != stock_use.related_user
        || order != stock_use.order
    {
        return Err(StockError::KeyReused);
    }
    Ok(Some(StockUseRecorded {
        movement_id: movement.unwrap_or_default(),
        duplicate: true,
    }))
}

/// Finds the product and, for waste, takes out what the entry used: its own stock, or that of the
/// recipe's ingredients.
async fn take(
    tx: &mut MySqlConnection,
    b: i64,
    input: &StockChange,
    stock_use: Option<(i64, &StockUse)>,
) -> Result<(Used, Taken), StockError> {
    let product = input.product;
    let loc = location(&mut *tx, b, input.branch).await?;
    let items = vec![Item {
        product_id: product,
        quantity: input.quantity,
    }];
    let expanded = expand(&mut *tx, b, items).await?;
    let mut used = expanded.totals;
    let recipe = used.len() != 1 || !used.contains_key(&product);
    let already_done = stock_use.is_some_and(|(_, stock_use)| stock_use.register);
    let (name, unit, active) = sqlx::query_as::<_, (String, String, bool)>(
        "SELECT COALESCE(name,''),COALESCE(unit,''),COALESCE(is_active,FALSE) FROM erp_products
         WHERE business_id=? AND id=? AND (? OR (is_active=TRUE AND track_inventory=TRUE))",
    )
    .bind(b)
    .bind(product)
    .bind(recipe || already_done)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(StockError::Missing)?;
    used.retain(|_, quantity| *quantity > 0);
    let products = lock_products(&mut *tx, b, used.keys().copied()).await?;
    let counted = used
        .iter()
        .map(|(id, quantity)| (*id, *quantity))
        .filter(|(id, _)| products.tracked(*id))
        .collect::<Vec<_>>();
    let entries = counted
        .iter()
        .map(|(id, quantity)| {
            Entry::from(Movement {
                location_id: loc,
                reference_id: stock_use.map(|(header, _)| header),
                reference_type: if stock_use.is_some() {
                    "pos_stock_use"
                } else {
                    "pos_stock_movement"
                },
                allow_negative: already_done,
                ..movement(b, input, *id, "waste", -(*quantity as f64) / 1000.0)
            })
        })
        .collect::<Vec<Entry<'_>>>();
    // The entry's own row, written in this transaction, guards its reference.
    let posted = post(&mut *tx, &products, &entries, References::Guarded).await?;
    let incomplete = expanded.missing || counted.len() < used.len();
    let lines = counted
        .into_iter()
        .zip(posted)
        .map(|((id, quantity), line)| (id, (quantity, line)))
        .collect::<BTreeMap<_, _>>();
    Ok((Used { name, unit, active }, Taken { lines, incomplete }))
}

fn movement<'a>(
    b: i64,
    input: &'a StockChange,
    product_id: i64,
    entry_type: &'a str,
    change: f64,
) -> Movement<'a> {
    Movement {
        business_id: b,
        location_id: 0,
        product_id,
        entry_type,
        change,
        reference_id: None,
        reference_type: "pos_stock_movement",
        transfer_group: None,
        channel: "pos",
        note: &input.note,
        employee: Some(input.employee),
        created_by: Some(input.employee),
        allow_negative: false,
    }
}

async fn apply(tx: &mut MySqlConnection, b: i64, input: &StockChange) -> Result<i64, StockError> {
    let product = input.product;
    let qty = input.quantity;
    let loc = location(&mut *tx, b, input.branch).await?;
    if input.action != StockAction::Waste {
        sqlx::query("SELECT id FROM erp_products WHERE business_id=? AND id=? AND is_active=TRUE AND track_inventory=TRUE")
            .bind(b)
            .bind(product)
            .fetch_one(&mut *tx)
            .await?;
    }
    let movement = |entry_type, change| Movement {
        location_id: loc,
        ..movement(b, input, product, entry_type, change)
    };
    let id = match input.action {
        StockAction::Transfer(to) => {
            let dest = location(&mut *tx, b, to).await?;
            let out = movement("transfer_out", -qty);
            let inbound = Movement {
                location_id: dest,
                reference_type: "pos_stock_transfer",
                ..movement("transfer_in", qty)
            };
            let legs = transfer_legs(out, inbound)?;
            let products = lock_products(&mut *tx, b, [product]).await?;
            let posted = post(&mut *tx, &products, &legs, References::Guarded).await?;
            let (out_id, in_id) = (posted[0].id, posted[1].id);
            sqlx::query("UPDATE stock_ledger SET transfer_group=?,reference_id=IF(id=?, ?,reference_id) WHERE business_id=? AND id IN (?,?)")
                .bind(out_id).bind(in_id).bind(out_id).bind(b).bind(out_id).bind(in_id).execute(&mut *tx).await?;
            in_id
        }
        StockAction::Receive => {
            single_movement(&mut *tx, &movement("purchase", qty))
                .await?
                .id
        }
        StockAction::Adjust => {
            single_movement(&mut *tx, &movement("adjustment", qty))
                .await?
                .id
        }
        StockAction::Waste => take(tx, b, input, None).await?.1.movement(),
    };
    Ok(id)
}
