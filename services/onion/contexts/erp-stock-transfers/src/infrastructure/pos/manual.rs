use super::{expand, location, single, tracked, Item, Movement};
use crate::{
    domain::{StockAction, StockChange, INSUFFICIENT_STOCK},
    infrastructure::transfer_tx,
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
    let mut tx = pool.begin().await?;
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
            let (out_id, in_id) = transfer_tx(&mut tx, &out, &inbound).await?;
            sqlx::query("UPDATE stock_ledger SET transfer_group=?,reference_id=IF(id=?, ?,reference_id) WHERE business_id=? AND id IN (?,?)")
                .bind(out_id).bind(in_id).bind(out_id).bind(b).bind(out_id).bind(in_id).execute(&mut *tx).await?;
            in_id
        }
        StockAction::Waste => {
            let mut last = 0;
            for (id, quantity) in waste.ok_or(StockError::Storage)? {
                if quantity > 0 && tracked(&mut tx, b, id).await? {
                    last = single(&mut tx, &movement(id, "waste", -(quantity as f64) / 1000.0))
                        .await?;
                }
            }
            last
        }
        StockAction::Receive => single(&mut tx, &movement(product, "purchase", qty)).await?,
        StockAction::Adjust => single(&mut tx, &movement(product, "adjustment", qty)).await?,
    };
    tx.commit().await?;
    Ok(id)
}
