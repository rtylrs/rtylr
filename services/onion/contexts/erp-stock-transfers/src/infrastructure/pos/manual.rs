use super::{expand, location, lock_products, post, Entry, Item, Movement, References};
use crate::{
    domain::{StockAction, StockChange, INSUFFICIENT_STOCK},
    infrastructure::{begin_move, single_movement, transfer_legs},
};
use sqlx::MySqlPool;

#[derive(Debug, PartialEq)]
pub enum StockError {
    Missing,
    Insufficient,
    Storage,
}
impl From<sqlx::Error> for StockError {
    fn from(_: sqlx::Error) -> Self {
        Self::Storage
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
    let product = input.product;
    let qty = input.quantity;
    let loc = location(&mut tx, b, input.branch).await?;
    let waste = if input.action == StockAction::Waste {
        Some(
            expand(
                &mut tx,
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
        reference_id: None,
        reference_type: "pos_stock_movement",
        transfer_group: None,
        channel: "pos",
        note: &input.note,
        employee: Some(input.employee),
        created_by: Some(input.employee),
        allow_negative: false,
    };
    let id = match input.action {
        StockAction::Transfer(to) => {
            let dest = location(&mut tx, b, to).await?;
            let out = movement(product, "transfer_out", -qty);
            let inbound = Movement {
                location_id: dest,
                reference_type: "pos_stock_transfer",
                ..movement(product, "transfer_in", qty)
            };
            let legs = transfer_legs(out, inbound)?;
            let products = lock_products(&mut tx, b, [product]).await?;
            let posted = post(&mut tx, &products, &legs, References::Guarded).await?;
            let (out_id, in_id) = (posted[0].id, posted[1].id);
            sqlx::query("UPDATE stock_ledger SET transfer_group=?,reference_id=IF(id=?, ?,reference_id) WHERE business_id=? AND id IN (?,?)")
                .bind(out_id).bind(in_id).bind(out_id).bind(b).bind(out_id).bind(in_id).execute(&mut *tx).await?;
            in_id
        }
        StockAction::Waste => {
            let mut used = waste.ok_or(StockError::Storage)?;
            used.retain(|_, quantity| *quantity > 0);
            let products = lock_products(&mut tx, b, used.keys().copied()).await?;
            let entries = used
                .into_iter()
                .filter(|(id, _)| products.tracked(*id))
                .map(|(id, quantity)| movement(id, "waste", -(quantity as f64) / 1000.0).into())
                .collect::<Vec<Entry<'_>>>();
            let posted = post(&mut tx, &products, &entries, References::Guarded).await?;
            posted.last().map_or(0, |line| line.id)
        }
        StockAction::Receive => {
            single_movement(&mut tx, &movement(product, "purchase", qty))
                .await?
                .id
        }
        StockAction::Adjust => {
            single_movement(&mut tx, &movement(product, "adjustment", qty))
                .await?
                .id
        }
    };
    tx.commit().await?;
    Ok(id)
}
