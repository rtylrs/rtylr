use super::{expand, location, lock_products, post, Entry, Item, Movement, References};
use crate::{
    domain::{StockAction, StockChange, StockUse, StockUseRecorded, INSUFFICIENT_STOCK},
    infrastructure::{begin_move, single_movement, transfer_legs},
};
use sqlx::{MySqlConnection, MySqlPool};

#[derive(Debug, PartialEq)]
pub enum StockError {
    Missing,
    Insufficient,
    /// The client key was already recorded for a different entry.
    KeyReused,
    Storage,
}
impl From<sqlx::Error> for StockError {
    fn from(e: sqlx::Error) -> Self {
        match e {
            // A location of another business is not found.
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
    let id = apply(&mut tx, b, &input, None).await?;
    tx.commit().await?;
    Ok(id)
}

/// Records a waste entry once per client key. A repeat answers with the first result and moves
/// nothing; a repeat with other details is refused.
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
        "INSERT INTO pos_stock_uses(business_id,client_key,use_kind,location_id,product_id,quantity,reason,actor_id,actor_verified,recorded_by)
         VALUES(?,?,?,?,?,?,?,?,?,?)",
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
    .execute(&mut *tx)
    .await
    {
        Ok(done) => done.last_insert_id() as i64,
        Err(sqlx::Error::Database(e)) if e.is_unique_violation() => {
            return recorded(&mut tx, b, &input, &stock_use).await;
        }
        Err(e) => return Err(e.into()),
    };
    let movement_id = apply(&mut tx, b, &input, Some(header)).await?;
    sqlx::query("UPDATE pos_stock_uses SET movement_id=? WHERE business_id=? AND id=?")
        .bind(movement_id)
        .bind(b)
        .bind(header)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(StockUseRecorded {
        movement_id,
        duplicate: false,
    })
}

async fn recorded(
    conn: &mut MySqlConnection,
    b: i64,
    input: &StockChange,
    stock_use: &StockUse,
) -> Result<StockUseRecorded, StockError> {
    // The column keeps three decimals, so MySQL rounds the retried quantity
    // the way it rounded the stored one: 1.2345 is 1.235 both times.
    let (kind, location, product, same_quantity, movement) = sqlx::query_as::<
        _,
        (String, i64, i64, bool, Option<i64>),
    >(
        "SELECT CAST(use_kind AS CHAR),location_id,product_id,quantity=CAST(? AS DECIMAL(14,3)),movement_id
             FROM pos_stock_uses WHERE business_id=? AND client_key=?",
    )
    .bind(input.quantity)
    .bind(b)
    .bind(&stock_use.client_key)
    .fetch_one(conn)
    .await
    .map_err(|_| StockError::Storage)?;
    if kind != stock_use.kind
        || location != input.branch
        || product != input.product
        || !same_quantity
    {
        return Err(StockError::KeyReused);
    }
    Ok(StockUseRecorded {
        movement_id: movement.unwrap_or_default(),
        duplicate: true,
    })
}

async fn apply(
    tx: &mut MySqlConnection,
    b: i64,
    input: &StockChange,
    stock_use: Option<i64>,
) -> Result<i64, StockError> {
    let product = input.product;
    let qty = input.quantity;
    let loc = location(&mut *tx, b, input.branch).await?;
    let waste = if input.action == StockAction::Waste {
        Some(
            expand(
                &mut *tx,
                b,
                vec![Item {
                    product_id: product,
                    quantity: qty,
                }],
            )
            .await?,
        )
    } else {
        None
    };
    let recipe = waste
        .as_ref()
        .is_some_and(|items| items.len() != 1 || !items.contains_key(&product));
    let valid=sqlx::query("SELECT id FROM erp_products WHERE business_id=? AND id=? AND (? OR (is_active=TRUE AND track_inventory=TRUE))")
        .bind(b).bind(product).bind(recipe).fetch_optional(&mut *tx).await?;
    if valid.is_none() {
        return Err(StockError::Missing);
    }
    let movement = |product_id, entry_type, change| Movement {
        business_id: b,
        location_id: loc,
        product_id,
        entry_type,
        change,
        reference_id: stock_use,
        reference_type: if stock_use.is_some() {
            "pos_stock_use"
        } else {
            "pos_stock_movement"
        },
        transfer_group: None,
        channel: "pos",
        note: &input.note,
        employee: Some(input.employee),
        created_by: Some(input.employee),
        allow_negative: false,
    };
    let id = match input.action {
        StockAction::Transfer(to) => {
            let dest = location(&mut *tx, b, to).await?;
            let out = movement(product, "transfer_out", -qty);
            let inbound = Movement {
                location_id: dest,
                reference_type: "pos_stock_transfer",
                ..movement(product, "transfer_in", qty)
            };
            let legs = transfer_legs(out, inbound)?;
            let products = lock_products(&mut *tx, b, [product]).await?;
            let posted = post(&mut *tx, &products, &legs, References::Guarded).await?;
            let (out_id, in_id) = (posted[0].id, posted[1].id);
            sqlx::query("UPDATE stock_ledger SET transfer_group=?,reference_id=IF(id=?, ?,reference_id) WHERE business_id=? AND id IN (?,?)")
                .bind(out_id).bind(in_id).bind(out_id).bind(b).bind(out_id).bind(in_id).execute(&mut *tx).await?;
            in_id
        }
        StockAction::Waste => {
            let mut used = waste.ok_or(StockError::Storage)?;
            used.retain(|_, quantity| *quantity > 0);
            let products = lock_products(&mut *tx, b, used.keys().copied()).await?;
            let entries = used
                .into_iter()
                .filter(|(id, _)| products.tracked(*id))
                .map(|(id, quantity)| movement(id, "waste", -(quantity as f64) / 1000.0).into())
                .collect::<Vec<Entry<'_>>>();
            // The entry's own row, written in this transaction, guards its reference.
            let posted = post(&mut *tx, &products, &entries, References::Guarded).await?;
            posted.last().map_or(0, |line| line.id)
        }
        StockAction::Receive => {
            single_movement(&mut *tx, &movement(product, "purchase", qty))
                .await?
                .id
        }
        StockAction::Adjust => {
            single_movement(&mut *tx, &movement(product, "adjustment", qty))
                .await?
                .id
        }
    };
    Ok(id)
}
