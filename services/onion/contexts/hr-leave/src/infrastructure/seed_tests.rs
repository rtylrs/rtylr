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
        async move {
            sqlx::raw_sql(sqlx::AssertSqlSafe(sql.as_str()))
                .execute(&pool)
                .await
                .unwrap()
        }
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
    // Tests running alongside take the next ID after the highest one, so the highest is added
    // first. No other test can then be given one of the lower IDs.
    let staff = [(gone, "terminated"), (omar, "invited"), (anna, "active")].map(|(id, status)| {
        format!("({id},{BUSINESS},{BUSINESS},'A','B','{id}@example.invalid','{status}')")
    });
    run(format!("INSERT INTO hr_employees (id,owner_id,business_id,first_name,last_name,email,status) VALUES {}", staff.join(","))).await;
    let (annual, sick, disabled, deleted) = (840_201, 840_202, 840_203, 840_204);
    let types = [(disabled, 0), (sick, 1), (annual, 1)]
        .map(|(id, active)| format!("({id},{BUSINESS},{BUSINESS},'{id}',{active})"));
    run(format!(
        "INSERT INTO hr_leave_types (id,owner_id,business_id,name,is_active) VALUES {}",
        types.join(",")
    ))
    .await;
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
    let seed = |employee| repository.seed_missing_leave_balances(BUSINESS, employee, 0, 2001);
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
    let next_year = repository.seed_missing_leave_balances(BUSINESS, 0, 0, 2002);
    assert_eq!(next_year.await.unwrap(), 9);
    // Without active types or in a business without staff there is nothing to add.
    run(format!(
        "UPDATE hr_leave_types SET is_active=FALSE WHERE business_id={BUSINESS}"
    ))
    .await;
    let empty = repository.seed_missing_leave_balances(BUSINESS, 0, 0, 2003);
    assert_eq!(empty.await.unwrap(), 0);
    clear().await;
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn balances_set_up_at_the_same_moment_do_not_deadlock() {
    let pool = MySqlPoolOptions::new()
        .max_connections(16)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    sqlx::raw_sql(
        "DELETE FROM hr_leave_balances WHERE business_id = 8814; \
         DELETE FROM hr_leave_types WHERE business_id = 8814; \
         DELETE FROM hr_employees WHERE business_id = 8814;",
    )
    .execute(&pool)
    .await
    .unwrap();
    let mut employees = Vec::new();
    for n in 0..30 {
        let employee = sqlx::query(
            "INSERT INTO hr_employees (owner_id, business_id, first_name, last_name, email, status) \
             VALUES (8814, 8814, 'Seed', ?, ?, 'active')",
        )
        .bind(n.to_string())
        .bind(format!("seed{n}@example.test"))
        .execute(&pool)
        .await
        .unwrap();
        employees.push(employee.last_insert_id() as i64);
    }
    for n in 0..10 {
        sqlx::query(
            "INSERT INTO hr_leave_types (owner_id, business_id, name, is_active) \
             VALUES (8814, 8814, ?, TRUE)",
        )
        .bind(format!("Type {n}"))
        .execute(&pool)
        .await
        .unwrap();
    }
    let repository = SqlxLeaveRepository::new(pool.clone());
    for year in 2001..2013 {
        let mut seeds = tokio::task::JoinSet::new();
        // A manager opening everyone's balances while employees open their own.
        for n in 0..16 {
            let repository = repository.clone();
            let employee = if n % 2 == 0 { 0 } else { employees[n] };
            seeds.spawn(async move {
                repository
                    .seed_missing_leave_balances(8814, employee, 0, year)
                    .await
            });
        }
        let mut added = 0;
        while let Some(seeded) = seeds.join_next().await {
            added += seeded.unwrap().unwrap();
        }
        assert_eq!(added, 300, "{year}");
    }
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn everyone_gets_their_days_however_many_balances_there_are() {
    let pool = MySqlPoolOptions::new()
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    // The highest ID goes first here too: tests running alongside add leave types without an ID.
    sqlx::raw_sql(
        "DELETE FROM hr_leave_balances WHERE business_id = 8815; \
         DELETE FROM hr_leave_types WHERE business_id = 8815; \
         DELETE FROM hr_employees WHERE business_id = 8815; \
         INSERT INTO hr_leave_types (id, owner_id, business_id, name, accrual_rule, accrual_amount) VALUES \
         (881504, 8815, 8815, 'Yearly', 'annual', 15), (881503, 8815, 8815, 'Monthly', 'monthly', 1.25), \
         (881502, 8815, 8815, 'Family', 'none', 5), (881501, 8815, 8815, 'Unpaid', 'none', 0);",
    )
    .execute(&pool)
    .await
    .unwrap();
    let mut employees = QueryBuilder::<sqlx::MySql>::new(
        "INSERT INTO hr_employees (owner_id, business_id, first_name, last_name, email, status) ",
    );
    employees.push_values(0..1_100, |mut row, n| {
        row.push_bind(8815)
            .push_bind(8815)
            .push_bind("A")
            .push_bind("B")
            .push_bind(format!("days{n}@example.test"))
            .push_bind("active");
    });
    employees.build().execute(&pool).await.unwrap();
    let repository = SqlxLeaveRepository::new(pool.clone());
    let seed = |leave_type| repository.seed_missing_leave_balances(8815, 0, leave_type, 2001);
    assert_eq!(seed(881503).await.unwrap(), 1_100);
    assert_eq!(seed(0).await.unwrap(), 3_300);
    // One person already has the days up to February, another was prepared the year before.
    sqlx::raw_sql(
        "UPDATE hr_leave_balances SET entitled_days = 2.5, last_accrual_month = 2 \
         WHERE business_id = 8815 AND leave_type_id = 881503 ORDER BY employee_id LIMIT 1; \
         UPDATE hr_leave_balances SET last_accrual_month = -1 \
         WHERE business_id = 8815 AND leave_type_id = 881504 ORDER BY employee_id LIMIT 1;",
    )
    .execute(&pool)
    .await
    .unwrap();
    let days = || async {
        sqlx::query_as::<_, (i64, String, i64)>(
            "SELECT leave_type_id, CAST(entitled_days AS CHAR), COUNT(*) FROM hr_leave_balances \
             WHERE business_id = 8815 GROUP BY leave_type_id, entitled_days ORDER BY leave_type_id",
        )
        .fetch_all(&pool)
        .await
        .unwrap()
    };
    let expected = |monthly: &str| {
        [
            (881501, "0.00".to_string(), 1_100),
            (881502, "0.00".to_string(), 1_100),
            (881503, monthly.to_string(), 1_100),
            (881504, "15.00".to_string(), 1_100),
        ]
    };
    for (month, monthly) in [(3, "3.75"), (3, "3.75"), (4, "5.00")] {
        crate::application::LeaveService::accrue(&repository, 8815, 0, 0, 2001, month)
            .await
            .unwrap();
        assert_eq!(days().await, expected(monthly), "month {month}");
    }
    sqlx::query("DELETE FROM hr_leave_types WHERE business_id = 8815")
        .execute(&pool)
        .await
        .unwrap();
}
