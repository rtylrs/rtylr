use crate::{
    api::unread, application::scope, domain::Filter, history_tests::reader, infrastructure::Logs,
};
use onion_platform::{auth::AuthUser, authorization::Scope};
use serde_json::Value;
use sqlx::MySqlPool;
use voxie_contracts::contracts::pos::audit::v1::types::{
    AuditLog, ListAuditRequest, ListAuditResponse,
};

const VIEW: &str = "pos:history:view";

/// One connection with empty copies of the tables a read uses.
async fn logs() -> Logs {
    let pool = sqlx::mysql::MySqlPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    for table in [
        "users",
        "businesses",
        "authorization_business_members",
        "pos_users",
        "pos_audit_log",
    ] {
        run(
            &pool,
            &format!("CREATE TEMPORARY TABLE fixture LIKE {table}; ALTER TABLE fixture RENAME TO {table};"),
        )
        .await;
    }
    Logs(pool)
}

async fn run(pool: &MySqlPool, sql: &str) {
    sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
        .execute(pool)
        .await
        .unwrap();
}

fn request() -> ListAuditRequest {
    let now = chrono::Utc::now();
    ListAuditRequest {
        from: (now - chrono::Duration::days(40)).to_rfc3339(),
        to: (now + chrono::Duration::hours(1)).to_rfc3339(),
        limit: 100,
        ..Default::default()
    }
}

async fn read(logs: &Logs, user: &AuthUser, request: ListAuditRequest) -> ListAuditResponse {
    let mut filter = Filter::parse(request).unwrap();
    let access = scope(user, &mut filter).expect("may read");
    logs.page(user.business_id, filter, &access).await.unwrap()
}

fn ids(lines: &[AuditLog]) -> Vec<i64> {
    let mut ids: Vec<_> = lines.iter().map(|line| line.id).collect();
    ids.sort();
    ids
}

fn owner(business: i64) -> AuthUser {
    let mut user = reader(business, &[]);
    user.effective_access.as_mut().unwrap().is_owner = true;
    user
}

fn manager_of(locations: &[&str]) -> AuthUser {
    let mut user = reader(1, &[VIEW]);
    user.effective_access.as_mut().unwrap().apps[0]
        .permission_scopes
        .insert(
            VIEW.into(),
            locations
                .iter()
                .map(|id| Scope {
                    scope_type: "pos_location".into(),
                    id: (*id).into(),
                })
                .collect(),
        );
    user
}

struct Case {
    name: String,
    action: String,
    before: Option<String>,
    after: Option<String>,
    amounts: Vec<(f64, Option<String>)>,
}

/// The lines whose amount the till's reader and this filter must agree on.
fn cases() -> Vec<Case> {
    let state = |value: &Value| (!value.is_null()).then(|| value.to_string());
    let file: Vec<Value> = serde_json::from_str(include_str!("amounts.json")).unwrap();
    file.iter()
        .map(|case| Case {
            name: case["name"].as_str().unwrap().into(),
            action: case["action"].as_str().unwrap().into(),
            before: state(&case["before"]),
            after: state(&case["after"]),
            amounts: case["amounts"]
                .as_array()
                .unwrap()
                .iter()
                .map(|shown| {
                    (
                        shown["amount"].as_f64().unwrap(),
                        shown["currency"].as_str().map(Into::into),
                    )
                })
                .collect(),
        })
        .collect()
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn the_amount_filter_matches_what_the_line_shows() {
    let logs = logs().await;
    let cases = cases();
    for (at, case) in cases.iter().enumerate() {
        for business in [1, 2] {
            sqlx::query(
                "INSERT INTO pos_audit_log(id,business_id,branch_id,employee_id,action,entity_type,before_state,after_state)
                 VALUES(?,?,2,17,?,'x',?,?)",
            )
            .bind(at as i64 + 1 + (business - 1) * 1000)
            .bind(business)
            .bind(&case.action)
            .bind(&case.before)
            .bind(&case.after)
            .execute(&logs.0)
            .await
            .unwrap();
        }
    }
    // The reader never gets a link's record, so its amount must not be findable.
    run(
        &logs.0,
        r#"INSERT INTO pos_audit_log(id,business_id,branch_id,employee_id,action,entity_type,details,after_state) VALUES
           (900,1,2,17,'cash.legacy.linked','register_entry','{"amount":"12.500","currency":"KWD"}','{"amount":"12.500","currency":"KWD"}'),
           (901,1,2,17,'device.legacy.linked','register_entry','{"amount":"12.500","currency":"KWD"}','{"amount":"12.500","currency":"KWD"}')"#,
    )
    .await;
    let mut ranges = vec![(0.0, None), (0.0, Some(1.0)), (5.0, Some(50.0))];
    for (amount, _) in cases.iter().flat_map(|case| &case.amounts) {
        let size = amount.abs();
        ranges.extend([
            (size, Some(size)),
            (size + 0.001, None),
            (0.0, Some(size - 0.001)),
        ]);
    }
    for (min, max) in ranges {
        for currency in ["USD", "LBP", "KWD", "EUR"] {
            let expected: Vec<i64> = cases
                .iter()
                .enumerate()
                .filter(|(_, case)| {
                    case.amounts.iter().any(|(amount, of)| {
                        of.as_deref() == Some(currency)
                            && amount.abs() > min - 0.0001
                            && max.is_none_or(|max| amount.abs() < max + 0.0001)
                    })
                })
                .map(|(at, _)| at as i64 + 1)
                .collect();
            let page = read(
                &logs,
                &owner(1),
                ListAuditRequest {
                    min_amount: format!("{min:.3}"),
                    max_amount: max.map(|max| format!("{max:.3}")).unwrap_or_default(),
                    currency: currency.into(),
                    ..request()
                },
            )
            .await;
            let names = |ids: &[i64]| -> Vec<&str> {
                ids.iter()
                    .map(|id| {
                        cases
                            .get(*id as usize - 1)
                            .map_or("not a case", |case| case.name.as_str())
                    })
                    .collect()
            };
            assert_eq!(
                names(&ids(&page.logs)),
                names(&expected),
                "{min} to {max:?} {currency}"
            );
            assert!(page.applied_filters.contains(&"min_amount".into()));
        }
    }
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn the_person_filter_matches_the_name_the_line_shows() {
    let logs = logs().await;
    run(
        &logs.0,
        r#"INSERT INTO users(id,email,password_hash,full_name) VALUES
             (17,'a@example.invalid','','Maya Account'),(30,'b@example.invalid','','Olga_Owner'),
             (31,'c@example.invalid','','ريم خوري'),(90,'d@example.invalid','','Olga Stranger');
           INSERT INTO businesses(id,owner_id,name) VALUES (1,30,'Two Shots'),(2,90,'Other');
           INSERT INTO authorization_business_members(business_id,user_id,status) VALUES (1,31,'active');
           INSERT INTO pos_users(owner_id,business_id,user_id,location_id,name) VALUES
             (30,1,17,2,'Maya'),(30,1,18,2,'50% Rami'),(30,1,30,2,'  '),(90,2,90,2,'Maya');
           INSERT INTO pos_audit_log(id,business_id,branch_id,employee_id,action,entity_type,after_state) VALUES
             (1,1,2,17,'people.signed_in','x',NULL),
             (2,1,2,18,'people.signed_in','x',NULL),
             (3,1,2,30,'people.signed_in','x',NULL),
             (4,1,2,31,'people.signed_in','x',NULL),
             (5,1,2,90,'people.signed_in','x',NULL),
             (6,1,2,90,'register.entry.reviewed','x','{"reviewed_by":"Dana Dash"}'),
             (7,1,2,17,'register.entry.reviewed','x','{"reviewed_by":"Dana Dash"}'),
             (8,1,2,90,'cash.legacy.linked','x','{"reviewed_by":"Dana Dash"}'),
             (9,1,2,90,'people.signed_in','x','{"reviewed_by":7}'),
             (10,2,2,90,'people.signed_in','x','{"reviewed_by":"Dana Dash"}');"#,
    )
    .await;
    for (name, expected) in [
        ("maya", vec![1, 7]),
        // The staff list's name is the one shown, so the account's does not match.
        ("account", vec![]),
        ("50%", vec![2]),
        ("%", vec![2]),
        ("_", vec![3]),
        ("olga", vec![3]),
        ("\\", vec![]),
        ("!", vec![]),
        ("' OR 1=1 -- ", vec![]),
        ("خوري", vec![4]),
        ("DANA", vec![6]),
        ("stranger", vec![]),
        ("7", vec![]),
    ] {
        let page = read(
            &logs,
            &owner(1),
            ListAuditRequest {
                person: name.into(),
                ..request()
            },
        )
        .await;
        assert_eq!(ids(&page.logs), expected, "{name}");
        assert_eq!(page.applied_filters, ["person"]);
    }
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn a_kind_never_reaches_another_business() {
    let logs = logs().await;
    let actions = [
        "cash.deposit",
        "session.close.counted",
        "sale.cash.rate_flagged",
        "customer.changed",
        "gift_card.settled",
        "giftXcard.settled",
        "register.entry.recorded",
        "order.voided",
    ];
    for (at, action) in actions.iter().enumerate() {
        for business in [1, 2] {
            sqlx::query("INSERT INTO pos_audit_log(id,business_id,branch_id,employee_id,action,entity_type) VALUES(?,?,2,17,?,'x')")
                .bind(at as i64 + 1 + (business - 1) * 100)
                .bind(business)
                .bind(action)
                .execute(&logs.0)
                .await
                .unwrap();
        }
    }
    for (group, expected) in [
        ("cash", vec![1, 2, 3]),
        ("customer", vec![4, 5]),
        ("register", vec![7]),
        ("order", vec![8]),
        ("print", vec![]),
        ("", vec![1, 2, 3, 4, 5, 6, 7, 8]),
    ] {
        let at = |location| ListAuditRequest {
            group: group.into(),
            location_id: location,
            ..request()
        };
        let page = read(&logs, &owner(1), at(0)).await;
        assert_eq!(ids(&page.logs), expected);
        assert_eq!(
            page.applied_filters.contains(&"group".into()),
            !group.is_empty()
        );
        let cashier = reader(1, &["pos:register:use"]);
        assert_eq!(ids(&read(&logs, &cashier, at(2)).await.logs), expected);
    }
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn leaving_the_location_out_reads_only_the_granted_locations() {
    let logs = logs().await;
    run(
        &logs.0,
        "INSERT INTO pos_audit_log(id,business_id,branch_id,terminal_id,employee_id,action,entity_type,after_state) VALUES
           (1,1,2,20,17,'register.entry.recorded','x','{\"amount\":\"5.00\",\"currency\":\"USD\"}'),
           (2,1,3,30,18,'register.entry.recorded','x','{\"amount\":\"5.00\",\"currency\":\"USD\"}'),
           (3,1,4,40,18,'register.entry.recorded','x','{\"amount\":\"5.00\",\"currency\":\"USD\"}'),
           (4,1,0,NULL,30,'device.settings_changed','x',NULL),
           (5,1,0,NULL,30,'people.override_allowed','x',NULL),
           (6,2,2,50,17,'register.entry.recorded','x','{\"amount\":\"5.00\",\"currency\":\"USD\"}'),
           (7,2,0,NULL,17,'device.settings_changed','x',NULL);",
    )
    .await;
    let everything = [1, 2, 3, 4, 5];
    let mut admin = reader(1, &[]);
    admin.effective_access.as_mut().unwrap().is_admin = true;
    for (user, expected, name) in [
        (owner(1), &everything[..], "business"),
        (admin, &everything[..], "business"),
        (manager_of(&[]), &everything[..], "business"),
        (manager_of(&["2"]), &[1, 4][..], "location"),
        (manager_of(&["2", "4"]), &[1, 3, 4][..], "location"),
        (owner(2), &[6, 7][..], "business"),
    ] {
        let page = read(&logs, &user, request()).await;
        assert_eq!(
            (ids(&page.logs).as_slice(), page.scope.as_str()),
            (expected, name)
        );
        // The same person, asking for money: never a line they could not read.
        let paid = read(
            &logs,
            &user,
            ListAuditRequest {
                min_amount: "1".into(),
                currency: "USD".into(),
                ..request()
            },
        )
        .await;
        let money: Vec<_> = expected
            .iter()
            .copied()
            .filter(|id| [1, 2, 3, 6].contains(id))
            .collect();
        assert_eq!(ids(&paid.logs), money);
    }
    // A register somewhere they may not read answers nothing.
    let elsewhere = ListAuditRequest {
        terminal_id: 30,
        ..request()
    };
    assert_eq!(
        ids(&read(&logs, &manager_of(&["2", "4"]), elsewhere).await.logs),
        Vec::<i64>::new()
    );
    let mut filter = Filter::parse(request()).unwrap();
    assert_eq!(scope(&reader(1, &["pos:register:use"]), &mut filter), None);
    assert_eq!(scope(&reader(1, &[]), &mut filter), None);
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn filters_never_show_a_cashier_more_than_their_own_day() {
    let logs = logs().await;
    let paid = r#"'{"amount":"5.00","currency":"USD"}'"#;
    run(
        &logs.0,
        &format!(
            "INSERT INTO pos_users(owner_id,business_id,user_id,location_id,name) VALUES (30,1,17,2,'Maya'),(30,1,18,2,'Maya');
             INSERT INTO pos_audit_log(id,business_id,branch_id,employee_id,action,entity_type,after_state,created_at) VALUES
               (1,1,2,17,'register.entry.recorded','x',{paid},UTC_TIMESTAMP()),
               (2,1,2,18,'register.entry.recorded','x',{paid},UTC_TIMESTAMP()),
               (3,1,2,17,'history.flagged','x',{paid},UTC_TIMESTAMP()),
               (4,1,3,17,'register.entry.recorded','x',{paid},UTC_TIMESTAMP()),
               (5,1,2,17,'register.entry.recorded','x',{paid},UTC_TIMESTAMP()-INTERVAL 25 HOUR),
               (6,1,0,17,'device.settings_changed','x',{paid},UTC_TIMESTAMP()),
               (7,2,2,17,'register.entry.recorded','x',{paid},UTC_TIMESTAMP());"
        ),
    )
    .await;
    let cashier = reader(1, &["pos:register:use"]);
    for narrowed in [
        request(),
        ListAuditRequest {
            min_amount: "1".into(),
            currency: "USD".into(),
            ..request()
        },
        ListAuditRequest {
            person: "Maya".into(),
            ..request()
        },
        ListAuditRequest {
            employee_id: 18,
            ..request()
        },
    ] {
        let page = read(
            &logs,
            &cashier,
            ListAuditRequest {
                location_id: 2,
                ..narrowed
            },
        )
        .await;
        assert_eq!((ids(&page.logs), page.scope.as_str()), (vec![1], "own"));
    }
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn filters_do_not_tell_a_cashier_what_stock_cost() {
    let logs = logs().await;
    run(
        &logs.0,
        "INSERT INTO pos_users(owner_id,business_id,user_id,location_id,name) VALUES (30,1,17,2,'Maya');
         INSERT INTO pos_audit_log(id,business_id,branch_id,employee_id,action,entity_type,after_state,created_at) VALUES
           (1,1,2,17,'stock.wasted','stock_use','{\"name\":\"Milk\",\"cost\":\"13.000\",\"cost_currency\":\"KWD\",\"cost_state\":\"full\"}',UTC_TIMESTAMP());",
    )
    .await;
    let filtered = || ListAuditRequest {
        location_id: 2,
        group: "stock".into(),
        person: "Maya".into(),
        ..request()
    };
    for (user, sees) in [
        (owner(1), true),
        (manager_of(&["2"]), true),
        (reader(1, &["pos:register:use"]), false),
    ] {
        let page = read(&logs, &user, filtered()).await;
        assert_eq!(ids(&page.logs), [1]);
        let state = page.logs[0].after_state.as_deref().unwrap();
        assert!(state.contains("Milk") && state.contains("cost_state"));
        assert_eq!(state.contains("13.000"), sees, "{state}");
        assert_eq!(state.contains("KWD"), sees, "{state}");
        // The cost is no amount of the line, so an amount filter cannot be used to guess it.
        let by_amount = ListAuditRequest {
            min_amount: "0".into(),
            currency: "KWD".into(),
            ..filtered()
        };
        assert!(read(&logs, &user, by_amount).await.logs.is_empty());
    }
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn pages_neither_repeat_nor_skip_a_line_while_new_ones_arrive() {
    let logs = logs().await;
    // Seven lines in one second, then two older ones.
    run(
        &logs.0,
        "INSERT INTO pos_audit_log(id,business_id,branch_id,employee_id,action,entity_type,created_at)
         SELECT n,1,2,17,'order.voided','x',UTC_TIMESTAMP()-INTERVAL IF(n<3,2,1) HOUR FROM
           (SELECT 1 n UNION SELECT 2 UNION SELECT 3 UNION SELECT 4 UNION SELECT 5 UNION SELECT 6 UNION SELECT 7 UNION SELECT 8 UNION SELECT 9) rows_;",
    )
    .await;
    let mut seen = Vec::new();
    let mut cursor = String::new();
    let mut arrived = 100;
    loop {
        let page = read(
            &logs,
            &owner(1),
            ListAuditRequest {
                limit: 2,
                cursor,
                ..request()
            },
        )
        .await;
        seen.extend(page.logs.iter().map(|line| line.id));
        // Now, in the second being read, and a shift close written with an old time.
        run(
            &logs.0,
            &format!(
                "INSERT INTO pos_audit_log(id,business_id,branch_id,employee_id,action,entity_type,created_at) VALUES
                   ({arrived},1,2,17,'order.voided','x',UTC_TIMESTAMP());
                 SET @same=(SELECT created_at FROM pos_audit_log WHERE id=9);
                 INSERT INTO pos_audit_log(id,business_id,branch_id,employee_id,action,entity_type,created_at) VALUES
                   ({arrived}+1,1,2,17,'order.voided','x',@same);
                 INSERT INTO pos_audit_log(id,business_id,branch_id,employee_id,action,entity_type,created_at) VALUES
                   ({arrived}+2,1,2,17,'session.close.counted','x',UTC_TIMESTAMP()-INTERVAL 30 DAY);"
            ),
        )
        .await;
        arrived += 3;
        if page.next_cursor.is_empty() {
            break;
        }
        cursor = page.next_cursor;
        assert!(seen.len() < 40, "cursor did not advance");
        if arrived > 118 {
            break;
        }
    }
    let first: Vec<_> = seen.iter().copied().filter(|id| *id < 100).collect();
    assert_eq!(first, [9, 8, 7, 6, 5, 4, 3, 2, 1]);
    let mut once = seen.clone();
    once.sort();
    once.dedup();
    assert_eq!(once.len(), seen.len());
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn a_search_that_takes_too_long_says_so_and_is_never_an_empty_page() {
    let logs = logs().await;
    let digits = "(SELECT 0 n UNION ALL SELECT 1 UNION ALL SELECT 2 UNION ALL SELECT 3 UNION ALL SELECT 4
        UNION ALL SELECT 5 UNION ALL SELECT 6 UNION ALL SELECT 7 UNION ALL SELECT 8 UNION ALL SELECT 9)";
    run(
        &logs.0,
        &format!(
            "INSERT INTO pos_audit_log(business_id,branch_id,employee_id,action,entity_type,after_state,created_at)
             SELECT 1,2,17,'register.entry.recorded','x','{{\"amount\":\"5.00\",\"currency\":\"USD\"}}',UTC_TIMESTAMP()
             FROM {digits} a JOIN {digits} b JOIN {digits} c JOIN {digits} d;"
        ),
    )
    .await;
    // No line matches, so the server has to read all of them to find that out.
    let nothing = || {
        Filter::parse(ListAuditRequest {
            min_amount: "900".into(),
            currency: "USD".into(),
            ..request()
        })
        .unwrap()
    };
    let user = owner(1);
    let access = scope(&user, &mut nothing()).unwrap();
    let error = logs
        .page_within(1, 1, nothing(), &access)
        .await
        .unwrap_err();
    let answer = unread(&error);
    assert_eq!(
        answer.status(),
        axum::http::StatusCode::UNPROCESSABLE_ENTITY
    );
    let body = axum::body::to_bytes(answer.into_body(), 1024)
        .await
        .unwrap();
    let body: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(body["code"], "history_search_too_long");
    assert_eq!(
        body["message"],
        "This search took too long. Try again or narrow it down."
    );
    // With the time a real read gets, the same search ends and finds nothing.
    let page = logs.page(1, nothing(), &access).await.unwrap();
    assert!(page.logs.is_empty());
    assert_eq!(
        unread(&sqlx::Error::RowNotFound).status(),
        axum::http::StatusCode::INTERNAL_SERVER_ERROR
    );
}
