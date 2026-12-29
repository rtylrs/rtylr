use super::*;
use crate::application::location_tests::{device, roster, Employees, CASHIER};
use serde_json::{json, Value};
use sqlx::MySqlPool;

const PIN: &str = "728364";
const WRONG: &str = "915273";
const VERIFY: &str = "/pos/user/v1/users/verify-pin";
const RESET: &str = "/pos/user/v1/users/reset-pin";
const REGISTER: &str = "/pos/user/v1/pin-register";
const SIGN_OUT: &str = "/pos/user/v1/pin-sign-out";

/// Business 1 has Maya (20) and Rami (22) at location 4 with register 40, and
/// register 50 at location 5. Business 2 has Lea (21) at 9 with register 90.
struct Shop {
    pool: MySqlPool,
    gate: Arc<Gate>,
    app: Router,
}

async fn shop() -> Shop {
    let (roster, pool) = roster().await.unwrap();
    let hash = onion_pos_manager::domain::hash_pin(PIN).unwrap();
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "INSERT INTO businesses(id,owner_id,name,is_active) VALUES (1,1,'Two Shots',TRUE),(2,30,'Other',TRUE);
         INSERT INTO authorization_business_members(business_id,user_id,status) VALUES
           (1,20,'active'),(1,22,'active'),(2,21,'active');
         INSERT INTO pos_member_locations(business_id,user_id,location_id) VALUES
           (1,7,4),(1,20,4),(1,22,4),(2,12,9),(2,21,9);
         INSERT INTO pos_users(id,owner_id,business_id,user_id,location_id,name,pin_hash) VALUES
           (31,1,1,20,4,'Maya','{hash}'),(32,1,1,22,4,'Rami','{hash}'),(33,30,2,21,9,'Lea','{hash}');
         INSERT INTO pos_terminals(id,business_id,branch_id,name,is_active) VALUES
           (40,1,4,'Bar',TRUE),(50,1,5,'Door',FALSE),(90,2,9,'Counter',TRUE);"
    )))
    .execute(&pool)
    .await
    .unwrap();
    let gate = Arc::new(Gate::new("people-tests", Arc::new(Employees)).with_history(pool.clone()));
    let orders = Orders {
        repository: Arc::new(onion_pos_orders::infrastructure::SqlOrders(pool.clone())),
        backplane: roster.backplane.clone(),
    };
    Shop {
        app: router(roster, orders, gate.clone()),
        pool,
        gate,
    }
}

fn till() -> AuthUser {
    device(7, 1, false, false, CASHIER)
}
fn other_till() -> AuthUser {
    device(12, 2, false, false, CASHIER)
}
fn pin(location: i64, user: i64, pin: &str, terminal: Option<i64>) -> Value {
    let mut body =
        json!({"location_id": location.to_string(), "user_id": user.to_string(), "pin": pin});
    if let Some(id) = terminal {
        body["terminal_id"] = json!(id.to_string());
    }
    body
}

impl Shop {
    async fn post(&self, user: &AuthUser, path: &str, body: Value) -> (u16, Value) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let app = self.app.clone().layer(Extension(user.clone()));
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let answer = send(address, path, body.to_string()).await;
        server.abort();
        answer
    }
    async fn lines(&self) -> Vec<Line> {
        type Row = (
            i64,
            i64,
            Option<i64>,
            i64,
            Option<i64>,
            Option<i64>,
            String,
            Option<i64>,
            String,
        );
        let rows: Vec<Row> = sqlx::query_as(
            "SELECT business_id,branch_id,terminal_id,employee_id,pos_user_id,recorded_by_user_id,action,entity_id,
                CAST(after_state AS CHAR) FROM pos_audit_log ORDER BY id",
        )
        .fetch_all(&self.pool)
        .await
        .unwrap();
        rows.into_iter()
            .map(|r| Line {
                business_id: r.0,
                branch_id: r.1,
                terminal_id: r.2,
                employee_id: r.3,
                pos_user_id: r.4,
                recorded_by_user_id: r.5,
                action: r.6,
                entity_id: r.7,
                state: r.8,
            })
            .collect()
    }
    /// The lockout's wait is over; its count stays.
    async fn wait_out(&self) {
        sqlx::query("UPDATE pos_user_pin_attempts SET last_failure_at=last_failure_at-1000")
            .execute(&self.pool)
            .await
            .unwrap();
    }
    async fn failures(&self) -> i64 {
        sqlx::query_scalar(
            "SELECT CAST(COALESCE(SUM(failures),0) AS SIGNED) FROM pos_user_pin_attempts",
        )
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }
    async fn everything_stored(&self) -> String {
        sqlx::query_scalar::<_, String>(
            "SELECT CONCAT_WS('|',action,entity_type,CAST(details AS CHAR),reason,note,
                CAST(before_state AS CHAR),CAST(after_state AS CHAR),history_key,ip_address) FROM pos_audit_log",
        )
        .fetch_all(&self.pool)
        .await
        .unwrap()
        .join("\n")
    }
    /// History can no longer be written, whatever the line.
    async fn break_history(&self) {
        sqlx::query("ALTER TABLE pos_audit_log DROP COLUMN action")
            .execute(&self.pool)
            .await
            .unwrap();
    }
}

async fn send(address: std::net::SocketAddr, path: &str, body: String) -> (u16, Value) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut stream = tokio::net::TcpStream::connect(address).await.unwrap();
    let request = format!(
        "POST {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).await.unwrap();
    let status = answer[9..12].parse().unwrap();
    let body = answer.split_once("\r\n\r\n").unwrap().1;
    (status, serde_json::from_str(body).unwrap_or_default())
}

#[derive(Debug, PartialEq)]
struct Line {
    business_id: i64,
    branch_id: i64,
    terminal_id: Option<i64>,
    employee_id: i64,
    pos_user_id: Option<i64>,
    recorded_by_user_id: Option<i64>,
    action: String,
    entity_id: Option<i64>,
    state: String,
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn every_wrong_pin_leaves_one_line_without_the_pin() {
    let shop = shop().await;
    for attempt in 1..=5 {
        let (status, _) = shop
            .post(&till(), VERIFY, pin(4, 20, WRONG, Some(40)))
            .await;
        assert_eq!(status, 401);
        assert_eq!(shop.failures().await, attempt);
        if attempt < 5 {
            shop.wait_out().await;
        }
    }
    let wrong = |business, branch, terminal, employee, recorder, entity| Line {
        business_id: business,
        branch_id: branch,
        terminal_id: terminal,
        employee_id: employee,
        pos_user_id: None,
        recorded_by_user_id: Some(recorder),
        action: "people.pin_wrong".into(),
        entity_id: Some(entity),
        state: "{}".into(),
    };
    let maya = || wrong(1, 4, Some(40), 20, 7, 31);
    assert_eq!(shop.lines().await, [maya(), maya(), maya(), maya(), maya()]);

    // However many times a locked PIN is tried, right or wrong, it is one line.
    for tried in [WRONG, PIN, WRONG, WRONG] {
        let (status, _) = shop
            .post(&till(), VERIFY, pin(4, 20, tried, Some(40)))
            .await;
        assert_eq!(status, 401);
    }
    let lines = shop.lines().await;
    assert_eq!(lines.len(), 6);
    assert_eq!(
        (lines[5].action.as_str(), lines[5].employee_id),
        ("people.pin_locked", 20)
    );

    // An id that is on nobody's staff list here writes nothing.
    for (user, location, chosen) in [(till(), 4, 999), (till(), 4, 21), (other_till(), 9, 20)] {
        let (status, _) = shop
            .post(&user, VERIFY, pin(location, chosen, WRONG, None))
            .await;
        assert_eq!(status, 401);
    }
    assert_eq!(shop.lines().await.len(), 6);

    // The other business has its own lines, and a till that names no register.
    let (status, _) = shop
        .post(&other_till(), VERIFY, pin(9, 21, WRONG, None))
        .await;
    assert_eq!(status, 401);
    assert_eq!(shop.lines().await[6], wrong(2, 9, None, 21, 12, 33));

    let stored = shop.everything_stored().await;
    assert!(!stored.contains(WRONG) && !stored.contains(PIN) && !stored.contains("$2"));
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn a_sign_in_and_its_sign_out_are_each_one_line() {
    let shop = shop().await;
    let (status, signed_in) = shop.post(&till(), VERIFY, pin(4, 20, PIN, Some(40))).await;
    assert_eq!(status, 200);
    let token = signed_in["operator_token"].as_str().unwrap().to_owned();
    let out = json!({"operator_token": token, "occurred_at": chrono::Utc::now().to_rfc3339()});
    for _ in 0..3 {
        let (status, answer) = shop.post(&till(), SIGN_OUT, out.clone()).await;
        assert_eq!((status, &answer["success"]), (200, &json!(true)));
    }
    let maya = |action: &str| Line {
        business_id: 1,
        branch_id: 4,
        terminal_id: Some(40),
        employee_id: 20,
        pos_user_id: Some(31),
        recorded_by_user_id: Some(7),
        action: action.into(),
        entity_id: Some(31),
        state: "{}".into(),
    };
    let both = [maya("people.signed_in"), maya("people.signed_out")];
    assert_eq!(shop.lines().await, both);

    // Nobody else can use the token, and nothing in the body can say who or where.
    let forged =
        json!({"operator_token": token, "location_id": "9", "user_id": "21", "terminal_id": "90"});
    for user in [other_till(), device(8, 1, false, false, CASHIER)] {
        assert_eq!(shop.post(&user, SIGN_OUT, forged.clone()).await.0, 400);
    }
    let no_pos = device(7, 1, false, false, &["pos:products:view"]);
    assert_eq!(shop.post(&no_pos, SIGN_OUT, out.clone()).await.0, 403);
    for body in [
        json!({}),
        json!({"operator_token": "made.up.token"}),
        json!({"operator_token": token, "occurred_at": "yesterday"}),
    ] {
        assert_eq!(shop.post(&till(), SIGN_OUT, body).await.0, 400);
    }
    assert_eq!(shop.post(&till(), SIGN_OUT, forged).await.0, 200);
    assert_eq!(shop.lines().await, both);
    assert!(!shop.everything_stored().await.contains(&token));

    // The register has moved since: the sign-out still names where it was.
    let (token, _) = shop.gate.issue_at(1, 4, Some(40), 22, 32, 7).unwrap();
    sqlx::query("UPDATE pos_terminals SET branch_id=5 WHERE id=40")
        .execute(&shop.pool)
        .await
        .unwrap();
    let body = json!({"operator_token": token});
    assert_eq!(shop.post(&till(), SIGN_OUT, body).await.0, 200);
    let last = &shop.lines().await[2];
    assert_eq!(
        (last.branch_id, last.terminal_id, last.employee_id),
        (4, Some(40), 22)
    );
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn a_till_that_becomes_another_register_keeps_the_sign_in() {
    let shop = shop().await;
    sqlx::query(
        "INSERT INTO pos_terminals(id,business_id,branch_id,name,is_active) VALUES (41,1,4,'Terrace',TRUE)",
    )
    .execute(&shop.pool)
    .await
    .unwrap();
    let (_, signed_in) = shop.post(&till(), VERIFY, pin(4, 20, PIN, Some(40))).await;
    let token = signed_in["operator_token"].as_str().unwrap().to_owned();
    let at = |terminal: i64| json!({"operator_token": token, "terminal_id": terminal.to_string()});

    // Another business's register, another location's, one that does not exist.
    for terminal in [90, 50, 999] {
        assert_eq!(shop.post(&till(), REGISTER, at(terminal)).await.0, 404);
    }
    for user in [other_till(), device(8, 1, false, false, CASHIER)] {
        assert_eq!(shop.post(&user, REGISTER, at(41)).await.0, 400);
    }
    let no_pos = device(7, 1, false, false, &["pos:products:view"]);
    assert_eq!(shop.post(&no_pos, REGISTER, at(41)).await.0, 403);
    for body in [
        json!({"terminal_id": "41"}),
        json!({"operator_token": token}),
        json!({"operator_token": "made.up.token", "terminal_id": "41"}),
    ] {
        assert_eq!(shop.post(&till(), REGISTER, body).await.0, 400);
    }

    let (status, answer) = shop.post(&till(), REGISTER, at(41)).await;
    assert_eq!(status, 200);
    let moved = answer["operator_token"].as_str().unwrap().to_owned();
    let before = shop.gate.sign_in(&token, 1, 7).ok().unwrap();
    let after = shop.gate.sign_in(&moved, 1, 7).ok().unwrap();
    assert_eq!(after.terminal, Some(41));
    assert_eq!(
        onion_platform::posoperator::SignIn {
            terminal: Some(40),
            ..after
        },
        before
    );
    // One sign-in ends once, whichever of its tokens says so.
    for ended in [&moved, &token, &moved] {
        let out = json!({"operator_token": ended});
        assert_eq!(shop.post(&till(), SIGN_OUT, out).await.0, 200);
    }
    for ended in [&moved, &token] {
        let account = till();
        let change = onion_pos_orders::application::resume::Change {
            business: 1,
            user: &account,
            id: 0,
            edit: (),
            token: ended,
            gate: &shop.gate,
        };
        let repo = onion_pos_orders::infrastructure::SqlOrders(shop.pool.clone());
        assert!(matches!(
            change
                .identify_when(&repo, 4, Some(chrono::Utc::now()))
                .await,
            Err(onion_pos_orders::domain::resume::Refusal::Invalid)
        ));
        let body = json!({"operator_token": ended, "terminal_id": "41"});
        assert_eq!(shop.post(&till(), REGISTER, body).await.0, 400);
    }
    let (fresh, _) = shop.gate.issue_at(1, 4, Some(40), 20, 31, 7).unwrap();
    let body = json!({"operator_token": fresh, "terminal_id": "41"});
    assert_eq!(shop.post(&till(), REGISTER, body.clone()).await.0, 200);
    let lines: Vec<_> = shop
        .lines()
        .await
        .into_iter()
        .map(|line| (line.action, line.terminal_id, line.employee_id))
        .collect();
    assert_eq!(
        lines,
        [
            ("people.signed_in".to_owned(), Some(40), 20),
            ("people.signed_out".to_owned(), Some(41), 20)
        ]
    );
    assert!(!shop.everything_stored().await.contains(&moved));

    // The till now belongs to another location, so nobody changes register here.
    sqlx::query("UPDATE pos_member_locations SET location_id=5 WHERE user_id=7")
        .execute(&shop.pool)
        .await
        .unwrap();
    assert_eq!(shop.post(&till(), REGISTER, body).await.0, 403);
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn a_register_of_another_business_or_location_is_not_found() {
    let shop = shop().await;
    let owner = device(1, 1, true, false, &[]);
    for terminal in [90, 50, 999] {
        // Refused before the PIN is looked at: it costs no attempt.
        for tried in [PIN, WRONG] {
            let body = pin(4, 20, tried, Some(terminal));
            assert_eq!(shop.post(&till(), VERIFY, body).await.0, 404);
        }
        let reset =
            json!({"location_id": "4", "user_id": "20", "terminal_id": terminal.to_string()});
        assert_eq!(shop.post(&owner, RESET, reset).await.0, 404);
    }
    assert_eq!(shop.failures().await, 0);
    assert!(shop.lines().await.is_empty());
    assert_eq!(
        shop.post(&till(), VERIFY, pin(4, 20, PIN, None)).await.0,
        200
    );
    assert_eq!(shop.lines().await[0].terminal_id, None);

    // A check that could not be made is neither a wrong PIN nor a lockout.
    sqlx::query("ALTER TABLE pos_user_pin_attempts DROP COLUMN failures")
        .execute(&shop.pool)
        .await
        .unwrap();
    assert_eq!(
        shop.post(&till(), VERIFY, pin(4, 20, WRONG, None)).await.0,
        401
    );
    assert_eq!(shop.lines().await.len(), 1);
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn a_reset_pin_names_who_reset_it_and_whose_it_was() {
    let shop = shop().await;
    let owner = device(1, 1, true, false, &[]);
    let admin = device(2, 1, false, true, &[]);
    let body =
        |user: i64| json!({"location_id": "4", "user_id": user.to_string(), "terminal_id": "40"});
    assert_eq!(shop.post(&till(), RESET, body(20)).await.0, 403);
    assert_eq!(shop.post(&other_till(), RESET, body(20)).await.0, 403);
    assert!(shop.lines().await.is_empty());
    assert_eq!(shop.post(&owner, RESET, body(20)).await.0, 200);
    assert_eq!(shop.post(&admin, RESET, body(22)).await.0, 200);
    // There is no PIN left to reset.
    assert_eq!(shop.post(&owner, RESET, body(20)).await.0, 200);
    let reset = |by: i64, row, name: &str| Line {
        business_id: 1,
        branch_id: 4,
        terminal_id: Some(40),
        employee_id: by,
        pos_user_id: None,
        recorded_by_user_id: Some(by),
        action: "people.pin_reset".into(),
        entity_id: Some(row),
        state: json!({"person": name}).to_string().replace(':', ": "),
    };
    assert_eq!(
        shop.lines().await,
        [reset(1, 31, "Maya"), reset(2, 32, "Rami")]
    );
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn a_failed_sign_out_lookup_never_substitutes_the_device() {
    use onion_platform::posoperator::SignIns;
    let shop = shop().await;
    let (token, _) = shop.gate.issue_at(1, 4, Some(40), 20, 31, 7).unwrap();
    sqlx::query("ALTER TABLE pos_audit_log RENAME COLUMN history_key TO unavailable_key")
        .execute(&shop.pool)
        .await
        .unwrap();
    assert!(shop.gate.who(&token, 1, 7).await.is_err());
    assert_eq!(shop.gate.who("", 1, 7).await.unwrap().0.employee, 7);
    let body = json!({"operator_token": token, "terminal_id": "40"});
    assert_eq!(shop.post(&till(), REGISTER, body).await.0, 500);
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn history_failing_keeps_nobody_out_and_loses_no_attempt() {
    let shop = shop().await;
    shop.break_history().await;
    let (status, _) = shop
        .post(&till(), VERIFY, pin(4, 22, WRONG, Some(40)))
        .await;
    assert_eq!((status, shop.failures().await), (401, 1));
    let (status, signed_in) = shop.post(&till(), VERIFY, pin(4, 20, PIN, Some(40))).await;
    assert_eq!(status, 200);
    // The till has moved on already; the error makes it send this again later.
    let out = json!({"operator_token": signed_in["operator_token"]});
    assert_eq!(shop.post(&till(), SIGN_OUT, out).await.0, 500);
    // Nobody loses their PIN without a trace of who did it.
    let owner = device(1, 1, true, false, &[]);
    let reset = json!({"location_id": "4", "user_id": "20"});
    assert_eq!(shop.post(&owner, RESET, reset).await.0, 500);
    let kept: Option<String> = sqlx::query_scalar("SELECT pin_hash FROM pos_users WHERE id=31")
        .fetch_one(&shop.pool)
        .await
        .unwrap();
    assert!(kept.is_some());
}
