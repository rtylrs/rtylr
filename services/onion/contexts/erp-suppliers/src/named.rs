//! Suppliers named at the till: the business's active supplier of a name, or
//! a new one for a manager to complete later.

use sha2::{Digest, Sha256};
use sqlx::{pool::PoolConnection, MySql, MySqlConnection, MySqlPool};

/// A supplier found or added by name: id, stored name, phone, and whether it
/// was added.
pub type Named = (i64, String, String, bool);

/// Holds the business's lock on one supplier name, so two tills, or one entry
/// sent twice, add that supplier once. Names are folded by the name column's
/// own collation, so every spelling [`find`] treats as the same name (letter
/// case, accents) takes the same lock. Release it after the transaction that
/// adds the supplier commits.
pub struct NameLock {
    conn: PoolConnection<MySql>,
    key: String,
    held: bool,
}

impl NameLock {
    pub async fn acquire(pool: &MySqlPool, business: i64, name: &str) -> sqlx::Result<Self> {
        let mut conn = pool.acquire().await?;
        // The sort key of `erp_suppliers.name`'s collation: equal for every
        // spelling the `name=?` lookup matches, unlike a lowercase in Rust.
        let folded: String = sqlx::query_scalar(
            "SELECT HEX(WEIGHT_STRING(CONVERT(? USING utf8mb4) COLLATE utf8mb4_unicode_ci))",
        )
        .bind(name.trim())
        .fetch_one(&mut *conn)
        .await?;
        let hash = Sha256::digest(format!("{business}\0{folded}"));
        let mut lock = Self {
            conn,
            key: format!("erp_supplier:{:.32}", format!("{hash:x}")),
            held: false,
        };
        let acquired: Option<i64> = sqlx::query_scalar("SELECT GET_LOCK(?, 10)")
            .bind(&lock.key)
            .fetch_one(&mut *lock.conn)
            .await?;
        if acquired != Some(1) {
            return Err(sqlx::Error::Protocol(format!(
                "timed out waiting to add supplier of business {business}"
            )));
        }
        lock.held = true;
        Ok(lock)
    }

    pub fn connection(&mut self) -> &mut MySqlConnection {
        &mut self.conn
    }

    pub async fn release(mut self) -> sqlx::Result<()> {
        sqlx::query("SELECT RELEASE_LOCK(?)")
            .bind(&self.key)
            .execute(&mut *self.conn)
            .await?;
        self.held = false;
        Ok(())
    }
}

impl Drop for NameLock {
    // A lock left behind on a pooled connection would block that name until
    // the connection closed, so a cancelled holder closes it instead.
    fn drop(&mut self) {
        if self.held {
            self.conn.close_on_drop();
        }
    }
}

pub async fn find(
    conn: &mut MySqlConnection,
    business: i64,
    name: &str,
) -> sqlx::Result<Option<(i64, String, String)>> {
    sqlx::query_as(
        "SELECT id,name,COALESCE(phone,'') FROM erp_suppliers \
         WHERE business_id=? AND is_active=TRUE AND name=? ORDER BY id LIMIT 1",
    )
    .bind(business)
    .bind(name.trim())
    .fetch_optional(conn)
    .await
}

/// Finds the business's active supplier of that name, or adds it. Call it
/// holding the name's [`NameLock`], on its connection or a transaction on it.
pub async fn find_or_add(
    conn: &mut MySqlConnection,
    business: i64,
    name: &str,
    phone: &str,
) -> sqlx::Result<Named> {
    if let Some((id, name, phone)) = find(&mut *conn, business, name).await? {
        return Ok((id, name, phone, false));
    }
    let (name, phone) = (name.trim(), phone.trim());
    let added = sqlx::query(
        "INSERT INTO erp_suppliers (owner_id,business_id,name,phone,is_active) \
         VALUES (?,?,?,NULLIF(?,''),TRUE)",
    )
    .bind(business)
    .bind(business)
    .bind(name)
    .bind(phone)
    .execute(conn)
    .await?;
    let id = i64::try_from(added.last_insert_id())
        .map_err(|error| sqlx::Error::Decode(Box::new(error)))?;
    Ok((id, name.into(), phone.into(), true))
}

/// The name of the business's supplier `id`, or `None` when the business has
/// no supplier with that id.
pub async fn name_of(
    conn: &mut MySqlConnection,
    business: i64,
    id: i64,
) -> sqlx::Result<Option<String>> {
    sqlx::query_scalar("SELECT name FROM erp_suppliers WHERE business_id=? AND id=?")
        .bind(business)
        .bind(id)
        .fetch_optional(conn)
        .await
}

/// One page of the business's active suppliers, id and name only, sorted by
/// name, and whether another page follows.
pub async fn active_names(
    conn: &mut MySqlConnection,
    business: i64,
    page_size: i64,
    offset: i64,
) -> sqlx::Result<(Vec<(i64, String)>, bool)> {
    let mut suppliers: Vec<(i64, String)> = sqlx::query_as(
        "SELECT id,name FROM erp_suppliers \
         WHERE business_id=? AND is_active=TRUE ORDER BY name,id LIMIT ? OFFSET ?",
    )
    .bind(business)
    .bind(page_size + 1)
    .bind(offset)
    .fetch_all(conn)
    .await?;
    let size = usize::try_from(page_size).unwrap_or_default();
    let has_more = suppliers.len() > size;
    suppliers.truncate(size);
    Ok((suppliers, has_more))
}

/// The payment terms of the business's supplier `id`, or `None` when the
/// business has no such supplier or it has none.
pub async fn payment_terms(
    conn: &mut MySqlConnection,
    business: i64,
    id: i64,
) -> sqlx::Result<Option<String>> {
    Ok(sqlx::query_scalar::<_, Option<String>>(
        "SELECT payment_terms FROM erp_suppliers WHERE business_id=? AND id=?",
    )
    .bind(business)
    .bind(id)
    .fetch_optional(conn)
    .await?
    .flatten())
}

/// The days a supplier gives to pay, read from payment terms written as
/// "Net 30", "30 days" or "30", letter case ignored. `None` for any other
/// wording or more than a year.
pub fn payment_days(terms: &str) -> Option<i64> {
    let terms = terms.trim().to_ascii_lowercase();
    let number = terms.strip_prefix("net").unwrap_or(&terms).trim_start();
    let number = number
        .strip_suffix("days")
        .or_else(|| number.strip_suffix("day"))
        .unwrap_or(number)
        .trim_end();
    if number.is_empty() || number.len() > 3 || !number.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    number.parse().ok().filter(|days| (0..=365).contains(days))
}

#[cfg(test)]
mod terms_tests {
    use super::payment_days;

    #[test]
    fn payment_terms_give_the_days_to_pay() {
        for (terms, days) in [
            ("Net 30", Some(30)),
            ("net 15", Some(15)),
            ("NET30", Some(30)),
            (" 45 days ", Some(45)),
            ("1 day", Some(1)),
            ("60", Some(60)),
            ("Net 0", Some(0)),
            ("365", Some(365)),
            ("366", None),
            ("Net 1000", None),
            ("Due on receipt", None),
            ("Net -5", None),
            ("Net 30 days", Some(30)),
            ("2/10 Net 30", None),
            ("", None),
            ("net", None),
            ("days", None),
        ] {
            assert_eq!(payment_days(terms), days, "{terms:?}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NORTH: i64 = 99_341_201;
    const SOUTH: i64 = 99_341_202;
    const CAFE: i64 = 99_341_203;

    async fn add(pool: &MySqlPool, business: i64, name: &str) -> sqlx::Result<Named> {
        let mut lock = NameLock::acquire(pool, business, name).await?;
        let mut tx = sqlx::Connection::begin(lock.connection()).await?;
        let named = find_or_add(&mut tx, business, name, "").await?;
        tx.commit().await?;
        lock.release().await?;
        Ok(named)
    }

    #[tokio::test]
    #[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
    async fn a_name_typed_at_once_on_two_tills_adds_one_supplier() -> sqlx::Result<()> {
        let pool = sqlx::mysql::MySqlPoolOptions::new()
            .max_connections(4)
            .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
            .await?;
        let clear = || {
            sqlx::query("DELETE FROM erp_suppliers WHERE business_id IN (?,?)")
                .bind(NORTH)
                .bind(SOUTH)
                .execute(&pool)
        };
        clear().await?;
        let (one, two, three) = tokio::join!(
            add(&pool, NORTH, "Milk Farm"),
            add(&pool, NORTH, "MILK FARM "),
            add(&pool, NORTH, "Milk Farm"),
        );
        let (one, two, three) = (one?, two?, three?);
        let added = [&one, &two, &three].iter().filter(|n| n.3).count();
        let south = add(&pool, SOUTH, "milk farm").await?;
        let north = find(&mut *pool.acquire().await?, NORTH, "milk farm").await?;
        let foreign = name_of(&mut *pool.acquire().await?, NORTH, south.0).await?;
        clear().await?;
        assert_eq!(added, 1);
        assert_eq!((one.0, one.0), (two.0, three.0));
        assert!(south.3);
        assert_ne!(south.0, one.0);
        assert_eq!(north.map(|n| n.0), Some(one.0));
        assert_eq!(foreign, None);
        Ok(())
    }

    #[tokio::test]
    #[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
    async fn spellings_the_name_lookup_treats_as_one_add_one_supplier() -> sqlx::Result<()> {
        let pool = sqlx::mysql::MySqlPoolOptions::new()
            .max_connections(4)
            .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
            .await?;
        let clear = || {
            sqlx::query("DELETE FROM erp_suppliers WHERE business_id=?")
                .bind(CAFE)
                .execute(&pool)
        };
        clear().await?;
        let (one, two, three) = tokio::join!(
            add(&pool, CAFE, "Café Beans"),
            add(&pool, CAFE, "CAFE BEANS"),
            add(&pool, CAFE, "cafe beans"),
        );
        let (one, two, three) = (one?, two?, three?);
        let rows: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM erp_suppliers WHERE business_id=?")
                .bind(CAFE)
                .fetch_one(&pool)
                .await?;
        clear().await?;
        assert_eq!([&one, &two, &three].iter().filter(|n| n.3).count(), 1);
        assert_eq!((one.0, one.0), (two.0, three.0));
        assert_eq!(rows, 1);
        Ok(())
    }
}
