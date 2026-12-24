//! Matching a contact to an existing customer.

/// The customer with this email, or failing that this phone, oldest first. An empty
/// email or phone matches nobody. Both columns ignore case, so neither is wrapped in
/// `LOWER`, which would keep MySQL from using their indexes.
pub async fn find_by_contact(
    conn: &mut sqlx::MySqlConnection,
    business_id: i64,
    email: &str,
    phone: &str,
) -> sqlx::Result<Option<i64>> {
    for (sql, value) in [
        (
            "SELECT id FROM crm_customers WHERE business_id = ? AND email = ? ORDER BY id LIMIT 1",
            email,
        ),
        (
            "SELECT id FROM crm_customers WHERE business_id = ? AND phone = ? ORDER BY id LIMIT 1",
            phone,
        ),
    ] {
        if value.is_empty() {
            continue;
        }
        let found = sqlx::query_scalar(sql)
            .bind(business_id)
            .bind(value)
            .fetch_optional(&mut *conn)
            .await?;
        if found.is_some() {
            return Ok(found);
        }
    }
    Ok(None)
}

/// Records that the customer agreed to marketing. A box left empty withdraws nothing, so
/// callers only use this when it was ticked.
pub async fn opt_in(
    conn: &mut sqlx::MySqlConnection,
    business_id: i64,
    customer_id: i64,
) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE crm_customers SET consent = JSON_SET(IF(JSON_TYPE(consent) = 'OBJECT', consent, \
         JSON_OBJECT()), '$.marketing', CAST('true' AS JSON)) WHERE business_id = ? AND id = ?",
    )
    .bind(business_id)
    .bind(customer_id)
    .execute(conn)
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    #[ignore = "requires a migrated MySQL database"]
    async fn email_beats_phone_and_both_use_an_index() {
        let pool = sqlx::MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
            .await
            .unwrap();
        // Never committed, so the rows disappear with the transaction.
        let mut tx = pool.begin().await.unwrap();
        let mut businesses = Vec::new();
        for _ in 0..2 {
            let name = uuid::Uuid::new_v4().to_string();
            let user = sqlx::query("INSERT INTO users (email, password_hash) VALUES (?, '')")
                .bind(format!("{name}@example.invalid"))
                .execute(&mut *tx)
                .await
                .unwrap()
                .last_insert_id();
            let business =
                sqlx::query("INSERT INTO businesses (owner_id, name, slug) VALUES (?, ?, ?)")
                    .bind(user)
                    .bind(&name)
                    .bind(&name)
                    .execute(&mut *tx)
                    .await
                    .unwrap()
                    .last_insert_id();
            businesses.push((business as i64, user));
        }
        let mut ids = Vec::new();
        for (at, email, phone) in [
            (0, Some("Ana@Example.test"), Some("111")),
            (0, None, Some("222")),
            (0, Some("ben@example.test"), Some("222")),
            (0, Some(""), Some("")),
            (1, Some("cat@example.test"), Some("333")),
        ] {
            let (business, owner) = businesses[at];
            let row = sqlx::query(
                "INSERT INTO crm_customers (business_id, owner_id, first_name, email, phone) \
                 VALUES (?, ?, 'Test', ?, ?)",
            )
            .bind(business)
            .bind(owner)
            .bind(email)
            .bind(phone)
            .execute(&mut *tx)
            .await
            .unwrap();
            ids.push(row.last_insert_id() as i64);
        }
        let here = businesses[0].0;
        for (email, phone, expected) in [
            ("ana@example.test", "", Some(ids[0])),
            ("ANA@example.test", "222", Some(ids[0])),
            ("nobody@example.test", "222", Some(ids[1])),
            ("ben@example.test", "111", Some(ids[2])),
            ("", "111", Some(ids[0])),
            ("nobody@example.test", "999", None),
            ("cat@example.test", "333", None),
            ("", "", None),
        ] {
            let found = find_by_contact(&mut tx, here, email, phone).await.unwrap();
            assert_eq!(found, expected, "{email} {phone}");
        }
        let indexes: Vec<String> = sqlx::query_scalar(
            "SELECT INDEX_NAME FROM INFORMATION_SCHEMA.STATISTICS \
             WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'crm_customers' \
               AND SEQ_IN_INDEX = 2 AND COLUMN_NAME IN ('email', 'phone')",
        )
        .fetch_all(&mut *tx)
        .await
        .unwrap();
        assert!(indexes.len() >= 2, "{indexes:?}");
    }
}
