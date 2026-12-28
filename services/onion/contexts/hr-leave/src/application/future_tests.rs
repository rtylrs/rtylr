use super::*;
use crate::infrastructure::SqlxLeaveRepository;
use onion_platform::authorization::{EffectiveAccess, EffectiveAppAccess};
use sqlx::mysql::MySqlPoolOptions;

struct TestTenant;

#[async_trait]
impl TenantResolver for TestTenant {
    async fn resolve_business_id(&self, business_id: i64, _: i64) -> Result<i64, String> {
        Ok(business_id)
    }
}

#[tokio::test]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL with CREATE DATABASE privilege"]
async fn future_allowances_recover_once_and_roll_back_failed_grants() {
    let pool = MySqlPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    // Both connections must see the trigger and the same balances.
    let id: u64 = sqlx::query_scalar("SELECT UUID_SHORT()")
        .fetch_one(&pool)
        .await
        .unwrap();
    let db = format!("leave_test_{id}");
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!("CREATE DATABASE {db}")))
        .execute(&pool)
        .await
        .unwrap();
    let result = tokio::spawn(run_in_test_database(pool.clone(), db.clone())).await;
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!("DROP DATABASE {db}")))
        .execute(&pool)
        .await
        .unwrap();
    result.unwrap();
}

async fn run_in_test_database(pool: sqlx::MySqlPool, db: String) {
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "CREATE TABLE {db}.hr_leave_balances LIKE hr_leave_balances;
      CREATE TABLE {db}.hr_leave_requests LIKE hr_leave_requests;
      CREATE TABLE {db}.hr_leave_types LIKE hr_leave_types;
      CREATE TABLE {db}.hr_employees LIKE hr_employees;
      CREATE TABLE {db}.hr_roles LIKE hr_roles;
      CREATE TABLE {db}.hr_employee_roles LIKE hr_employee_roles;
      CREATE TABLE {db}.hr_approval_chains LIKE hr_approval_chains;
      CREATE TABLE {db}.hr_approval_chain_levels LIKE hr_approval_chain_levels;"
    )))
    .execute(&pool)
    .await
    .unwrap();
    let pool = MySqlPoolOptions::new()
        .max_connections(2)
        .min_connections(2)
        .connect_with((*pool.connect_options()).clone().database(&db))
        .await
        .unwrap();
    check_future_balances(pool.clone()).await;
    check_carryover(pool.clone()).await;
    check_ambiguous_carryover(pool.clone()).await;
    check_current_year_accrual(pool.clone()).await;
    check_grouped_accrual(pool.clone()).await;
    check_leave_approvers(pool).await;
}

async fn check_future_balances(pool: sqlx::MySqlPool) {
    let year = current_leave_year() + 1;
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!("INSERT INTO hr_employees(id,business_id,owner_id,user_id,first_name,last_name,email)
        VALUES(1,71,7,9,'A','A','a@example.test'),(2,71,7,10,'B','B','b@example.test'),(3,72,7,11,'C','C','c@example.test');
        INSERT INTO hr_leave_types(id,business_id,owner_id,name,accrual_rule,accrual_amount,is_active)
        VALUES(1,71,7,'Annual','annual',15,1),(2,71,7,'Monthly','monthly',1.5,1),
        (3,71,7,'Partial','annual',20,1),(4,71,7,'Inactive','annual',10,0),(5,72,7,'Other','annual',12,1),(6,71,7,'Manual','annual',18,1);
        INSERT INTO hr_leave_balances(business_id,owner_id,employee_id,leave_type_id,year,entitled_days,used_days,pending_days,last_accrual_month)
        VALUES(71,71,1,1,{year},0,0,0,0),(71,71,1,2,{year},3,2,1,-1),
        (71,71,1,3,{year},4,0,0,3),(71,71,1,4,{year},0,0,0,0),
        (71,71,2,1,{year},0,0,0,0),(72,72,3,5,{year},0,0,0,0),(71,71,1,6,{year},9,0,0,0);")))
        .execute(&pool).await.unwrap();
    let service = LeaveService::new(
        Arc::new(SqlxLeaveRepository::new(pool.clone())),
        Arc::new(TestTenant),
    );
    tokio::try_join!(
        service.ensure_leave_balances_for_year(71, 1, year),
        service.ensure_leave_balances_for_year(71, 1, year),
    )
    .unwrap();
    service
        .ensure_leave_balances_for_year(71, 1, year)
        .await
        .unwrap();
    let rows: Vec<(String, String, String, i32)> = sqlx::query_as(
        "SELECT CAST(entitled_days AS CHAR), CAST(used_days AS CHAR),
                CAST(pending_days AS CHAR), last_accrual_month
         FROM hr_leave_balances ORDER BY id LIMIT 8",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        rows.iter()
            .map(|r| (r.0.as_str(), r.1.as_str(), r.2.as_str(), r.3))
            .collect::<Vec<_>>(),
        [
            ("15.00", "0.00", "0.00", 12),
            ("21.00", "2.00", "1.00", 12),
            ("4.00", "0.00", "0.00", 3),
            ("0.00", "0.00", "0.00", 0),
            ("0.00", "0.00", "0.00", 0),
            ("0.00", "0.00", "0.00", 0),
            ("9.00", "0.00", "0.00", 0)
        ]
    );
    sqlx::raw_sql(
        "CREATE TRIGGER fail_grant BEFORE UPDATE ON hr_leave_balances
         FOR EACH ROW BEGIN
           IF NEW.leave_type_id = 1 THEN
             SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = 'grant interrupted';
           ELSE
             SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = 'selected grant failed';
           END IF;
         END",
    )
    .execute(&pool)
    .await
    .unwrap();
    for (is_owner, is_admin, approve) in [
        (true, false, false),
        (false, true, false),
        (false, false, true),
        (false, false, false),
    ] {
        let user = AuthUser {
            user_id: 9,
            business_id: 71,
            effective_access: Some(EffectiveAccess {
                business_id: 71,
                is_owner,
                is_admin,
                apps: vec![EffectiveAppAccess {
                    app_id: APP_HR.into(),
                    licensed: true,
                    has_access: true,
                    permissions: if approve {
                        vec![DASH_PERMISSION_APPROVE_TIME_OFF.into()]
                    } else {
                        vec![]
                    },
                    ..Default::default()
                }],
                ..Default::default()
            }),
            ..Default::default()
        };
        let employee = service.scope_leave_requests(&user, 71, 9, 2).await.unwrap();
        assert_eq!(
            employee,
            if is_owner || is_admin || approve {
                2
            } else {
                1
            }
        );
        let err = service
            .get_leave_balances_with_total(&user, 71, 9, 2, year + 1)
            .await
            .unwrap_err();
        assert!(err.to_string().contains("grant interrupted"), "{err}");
        if is_owner {
            let date = format!("{}-03-01", year + 1);
            let err = service
                .create_leave_request(
                    &user,
                    71,
                    9,
                    LeaveRequestRecord {
                        employee_id: 1,
                        leave_type_id: 2,
                        start_date: date.clone(),
                        end_date: date,
                        ..Default::default()
                    },
                )
                .await
                .unwrap_err();
            assert!(err.to_string().contains("selected grant failed"), "{err}");
        }
    }
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM hr_leave_balances WHERE year = ?")
        .bind(year + 1)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 0);
    sqlx::raw_sql("DROP TRIGGER fail_grant")
        .execute(&pool)
        .await
        .unwrap();
    tokio::try_join!(
        service.ensure_leave_balances_for_year(71, 0, year + 1),
        service.ensure_leave_balances_for_year(71, 0, year + 1)
    )
    .unwrap();
    let count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM hr_leave_balances WHERE year = ? AND last_accrual_month = 12",
    )
    .bind(year + 1)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(count, 8);
    let user = AuthUser {
        user_id: 9,
        business_id: 71,
        effective_access: Some(EffectiveAccess {
            business_id: 71,
            is_owner: true,
            apps: vec![EffectiveAppAccess {
                app_id: APP_HR.into(),
                licensed: true,
                has_access: true,
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    sqlx::query(
        "INSERT INTO hr_leave_balances (business_id,owner_id,employee_id,leave_type_id,year)
        VALUES (71,71,2,2,?)",
    )
    .bind(year)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::raw_sql(
        "CREATE TRIGGER fail_unrelated BEFORE UPDATE ON hr_leave_balances
        FOR EACH ROW BEGIN IF NEW.leave_type_id = 2 THEN
          SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = 'unrelated grant failed';
        END IF; END",
    )
    .execute(&pool)
    .await
    .unwrap();
    let date = format!("{year}-02-02");
    service
        .create_leave_request(
            &user,
            71,
            9,
            LeaveRequestRecord {
                employee_id: 2,
                leave_type_id: 1,
                start_date: date.clone(),
                end_date: date,
                ..Default::default()
            },
        )
        .await
        .unwrap();
    let count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM hr_leave_balances WHERE business_id=71 AND employee_id=2 AND year=?",
    )
    .bind(year)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(count, 2);
    let err = service
        .get_leave_balances_with_total(&user, 71, 9, 2, year)
        .await
        .unwrap_err();
    assert!(err.to_string().contains("unrelated grant failed"), "{err}");
    sqlx::raw_sql("DROP TRIGGER fail_unrelated")
        .execute(&pool)
        .await
        .unwrap();
    let (balances, _) = service
        .get_leave_balances_with_total(&user, 71, 9, 2, year)
        .await
        .unwrap();
    let annual = balances.iter().find(|r| r.leave_type_id == 1).unwrap();
    assert_eq!((annual.entitled_days, annual.pending_days), (15.0, 1.0));

    sqlx::raw_sql(
        "INSERT INTO hr_leave_types(owner_id,business_id,name)
        WITH RECURSIVE seq(n) AS (SELECT 1 UNION ALL SELECT n+1 FROM seq WHERE n < 496)
        SELECT 7,71,CONCAT('Unpaid ',n) FROM seq;
        INSERT INTO hr_leave_types(owner_id,business_id,name,accrual_rule,accrual_amount)
        VALUES (7,71,'Last','annual',16);",
    )
    .execute(&pool)
    .await
    .unwrap();
    service
        .ensure_leave_balances_for_year(71, 1, year)
        .await
        .unwrap();
    let days: String = sqlx::query_scalar("SELECT CAST(entitled_days AS CHAR) FROM hr_leave_balances
        WHERE business_id = 71 AND employee_id = 1 AND year = ? ORDER BY leave_type_id DESC LIMIT 1")
        .bind(year).fetch_one(&pool).await.unwrap();
    assert_eq!(days, "16.00");
}

async fn check_carryover(pool: sqlx::MySqlPool) {
    let year = current_leave_year() + 1;
    let prev = year - 1;
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!("INSERT INTO hr_employees(id,business_id,owner_id,first_name,last_name,email)
        VALUES(4,73,7,'D','D','d@example.test'),(5,73,7,'E','E','e@example.test');
        INSERT INTO hr_leave_types(id,business_id,owner_id,name,accrual_rule,accrual_amount,max_carryover_days)
        VALUES(800,73,7,'Vacation','annual',15,5),(801,73,7,'Sick','monthly',1,4),
              (802,73,7,'Legacy','annual',10,4),(803,73,7,'No surplus','annual',8,2);
        INSERT INTO hr_leave_balances(business_id,owner_id,employee_id,leave_type_id,year,entitled_days,used_days,pending_days,last_accrual_month)
        VALUES(73,7,4,800,{prev},10,2,1,12),(73,7,4,801,{prev},6,2,1,12),
              (73,7,4,802,{prev},10,0,0,12),(73,7,4,803,{prev},9,7,2,12),
              (73,7,5,800,{prev},6,0,0,12),(73,7,5,801,{prev},3,0,0,12),
              (73,73,4,800,{year},0,0,0,0),(73,73,4,802,{year},12,0,0,12),
              (73,73,5,800,{year},0,0,0,0);")))
        .execute(&pool).await.unwrap();
    let repo = SqlxLeaveRepository::new(pool.clone());
    repo.prepare_future_balances(73, 4, year).await.unwrap();
    let pending: Option<bool> = sqlx::query_scalar(
        "SELECT carryover_applied FROM hr_leave_balances WHERE business_id=73 AND employee_id=4 AND leave_type_id=800 AND year=?"
    ).bind(year).fetch_one(&pool).await.unwrap();
    assert_eq!(pending, Some(false));
    for _ in 0..2 {
        repo.apply_year_end_carryover(73, prev, year).await.unwrap();
    }
    let query = "SELECT employee_id,leave_type_id,CAST(entitled_days AS CHAR),last_accrual_month,carryover_applied
        FROM hr_leave_balances WHERE business_id=73 AND year=? ORDER BY employee_id,leave_type_id LIMIT 10";
    type Balance = (i64, i64, String, i32, Option<bool>);
    let rows: Vec<Balance> = sqlx::query_as(query)
        .bind(year)
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(
        rows,
        vec![
            (4, 800, "20.00".into(), 12, Some(true)),
            (4, 801, "15.00".into(), 12, Some(true)),
            (4, 802, "12.00".into(), 12, None),
            (4, 803, "8.00".into(), 12, Some(true)),
            (5, 800, "5.00".into(), -1, Some(true)),
            (5, 801, "3.00".into(), -1, Some(true)),
        ]
    );
    sqlx::query("UPDATE hr_leave_balances SET used_days=0 WHERE business_id=73 AND leave_type_id=803 AND year=?")
        .bind(prev).execute(&pool).await.unwrap();
    for _ in 0..2 {
        repo.prepare_future_balances(73, 5, year).await.unwrap();
        repo.apply_year_end_carryover(73, prev, year).await.unwrap();
    }
    let after: Vec<Balance> = sqlx::query_as(query)
        .bind(year)
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(&after[..4], &rows[..4]);
    assert_eq!(
        &after[4..6],
        &[
            (5, 800, "20.00".into(), 12, Some(true)),
            (5, 801, "15.00".into(), 12, Some(true))
        ]
    );
}

async fn check_ambiguous_carryover(pool: sqlx::MySqlPool) {
    let year = current_leave_year() + 1;
    let prev = year - 1;
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "INSERT INTO hr_employees(id,business_id,owner_id,first_name,last_name,email)
         VALUES(6,74,7,'F','F','f@example.test');
         INSERT INTO hr_leave_types(id,business_id,owner_id,name,max_carryover_days)
         VALUES(810,74,7,'Duplicate source',5),(811,74,7,'Existing target',5),
               (812,74,7,'Duplicate target',5),(813,74,7,'Negative cap',-1),
               (814,74,7,'Regular',3),(815,74,7,'Unknown carryover history',3);
         INSERT INTO hr_leave_balances(business_id,owner_id,employee_id,leave_type_id,year,entitled_days,last_accrual_month)
         VALUES(74,7,6,810,{prev},8,12),(74,74,6,810,{prev},4,12),
               (74,7,6,811,{prev},7,12),(74,74,6,811,{prev},4,12),(74,74,6,811,{year},0,0),
               (74,7,6,812,{prev},7,12),(74,7,6,812,{year},2,0),(74,74,6,812,{year},3,0),
               (74,7,6,813,{prev},6,12),(74,7,6,814,{prev},6,12),
               (74,7,6,815,{prev},6,12),(74,7,6,815,{year},10,1);"
    ))).execute(&pool).await.unwrap();
    let review = |business: i64| {
        sqlx::query_as::<_, (i64, i64, i64, i64, i64)>(include_str!("../../review_carryover.sql"))
            .bind(business)
            .bind(year)
            .fetch_all(&pool)
    };
    let expected = vec![
        (6, 810, 2, 0, 0),
        (6, 811, 2, 1, 0),
        (6, 812, 1, 2, 0),
        (6, 815, 1, 1, 1),
    ];
    assert_eq!(review(74).await.unwrap(), expected);
    assert!(review(999).await.unwrap().is_empty());
    let repo = SqlxLeaveRepository::new(pool.clone());
    for _ in 0..2 {
        repo.apply_year_end_carryover(74, prev, year).await.unwrap();
    }
    assert_eq!(review(74).await.unwrap(), expected);
    let rows: Vec<(i64, String, i32, Option<bool>)> = sqlx::query_as(
        "SELECT leave_type_id,CAST(entitled_days AS CHAR),last_accrual_month,carryover_applied
         FROM hr_leave_balances WHERE business_id=74 AND year=? ORDER BY leave_type_id,owner_id LIMIT 8",
    ).bind(year).fetch_all(&pool).await.unwrap();
    assert_eq!(
        rows,
        vec![
            (811, "0.00".into(), 0, None),
            (812, "2.00".into(), 0, None),
            (812, "3.00".into(), 0, None),
            (813, "0.00".into(), -1, Some(true)),
            (814, "3.00".into(), -1, Some(true)),
            (815, "10.00".into(), 1, None),
        ]
    );
}

async fn check_current_year_accrual(pool: sqlx::MySqlPool) {
    let year = current_leave_year();
    let prev = year - 1;
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "INSERT INTO hr_employees(id,business_id,owner_id,first_name,last_name,email)
         VALUES(7,75,7,'G','G','g@example.test'),(8,75,7,'H','H','h@example.test');
         INSERT INTO hr_leave_types(id,business_id,owner_id,name,accrual_rule,accrual_amount,max_carryover_days)
         VALUES(820,75,7,'Yearly','annual',15,5);
         INSERT INTO hr_leave_balances(business_id,owner_id,employee_id,leave_type_id,year,entitled_days,last_accrual_month)
         VALUES(75,7,7,820,{prev},6,12),(75,7,8,820,{prev},3,12);"
    ))).execute(&pool).await.unwrap();
    let repo = SqlxLeaveRepository::new(pool.clone());
    let yearly = LeaveTypeRecord {
        id: 820,
        accrual_rule: "annual".into(),
        accrual_amount: 15.0,
        ..Default::default()
    };
    repo.seed_missing_leave_balances(75, 0, 0, year)
        .await
        .unwrap();
    repo.grant_accrued_days(75, 7, &yearly, year, 12)
        .await
        .unwrap();
    repo.apply_year_end_carryover(75, prev, year).await.unwrap();
    let query = "SELECT CAST(entitled_days AS CHAR),last_accrual_month,carryover_applied
        FROM hr_leave_balances WHERE business_id=75 AND year=? ORDER BY employee_id LIMIT 3";
    let rows: Vec<(String, i32, Option<bool>)> = sqlx::query_as(query)
        .bind(year)
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(
        rows,
        vec![
            ("20.00".into(), 12, Some(true)),
            ("3.00".into(), -1, Some(true))
        ]
    );
    repo.grant_accrued_days(75, 8, &yearly, year, 12)
        .await
        .unwrap();
    repo.apply_year_end_carryover(75, prev, year).await.unwrap();
    let rows: Vec<(String, i32, Option<bool>)> = sqlx::query_as(query)
        .bind(year)
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(
        rows,
        vec![
            ("20.00".into(), 12, Some(true)),
            ("18.00".into(), 12, Some(true))
        ]
    );
}

async fn check_grouped_accrual(pool: sqlx::MySqlPool) {
    let year = current_leave_year() - 1;
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "INSERT INTO hr_leave_types(id,business_id,owner_id,name,accrual_rule,accrual_amount)
         VALUES(830,76,7,'Grouped monthly','monthly',1.5),(831,76,7,'Grouped annual','annual',10),
               (832,76,7,'Grouped none','none',9),(833,76,7,'Grouped unset','monthly',0);
         INSERT INTO hr_leave_balances(business_id,owner_id,employee_id,leave_type_id,year,entitled_days,last_accrual_month)
         VALUES(76,7,1,830,{year},0,0),(76,7,2,830,{year},3,2),(76,7,3,830,{year},2,-1),
               (76,7,4,830,{year},9,6),(76,7,5,830,{year},0,4),(76,76,5,830,{year},1,5),
               (76,7,1,831,{year},0,0),(76,7,2,831,{year},1,-1),(76,7,3,831,{year},7,3),
               (76,7,1,832,{year},0,0),(76,7,1,833,{year},0,0),
               (77,77,1,830,{year},0,0);"
    )))
    .execute(&pool)
    .await
    .unwrap();
    let repo = SqlxLeaveRepository::new(pool.clone());
    for _ in 0..2 {
        LeaveService::accrue(&repo, 76, 0, 0, year, 6)
            .await
            .unwrap();
    }
    let rows: Vec<(i64, i64, i64, String, i32)> = sqlx::query_as(
        "SELECT business_id,leave_type_id,employee_id,CAST(entitled_days AS CHAR),last_accrual_month
         FROM hr_leave_balances WHERE business_id IN (76,77)
         ORDER BY business_id,leave_type_id,employee_id,owner_id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        rows,
        vec![
            (76, 830, 1, "9.00".into(), 6),
            (76, 830, 2, "9.00".into(), 6),
            (76, 830, 3, "11.00".into(), 6),
            (76, 830, 4, "9.00".into(), 6),
            // Each balance takes the months it is owed, two and one.
            (76, 830, 5, "3.00".into(), 6),
            (76, 830, 5, "2.50".into(), 6),
            (76, 831, 1, "10.00".into(), 12),
            (76, 831, 2, "11.00".into(), 12),
            (76, 831, 3, "7.00".into(), 3),
            (76, 832, 1, "0.00".into(), 0),
            (76, 833, 1, "0.00".into(), 0),
            (77, 830, 1, "0.00".into(), 0),
        ]
    );
}

async fn check_leave_approvers(pool: sqlx::MySqlPool) {
    sqlx::raw_sql(
        "INSERT INTO hr_employees(id,business_id,owner_id,user_id,first_name,last_name,email,status,created_at)
         VALUES(41,78,7,141,'A','A','a41@example.test','active','2026-01-01'),
               (42,78,7,142,'B','B','b42@example.test','probation','2026-01-02'),
               (43,78,7,143,'C','C','c43@example.test','active','2026-01-03'),
               (44,78,7,144,'D','D','d44@example.test','terminated','2026-01-04'),
               (45,78,7,NULL,'E','E','e45@example.test','active','2026-01-05'),
               (46,78,7,146,'F','F','f46@example.test','active','2026-01-06'),
               (47,79,7,147,'G','G','g47@example.test','active','2026-01-07');
         INSERT INTO hr_roles(id,business_id,owner_id,name,permissions)
         VALUES(51,78,7,'Approver','{\"approve_time_off\":true}'),
               (52,78,7,'Finance','{\"approve_time_off\":false}'),
               (53,78,7,'Lead','{\"approve_time_off\":true}'),
               (54,79,8,'Elsewhere','{\"approve_time_off\":true}');
         INSERT INTO hr_employee_roles(business_id,owner_id,employee_id,role_id)
         VALUES(78,7,41,51),(78,7,42,51),(78,7,42,52),(78,7,43,52),(78,7,44,51),
               (78,7,45,51),(78,7,46,51),(78,7,46,53),(79,8,47,54);
         INSERT INTO hr_approval_chains(id,business_id,owner_id,name,request_type)
         VALUES(61,78,7,'Leave','leave');
         INSERT INTO hr_approval_chain_levels(business_id,owner_id,approval_chain_id,level_order,
                                              approver_type,approver_role_id,approver_employee_id)
         VALUES(78,7,61,1,'role',52,NULL),(78,7,61,2,'employee',NULL,41),
               (78,7,61,3,'either',53,41),(78,7,61,4,'none',NULL,NULL);",
    )
    .execute(&pool)
    .await
    .unwrap();
    let service = LeaveService::new(
        Arc::new(SqlxLeaveRepository::new(pool)),
        Arc::new(TestTenant),
    );
    for (requires_approval, level, employee_id, expected) in [
        (false, 0, 99, vec![146, 142, 141]),
        (false, 0, 42, vec![146, 141]),
        (true, 0, 99, vec![142]),
        (true, 1, 99, vec![141]),
        (true, 2, 99, vec![146, 141]),
        (true, 3, 99, vec![]),
        (true, 4, 99, vec![]),
    ] {
        let approvers = service
            .leave_approvers(
                78,
                &LeaveRequestRecord {
                    employee_id,
                    current_approval_level: level,
                    ..Default::default()
                },
                &LeaveTypeRecord {
                    requires_approval,
                    ..Default::default()
                },
            )
            .await;
        assert_eq!(
            approvers, expected,
            "level {level}, requester {employee_id}"
        );
    }
}
