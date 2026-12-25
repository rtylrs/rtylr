use super::{history, resume, SqlOrders};
use crate::{
    application::resume::Change,
    domain::{
        driver::{driver_open, Driver, DriverChange},
        resume::{Failure, Refusal},
    },
};
use sqlx::{MySqlConnection, Row};

/// The order's driver. A driver who has since left the location is named by the order's
/// location while their staff row exists.
async fn current(
    conn: &mut MySqlConnection,
    business: i64,
    order: i64,
    location: i64,
) -> sqlx::Result<Option<Driver>> {
    Ok(sqlx::query_as::<_, (i64, Option<String>)>(
        "SELECT d.driver_user_id,u.name FROM pos_order_drivers d
        LEFT JOIN pos_users u ON u.business_id=d.business_id AND u.user_id=d.driver_user_id AND u.location_id=?
        WHERE d.business_id=? AND d.order_id=?",
    )
    .bind(location)
    .bind(business)
    .bind(order)
    .fetch_optional(conn)
    .await?
    .map(|(user, name)| Driver {
        user,
        name: name.unwrap_or_default(),
    }))
}

/// Takes the driver off an order whose row the caller has locked, and says who it was.
pub(super) async fn clear(
    conn: &mut MySqlConnection,
    business: i64,
    order: i64,
    location: i64,
) -> sqlx::Result<Option<Driver>> {
    let driver = current(conn, business, order, location).await?;
    if driver.is_some() {
        sqlx::query("DELETE FROM pos_order_drivers WHERE business_id=? AND order_id=?")
            .bind(business)
            .bind(order)
            .execute(conn)
            .await?;
    }
    Ok(driver)
}

/// The driver now on the order, and whether this call changed it.
pub(super) async fn set(
    repo: &SqlOrders,
    change: Change<'_, DriverChange>,
) -> Result<(Option<Driver>, bool), Failure> {
    let (business, id, staff) = (change.business, change.id, change.user.user_id);
    let (mut before, branch) = resume::original(repo, business, id).await?;
    change.edit.authorize(branch)?;
    let actor = change
        .identify(repo, branch)
        .await
        .map_err(Failure::Actor)?;
    let mut tx = onion_platform::database::begin_read_committed(&repo.0).await?;
    let row = sqlx::query(
        "SELECT type,status,payment_status,terminal_id,COALESCE(NULLIF(location_id,0),branch_id,0) branch
        FROM pos_orders WHERE business_id=? AND id=? FOR UPDATE",
    )
    .bind(business)
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(Failure::Missing("Order not found"))?;
    if row.try_get::<i64, _>("branch")? != branch {
        return Err(Failure::Actor(Refusal::Location));
    }
    let text = |key: &str| {
        row.try_get::<Option<String>, _>(key)
            .map(Option::unwrap_or_default)
    };
    before.status = text("status")?;
    driver_open(&text("type")?, &before.status, &text("payment_status")?)?;
    let old = current(&mut tx, business, id, branch).await?;
    if old.as_ref().map(|driver| driver.user) == change.edit.driver {
        return Ok((old, false));
    }
    let new = match change.edit.driver {
        None => {
            clear(&mut tx, business, id, branch).await?;
            None
        }
        Some(user) => {
            if branch <= 0 {
                return Err(Failure::Conflict(
                    "This order has no location, so it cannot have a driver",
                ));
            }
            // The rule of the till's staff list (register-staff).
            let name = sqlx::query_scalar::<_, String>(
                "SELECT name FROM pos_users WHERE business_id=? AND location_id=? AND user_id=? AND is_active=TRUE",
            )
            .bind(business)
            .bind(branch)
            .bind(user)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(Failure::Missing("Driver not found at this location"))?;
            sqlx::query(
                "INSERT INTO pos_order_drivers(business_id,order_id,driver_user_id) VALUES(?,?,?)
                ON DUPLICATE KEY UPDATE driver_user_id=VALUES(driver_user_id)",
            )
            .bind(business)
            .bind(id)
            .bind(user)
            .execute(&mut *tx)
            .await?;
            Some(Driver { user, name })
        }
    };
    let terminal = row
        .try_get::<Option<i64>, _>("terminal_id")?
        .filter(|v| *v > 0);
    tx.commit().await?;
    if history::record(
        &repo.0,
        &before,
        business,
        branch,
        terminal,
        actor,
        staff,
        history::Event::Driver(old.as_ref(), new.as_ref()),
    )
    .await
    .is_err()
    {
        eprintln!("failed to record POS driver history")
    }
    Ok((new, true))
}
