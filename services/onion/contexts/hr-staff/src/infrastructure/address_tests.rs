use super::sync_employee_from_staff;
use sqlx::MySqlPool;

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn staff_are_linked_to_the_employee_with_their_address() {
    let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    // Nothing is saved: the transaction is dropped at the end.
    let mut tx = pool.begin().await.unwrap();
    let business = 9_400_001_i64;
    for (id, email) in [
        (940_000_101_i64, "kim@example.test"),
        (940_000_102, "Sam@Example.test"),
    ] {
        sqlx::query(
            "INSERT INTO hr_employees (id, owner_id, business_id, first_name, last_name, email, status) \
             VALUES (?, ?, ?, 'Before', '', ?, 'active')",
        )
        .bind(id)
        .bind(business)
        .bind(business)
        .bind(email)
        .execute(&mut *tx)
        .await
        .unwrap();
    }
    for (id, email) in [
        (940_000_201_i64, "sam@example.test"),
        (940_000_202, "alex@example.test"),
    ] {
        sqlx::query(
            "INSERT INTO hr_staff (id, owner_id, business_id, first_name, last_name, email, role, start_date, status) \
             VALUES (?, ?, ?, 'After', '', ?, 'staff', '2026-01-01', 'active')",
        )
        .bind(id)
        .bind(business)
        .bind(business)
        .bind(email)
        .execute(&mut *tx)
        .await
        .unwrap();
        sync_employee_from_staff(&mut tx, business, id)
            .await
            .unwrap();
    }
    let employees: Vec<(String, String)> = sqlx::query_as(
        "SELECT first_name, email FROM hr_employees WHERE business_id = ? ORDER BY id",
    )
    .bind(business)
    .fetch_all(&mut *tx)
    .await
    .unwrap();
    let expected = [
        ("Before", "kim@example.test"),
        ("After", "sam@example.test"),
        ("After", "alex@example.test"),
    ];
    assert_eq!(
        employees,
        expected.map(|(name, email)| (name.to_string(), email.to_string()))
    );
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn staff_are_linked_only_to_their_exact_address() {
    let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    // Nothing is saved: the transaction is dropped at the end.
    let mut tx = pool.begin().await.unwrap();
    let business = 9_400_002_i64;
    for (id, email) in [
        (940_000_301_i64, "rené@example.test"),
        (940_000_302, "Rene@Example.test"),
    ] {
        sqlx::query(
            "INSERT INTO hr_employees (id, owner_id, business_id, first_name, last_name, email, status) \
             VALUES (?, ?, ?, 'Before', '', ?, 'active')",
        )
        .bind(id)
        .bind(business)
        .bind(business)
        .bind(email)
        .execute(&mut *tx)
        .await
        .unwrap();
    }
    for (id, email) in [
        (940_000_401_i64, "rene@example.test"),
        (940_000_402, "renè@example.test"),
    ] {
        sqlx::query(
            "INSERT INTO hr_staff (id, owner_id, business_id, first_name, last_name, email, role, start_date, status) \
             VALUES (?, ?, ?, 'After', '', ?, 'staff', '2026-01-01', 'active')",
        )
        .bind(id)
        .bind(business)
        .bind(business)
        .bind(email)
        .execute(&mut *tx)
        .await
        .unwrap();
        sync_employee_from_staff(&mut tx, business, id)
            .await
            .unwrap();
    }
    let employees: Vec<(String, String)> = sqlx::query_as(
        "SELECT first_name, email FROM hr_employees WHERE business_id = ? ORDER BY id",
    )
    .bind(business)
    .fetch_all(&mut *tx)
    .await
    .unwrap();
    let expected = [
        ("Before", "rené@example.test"),
        ("After", "rene@example.test"),
        ("After", "renè@example.test"),
    ];
    assert_eq!(
        employees,
        expected.map(|(name, email)| (name.to_string(), email.to_string()))
    );
}
