use super::super::void;
use super::{safe_tests::actor, safe_tests::register, *};
use onion_finance_expenses::{domain::review::Failure, infrastructure::Store};
use onion_pos_orders::application::resume::EmployeeAccess;
use onion_pos_sessions::{
    application::SessionsService, domain::CloseSessionInput, infrastructure::SqlxSessionRepository,
};
use serde_json::{json, Value};
use sqlx::{mysql::MySqlPoolOptions, MySqlPool};

const NORTH: i64 = 99_351_001;
const SOUTH: i64 = 99_351_002;
const RULE: &str = "Register undo tests";
/// These tests use the same two businesses, so they take turns.
static TURN: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn till(business: i64) -> (i64, i64) {
    (business + 10, business + 30)
}

/// The till's own account. The cashiers who sign in on it with a PIN are below.
fn device(business: i64) -> AuthUser {
    actor(business, true, false, None)
}

const RANA: i64 = 21;
const SAMI: i64 = 22;
/// Works here, without the right to use the Register.
const NADIA: i64 = 23;

struct Staff;

#[async_trait::async_trait]
impl EmployeeAccess for Staff {
    async fn load_employee(&self, business: i64, user: i64) -> Option<AuthUser> {
        let mut employee = actor(business, user != NADIA, false, None);
        employee.user_id = user;
        Some(employee)
    }
}

fn service(pool: &MySqlPool) -> Arc<Register> {
    let mut service = register(pool.clone());
    Arc::get_mut(&mut service).unwrap().gate = Arc::new(Gate::new("fixture", Arc::new(Staff)));
    service
}

async fn cleanup(pool: &MySqlPool) -> sqlx::Result<()> {
    for table in [
        "pos_audit_log",
        "pos_outbox",
        "pos_register_entry_items",
        "pos_cash_movements",
        "finance_expense_review_events",
        "finance_outbox",
        "finance_expenses",
        "business_currencies",
        "pos_session_close_counts",
        "pos_sessions",
        "pos_users",
        "pos_locations",
    ] {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "DELETE FROM {table} WHERE business_id IN (?,?)"
        )))
        .bind(NORTH)
        .bind(SOUTH)
        .execute(pool)
        .await?;
    }
    sqlx::query("DELETE FROM businesses WHERE id IN (?,?)")
        .bind(NORTH)
        .bind(SOUTH)
        .execute(pool)
        .await?;
    // By id, each rule with its conditions, as the supplier tests explain.
    let rules: Vec<i64> = sqlx::query_scalar(
        "SELECT id FROM feature_rules WHERE feature_key='app.pos.register' AND description=?",
    )
    .bind(RULE)
    .fetch_all(pool)
    .await?;
    for id in rules {
        let mut tx = pool.begin().await?;
        for table in [
            "feature_rule_conditions WHERE rule_id",
            "feature_rules WHERE id",
        ] {
            sqlx::query(sqlx::AssertSqlSafe(format!("DELETE FROM {table}=?")))
                .bind(id)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
    }
    Ok(())
}

async fn seed(pool: &MySqlPool) -> sqlx::Result<()> {
    cleanup(pool).await?;
    for b in [NORTH, SOUTH] {
        let (location, session) = till(b);
        for sql in [
            format!("INSERT INTO businesses (id,name,owner_id,currency,timezone) VALUES ({b},'Undo test {b}',{b},'USD','UTC')"),
            format!("INSERT INTO pos_locations (id,business_id,owner_id,name,currency) VALUES ({location},{b},{b},'Cafe','USD')"),
            format!("INSERT INTO pos_sessions (id,business_id,owner_id,staff_id,location_id,status) VALUES ({session},{b},{b},7,{location},'open')"),
            format!("INSERT INTO business_currencies (business_id,code,minor_units,position) VALUES ({b},'EUR',2,1)"),
            format!("INSERT INTO pos_users (id,owner_id,business_id,location_id,user_id,name) VALUES ({b}{RANA},{b},{b},{location},{RANA},'Rana'),({b}{SAMI},{b},{b},{location},{SAMI},'Sami'),({b}{NADIA},{b},{b},{location},{NADIA},'Nadia')"),
        ] {
            sqlx::query(sqlx::AssertSqlSafe(sql)).execute(pool).await?;
        }
    }
    let mut tx = pool.begin().await?;
    let rule = sqlx::query(
        "INSERT INTO feature_rules (feature_key,priority,description,variant,rollout_percentage,enabled)
         VALUES ('app.pos.register',1,?,'true',100,TRUE)",
    )
    .bind(RULE)
    .execute(&mut *tx)
    .await?
    .last_insert_id();
    sqlx::query("INSERT INTO feature_rule_conditions (rule_id,attribute,operator,value) VALUES (?,'business_id','in',?)")
        .bind(rule)
        .bind(format!("{NORTH},{SOUTH}"))
        .execute(&mut *tx)
        .await?;
    tx.commit().await
}

async fn answer(result: Result<Response, Response>) -> (u16, Value) {
    let response = result.unwrap_or_else(|refused| refused);
    let status = response.status().as_u16();
    let bytes = axum::body::to_bytes(response.into_body(), 65536)
        .await
        .unwrap();
    (status, serde_json::from_slice(&bytes).unwrap())
}

fn body(business: i64, fields: Value) -> Request {
    let (location, session) = till(business);
    let mut data = json!({"branch_id": location.to_string(), "session_id": session.to_string()});
    for (field, value) in fields.as_object().unwrap() {
        data[field] = value.clone();
    }
    Request::new(axum::body::Body::from(data.to_string()))
}

struct Till {
    pool: MySqlPool,
    service: Arc<Register>,
}

impl Till {
    fn pin(&self, business: i64, user: i64) -> Value {
        let roster = format!("{business}{user}").parse().unwrap();
        let token = self
            .service
            .gate
            .issue(business, till(business).0, user, roster, 7);
        json!(token.unwrap().0)
    }

    async fn enter(&self, business: i64, key: &str, kind: &str, more: Value) {
        let mut entry = json!({"client_entry_id": key, "type": kind, "amount": 12.5, "currency": "USD", "operator_token": self.pin(business, RANA)});
        for (field, value) in more.as_object().unwrap() {
            entry[field] = value.clone();
        }
        let request = body(business, entry);
        let (status, reply) = answer(
            create(
                State(self.service.clone()),
                Extension(device(business)),
                request,
            )
            .await,
        )
        .await;
        assert_eq!(status, 200, "{reply}");
    }

    async fn undo_as(&self, user: i64, business: i64, fields: Value) -> (u16, Value) {
        let mut undo =
            json!({"reason": "wrong_amount", "operator_token": self.pin(business, user)});
        for (field, value) in fields.as_object().unwrap() {
            undo[field] = value.clone();
        }
        let request = body(business, undo);
        answer(
            void::create(
                State(self.service.clone()),
                Extension(device(business)),
                request,
            )
            .await,
        )
        .await
    }

    async fn undo(&self, business: i64, key: &str, entry: &str) -> (u16, Value) {
        self.undo_as(
            RANA,
            business,
            json!({"void_key": key, "client_entry_id": entry}),
        )
        .await
    }

    /// Money in less money out of every place, per currency. All zero once
    /// everything recorded was undone.
    async fn places(&self, business: i64) -> Vec<(String, String, String)> {
        sqlx::query_as(
            "SELECT place,currency,CAST(SUM(amount) AS CHAR) FROM (
                SELECT to_place place,currency,amount FROM pos_cash_movements WHERE business_id=?
                UNION ALL SELECT from_place,currency,-amount FROM pos_cash_movements WHERE business_id=?) p
             GROUP BY place,currency HAVING SUM(amount)<>0 ORDER BY place,currency",
        )
        .bind(business)
        .bind(business)
        .fetch_all(&self.pool)
        .await
        .unwrap()
    }

    async fn count(&self, sql: &str) -> i64 {
        sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    async fn run(&self, sql: &str) {
        sqlx::query(sqlx::AssertSqlSafe(sql))
            .execute(&self.pool)
            .await
            .unwrap();
    }

    async fn expense(&self, key: &str) -> (String, String, Option<String>, i32) {
        sqlx::query_as(
            "SELECT e.status,e.review_status,e.review_reason,e.review_version FROM finance_expenses e
             JOIN pos_cash_movements m ON m.business_id=e.business_id AND m.id=e.source_id
             WHERE e.business_id=? AND e.source_type='pos_register_entry' AND m.client_entry_id=?",
        )
        .bind(NORTH)
        .bind(key)
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }
}

impl Till {
    async fn seeded() -> sqlx::Result<Self> {
        let pool = MySqlPoolOptions::new()
            .max_connections(6)
            .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
            .await?;
        seed(&pool).await?;
        Ok(Self {
            service: service(&pool),
            pool,
        })
    }

    /// Waits until that many connections wait for a lock on the table which
    /// `holder` has, and returns them.
    async fn blocked(&self, holder: i64, table: &str, count: usize) -> Vec<i64> {
        for _ in 0..500 {
            let waiting: Vec<i64> = sqlx::query_scalar(
                "SELECT DISTINCT CAST(waiter.PROCESSLIST_ID AS SIGNED) FROM performance_schema.data_lock_waits w
                 JOIN performance_schema.threads holder ON holder.THREAD_ID=w.BLOCKING_THREAD_ID
                 JOIN performance_schema.threads waiter ON waiter.THREAD_ID=w.REQUESTING_THREAD_ID
                 JOIN performance_schema.data_locks l ON l.ENGINE_LOCK_ID=w.REQUESTING_ENGINE_LOCK_ID
                 WHERE holder.PROCESSLIST_ID=? AND l.OBJECT_SCHEMA=DATABASE() AND l.OBJECT_NAME=?",
            )
            .bind(holder)
            .bind(table)
            .fetch_all(&self.pool)
            .await
            .unwrap();
            if waiting.len() == count {
                return waiting;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        panic!("{count} connections never waited for {table}");
    }

    /// A transaction that holds the only expense, and its connection.
    async fn hold_expense(&self) -> (sqlx::Transaction<'static, sqlx::MySql>, i64, i64) {
        let expense: i64 = self
            .count(&format!(
                "SELECT id FROM finance_expenses WHERE business_id={NORTH}"
            ))
            .await;
        let mut held = self.pool.begin().await.unwrap();
        let holder = sqlx::query_scalar(
            "SELECT CAST(CONNECTION_ID() AS SIGNED) FROM finance_expenses WHERE id=? FOR UPDATE",
        )
        .bind(expense)
        .fetch_one(&mut *held)
        .await
        .unwrap();
        (held, holder, expense)
    }

    async fn close(&self) -> i64 {
        let sessions = SessionsService::new(
            Arc::new(SqlxSessionRepository::new(self.pool.clone())),
            self.service.tenant.clone(),
        );
        let input = CloseSessionInput {
            id: till(NORTH).1,
            owner_id: NORTH,
            business_id: NORTH,
            staff_id: 7,
            closing_float: 0.0,
            ..Default::default()
        };
        let closed = sessions.close(&device(NORTH), input).await.unwrap();
        assert!(!closed.replayed);
        let usd = closed.counts.iter().find(|c| c.currency == "USD").unwrap();
        usd.expected.0
    }
}

fn code(reply: &(u16, Value)) -> (u16, &str) {
    (reply.0, reply.1["code"].as_str().unwrap_or_default())
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn a_cashier_undoes_their_own_entry_once_while_the_register_is_open() -> sqlx::Result<()> {
    let _turn = TURN.lock().await;
    let t = Till::seeded().await?;
    let none = || json!({});

    // Each kind of entry gives its money back to where it came from.
    for (key, kind, more) in [
        ("cash-in-01", "cash_in", none()),
        ("top-up-001", "cash_in", json!({"source": "safe"})),
        ("cash-out-1", "cash_out", none()),
        ("drop-00001", "drop", none()),
        ("expense-01", "expense", json!({"description": "Ice"})),
    ] {
        t.enter(NORTH, key, kind, more).await;
        assert_ne!(t.places(NORTH).await, [], "{key}");
        let (status, reply) = t.undo(NORTH, &format!("undo-{key}"), key).await;
        assert_eq!(status, 200, "{key} {reply}");
        assert_ne!(reply["duplicate"], true, "{key}");
        let row = &reply["entries"][0];
        assert_eq!(
            (&row["type"], &row["amount"], &row["reason"]),
            (&json!("void"), &json!(12.5), &json!("wrong_amount")),
            "{key}"
        );
        assert_eq!(t.places(NORTH).await, [], "{key}");
    }
    assert_eq!(
        t.expense("expense-01").await,
        (
            "rejected".into(),
            "voided".into(),
            Some("wrong_amount".into()),
            0
        )
    );

    // The same undo sent again answers the same, another one is refused.
    let (status, again) = t.undo(NORTH, "undo-drop-00001", "drop-00001").await;
    assert_eq!((status, &again["duplicate"]), (200, &json!(true)));
    assert_eq!(
        code(&t.undo(NORTH, "undo-second", "drop-00001").await),
        (409, "register_entry_undone")
    );

    // Both at once: one is recorded.
    t.enter(NORTH, "race-00001", "cash_out", none()).await;
    let (a, b) = tokio::join!(
        t.undo(NORTH, "undo-race-a", "race-00001"),
        t.undo(NORTH, "undo-race-b", "race-00001")
    );
    let mut statuses = [a.0, b.0];
    statuses.sort();
    assert_eq!(statuses, [200, 409], "{a:?} {b:?}");
    assert_eq!(t.places(NORTH).await, []);

    // The same undo sent twice at once: both hear it is done, and it is recorded once.
    t.enter(NORTH, "twice-00001", "cash_out", none()).await;
    let (a, b) = tokio::join!(
        t.undo(NORTH, "undo-twice", "twice-00001"),
        t.undo(NORTH, "undo-twice", "twice-00001")
    );
    assert_eq!([a.0, b.0], [200, 200], "{a:?} {b:?}");
    assert_eq!(t.places(NORTH).await, []);

    // Both legs of a swap go together, under one line in History.
    let swap = body(
        NORTH,
        json!({"swap_key": "swap-00001", "operator_token": t.pin(NORTH, RANA), "out_currency": "USD", "out_amount": 20, "in_currency": "EUR", "in_amount": 18}),
    );
    let (status, reply) = answer(
        super::super::swap::create(State(t.service.clone()), Extension(device(NORTH)), swap).await,
    )
    .await;
    assert_eq!(status, 200, "{reply}");
    let (status, reply) = t
        .undo_as(
            RANA,
            NORTH,
            json!({"void_key": "undo-swap-1", "swap_key": "swap-00001", "note": "Counted twice"}),
        )
        .await;
    assert_eq!(status, 200, "{reply}");
    assert_eq!(reply["entries"].as_array().unwrap().len(), 2);
    assert_eq!(t.places(NORTH).await, []);

    // Eight undos: eight lines on the line they correct, each entry marked,
    // and a fact for each of the nine rows that names the entry it undoes.
    assert_eq!(
        t.count(&format!(
            "SELECT COUNT(*) FROM pos_audit_log v JOIN pos_audit_log r ON r.id=v.corrects_id AND r.entity_id=v.entity_id
             WHERE v.business_id={NORTH} AND v.action='register.entry.voided' AND v.reason='wrong_amount'
               AND r.action IN ('register.entry.recorded','register.currency.swapped')"
        ))
        .await,
        8
    );
    assert_eq!(
        t.count(&format!(
            "SELECT COUNT(*) FROM pos_cash_movements v JOIN pos_cash_movements e ON e.id=v.void_of_id AND e.review_status='voided'
             JOIN pos_outbox o ON o.business_id=v.business_id AND o.subject_id=v.id
              AND o.payload->>'$.type'='void' AND o.payload->>'$.voids_id'=e.id AND o.payload->'$.from' IS NULL
             WHERE v.business_id={NORTH} AND v.type='void'"
        ))
        .await,
        9
    );
    cleanup(&t.pool).await
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn an_undo_is_refused_when_a_manager_has_to_correct_the_entry() -> sqlx::Result<()> {
    let _turn = TURN.lock().await;
    let pool = MySqlPoolOptions::new()
        .max_connections(4)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await?;
    seed(&pool).await?;
    let t = Till {
        service: service(&pool),
        pool,
    };
    let none = || json!({});
    for key in [
        "mine-00001",
        "other-0001",
        "goods-0001",
        "reject-001",
        "approve-01",
    ] {
        t.enter(NORTH, key, "expense", none()).await;
    }
    t.enter(NORTH, "bill-00001", "cash_out", none()).await;
    t.enter(SOUTH, "mine-00001", "cash_out", none()).await;
    let set = |key: &str, change: &str| {
        format!("UPDATE pos_cash_movements SET {change} WHERE business_id={NORTH} AND client_entry_id='{key}'")
    };
    t.run(&set("bill-00001", "type='bill_payment'")).await;
    t.run(&format!(
        "INSERT INTO pos_register_entry_items(business_id,entry_id,line_no,product_id,quantity)
         SELECT business_id,id,1,5,1 FROM pos_cash_movements WHERE business_id={NORTH} AND client_entry_id='goods-0001'"
    ))
    .await;
    for (key, status) in [("reject-001", "rejected"), ("approve-01", "approved")] {
        t.run(&format!(
            "UPDATE finance_expenses e JOIN pos_cash_movements m ON m.id=e.source_id AND m.business_id=e.business_id
             SET e.review_status='{status}' WHERE e.business_id={NORTH} AND m.client_entry_id='{key}'"
        ))
        .await;
    }
    let before = t.places(NORTH).await;
    for (entry, expected) in [
        ("goods-0001", (409, "register_entry_needs_manager")),
        ("bill-00001", (409, "register_entry_needs_manager")),
        ("reject-001", (409, "register_entry_reviewed")),
    ] {
        let reply = t.undo(NORTH, &format!("undo-{entry}"), entry).await;
        assert_eq!(code(&reply), expected, "{entry} {}", reply.1);
    }
    assert_eq!(t.undo(NORTH, "undo-nothing", "never-made").await.0, 404);
    // Someone else's entry, someone who may not use the Register, and requests
    // that name nobody, no reason or two entries.
    let undo = json!({"void_key": "undo-mine-1", "client_entry_id": "mine-00001"});
    assert_eq!(
        code(&t.undo_as(SAMI, NORTH, undo.clone()).await),
        (403, "register_entry_not_yours")
    );
    assert_eq!(t.undo_as(NADIA, NORTH, undo.clone()).await.0, 403);
    for bad in [
        json!({"operator_token": ""}),
        json!({"reason": " "}),
        json!({"swap_key": "swap-00001"}),
        json!({"client_entry_id": ""}),
        json!({"void_key": "short"}),
        json!({"occurred_at": "2999-01-01T00:00:00Z"}),
    ] {
        let mut request = undo.clone();
        for (field, value) in bad.as_object().unwrap() {
            request[field] = value.clone();
        }
        let status = t.undo_as(RANA, NORTH, request).await.0;
        assert_eq!(status, 400, "{bad}");
    }
    assert_eq!(t.places(NORTH).await, before);

    // A manager's approval does not take the undo away. An expense that has
    // not reached Finance yet is filed as undone, never as one to review.
    assert_eq!(t.undo(NORTH, "undo-approve", "approve-01").await.0, 200);
    t.run(&format!(
        "DELETE e FROM finance_expenses e JOIN pos_cash_movements m ON m.id=e.source_id AND m.business_id=e.business_id
         WHERE e.business_id={NORTH} AND m.client_entry_id='mine-00001'"
    ))
    .await;
    // The other business used the same ids. Its entry is not touched.
    assert_eq!(t.undo(NORTH, "undo-mine-1", "mine-00001").await.0, 200);
    for key in ["approve-01", "mine-00001"] {
        let (status, review, _, version) = t.expense(key).await;
        assert_eq!(
            (status.as_str(), review.as_str(), version),
            ("rejected", "voided", 0),
            "{key}"
        );
    }
    assert_eq!(
        t.count(&format!("SELECT COUNT(*) FROM pos_cash_movements WHERE business_id={SOUTH} AND review_status<>'voided'")).await,
        1
    );

    // After the close nothing changes any more, but an undo that was recorded
    // before it still answers when the till asks again.
    t.enter(NORTH, "late-00001", "cash_in", none()).await;
    let after = t.places(NORTH).await;
    t.run(&format!(
        "UPDATE pos_sessions SET status='closed' WHERE business_id={NORTH}"
    ))
    .await;
    assert_eq!(
        code(&t.undo(NORTH, "undo-late-1", "late-00001").await),
        (409, "register_closed")
    );
    let (status, reply) = t.undo(NORTH, "undo-mine-1", "mine-00001").await;
    assert_eq!((status, &reply["duplicate"]), (200, &json!(true)));
    assert_eq!(t.places(NORTH).await, after);
    cleanup(&t.pool).await
}

#[tokio::test]
#[ignore = "requires isolated migrated MySQL and performance_schema"]
async fn an_undo_is_in_the_count_of_a_close_or_refused() -> sqlx::Result<()> {
    let _turn = TURN.lock().await;
    let t = Till::seeded().await?;
    // The undo has the register when the close asks for it.
    t.enter(NORTH, "race-00001", "expense", json!({})).await;
    let (held, holder, _) = t.hold_expense().await;
    let (undone, expected, ()) = tokio::join!(
        t.undo(NORTH, "undo-race-1", "race-00001"),
        async {
            t.blocked(holder, "finance_expenses", 1).await;
            t.close().await
        },
        async {
            let undo = t.blocked(holder, "finance_expenses", 1).await[0];
            t.blocked(undo, "pos_sessions", 1).await;
            held.rollback().await.unwrap();
        }
    );
    assert_eq!((undone.0, expected), (200, 0), "{}", undone.1);

    // The close has the register when the undo asks for it.
    seed(&t.pool).await?;
    t.enter(NORTH, "race-00001", "expense", json!({})).await;
    let mut held = t.pool.begin().await?;
    let session = till(NORTH).1;
    sqlx::query("INSERT INTO pos_session_close_counts (business_id,session_id,currency,expected) VALUES (?,?,'USD',0)")
        .bind(NORTH)
        .bind(session)
        .execute(&mut *held)
        .await?;
    // Read for update, so that MySQL shows this connection as the holder.
    let holder: i64 = sqlx::query_scalar(
        "SELECT CAST(CONNECTION_ID() AS SIGNED) FROM pos_session_close_counts
         WHERE business_id=? AND session_id=? AND currency='USD' FOR UPDATE",
    )
    .bind(NORTH)
    .bind(session)
    .fetch_one(&mut *held)
    .await?;
    let (undone, expected, ()) = tokio::join!(
        async {
            t.blocked(holder, "pos_session_close_counts", 1).await;
            t.undo(NORTH, "undo-race-1", "race-00001").await
        },
        t.close(),
        async {
            let close = t.blocked(holder, "pos_session_close_counts", 1).await[0];
            t.blocked(close, "pos_sessions", 1).await;
            held.rollback().await.unwrap();
        }
    );
    assert_eq!(code(&undone), (409, "register_closed"));
    assert_eq!(expected, -12_500);
    assert_eq!(t.expense("race-00001").await.1, "pending");
    cleanup(&t.pool).await
}

#[tokio::test]
#[ignore = "requires isolated migrated MySQL and performance_schema"]
async fn an_undo_and_a_managers_rejection_never_both_count() -> sqlx::Result<()> {
    let _turn = TURN.lock().await;
    for undo_first in [true, false] {
        let t = Till::seeded().await?;
        t.enter(NORTH, "race-00001", "expense", json!({})).await;
        let before = t.places(NORTH).await;
        let (held, holder, expense) = t.hold_expense().await;
        let store = Store(t.pool.clone());
        let reject = json!({"action": "reject", "review_version": 0, "reason": "Not ours"});
        let (undone, reviewed, ()) = tokio::join!(
            async {
                if !undo_first {
                    t.blocked(holder, "finance_expenses", 1).await;
                }
                t.undo(NORTH, "undo-race-1", "race-00001").await
            },
            async {
                if undo_first {
                    t.blocked(holder, "finance_expenses", 1).await;
                }
                let body = serde_json::from_value(reject).unwrap();
                store.review(NORTH, expense, 7, "Manager", body).await
            },
            async {
                t.blocked(holder, "finance_expenses", 2).await;
                held.rollback().await.unwrap();
            }
        );
        // MySQL picks who goes first, so either may win.
        let (status, review, _, version) = t.expense("race-00001").await;
        let saved = (status.as_str(), review.as_str(), version);
        match (code(&undone), reviewed) {
            ((200, _), Err(Failure::Voided)) => {
                assert_eq!(saved, ("rejected", "voided", 0));
                assert_eq!(t.places(NORTH).await, vec![]);
            }
            ((409, "register_entry_reviewed"), Ok(())) => {
                assert_eq!(saved, ("rejected", "rejected", 1));
                assert_eq!(t.places(NORTH).await, before);
            }
            (undone, reviewed) => panic!("undo {undone:?}, review {reviewed:?}, saved {saved:?}"),
        }
        cleanup(&t.pool).await?;
    }
    Ok(())
}
