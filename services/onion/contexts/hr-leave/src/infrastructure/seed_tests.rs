use super::*;
use sqlx::mysql::MySqlPoolOptions;

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn missing_balances_are_added_whatever_other_balances_exist() {
    const BUSINESS: i64 = 8_401;
    let pool = MySqlPoolOptions::new()
        .max_connections(2)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    let run = |sql: String| {
        let pool = pool.clone();
        async move { sqlx::raw_sql(&sql).execute(&pool).await.unwrap() }
    };
    let clear = || async {
        for table in ["hr_leave_balances", "hr_leave_types", "hr_employees"] {
            run(format!("DELETE FROM {table} WHERE business_id={BUSINESS}")).await;
        }
    };
    let balance = |id: i64, employee: i64, leave_type: i64, year: i32| {
        run(format!("INSERT INTO hr_leave_balances (owner_id,business_id,employee_id,leave_type_id,year) VALUES ({id},{BUSINESS},{employee},{leave_type},{year})"))
    };
    clear().await;
    let (anna, omar, gone) = (840_101, 840_102, 840_103);
    for (id, status) in [(anna, "active"), (omar, "invited"), (gone, "terminated")] {
        run(format!("INSERT INTO hr_employees (id,owner_id,business_id,first_name,last_name,email,status) VALUES ({id},{BUSINESS},{BUSINESS},'A','B','{id}@example.invalid','{status}')")).await;
    }
    let (annual, sick, disabled, deleted) = (840_201, 840_202, 840_203, 840_204);
    for (id, active) in [(annual, 1), (sick, 1), (disabled, 0)] {
        run(format!("INSERT INTO hr_leave_types (id,owner_id,business_id,name,is_active) VALUES ({id},{BUSINESS},{BUSINESS},'{id}',{active})")).await;
    }
    // Anna has as many balances as there are active types, but none for sick leave.
    // One is held twice, under an old owner.
    balance(BUSINESS, anna, annual, 2001).await;
    balance(1, anna, annual, 2001).await;
    balance(BUSINESS, anna, disabled, 2001).await;
    balance(BUSINESS, anna, deleted, 2001).await;
    balance(BUSINESS, anna, sick, 2000).await;
    for leave_type in [annual, sick] {
        balance(BUSINESS, omar, leave_type, 2001).await;
    }

    let repository = SqlxLeaveRepository::new(pool.clone());
    let seed = |employee| repository.seed_missing_leave_balances(BUSINESS, employee, 2001);
    assert_eq!(seed(omar).await.unwrap(), 0);
    assert_eq!(seed(0).await.unwrap(), 1);
    let added: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM hr_leave_balances WHERE business_id=? AND employee_id=? AND leave_type_id=? AND year=2001")
        .bind(BUSINESS)
        .bind(anna)
        .bind(sick)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(added, 1);
    assert_eq!(seed(0).await.unwrap(), 0);

    // Enabling a type, bringing someone back and starting a year all leave gaps.
    run(format!(
        "UPDATE hr_leave_types SET is_active=TRUE WHERE id={disabled}"
    ))
    .await;
    assert_eq!(seed(0).await.unwrap(), 1);
    run(format!(
        "UPDATE hr_employees SET status='active' WHERE id={gone}"
    ))
    .await;
    assert_eq!(seed(0).await.unwrap(), 3);
    assert_eq!(seed(0).await.unwrap(), 0);
    let next_year = repository.seed_missing_leave_balances(BUSINESS, 0, 2002);
    assert_eq!(next_year.await.unwrap(), 9);
    // Without active types or in a business without staff there is nothing to add.
    run(format!(
        "UPDATE hr_leave_types SET is_active=FALSE WHERE business_id={BUSINESS}"
    ))
    .await;
    let empty = repository.seed_missing_leave_balances(BUSINESS, 0, 2003);
    assert_eq!(empty.await.unwrap(), 0);
    clear().await;
}
