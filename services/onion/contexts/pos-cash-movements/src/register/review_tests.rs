use super::*;
use axum::body::{to_bytes, Body};
use onion_platform::authorization::{EffectiveAccess, EffectiveAppAccess, Scope, APP_POS};
use onion_pos_orders::application::resume::EmployeeAccess;
use serde_json::{json, Value};
use tower::ServiceExt;

#[path = "review_money_tests.rs"]
mod money;

const NORTH: i64 = 99_352_001;
const SOUTH: i64 = 99_352_002;
/// The account the tills are signed in with.
const DEVICE: i64 = 7;
/// The register the entries were recorded at.
const REGISTER: i64 = 40;
const CASHIER: i64 = 21;
/// Approves cash at the first location of the business, and works at both.
const MANAGER: i64 = 22;
const OWNER: i64 = 23;
/// Holds a role for the whole business. Team assigns them nowhere yet.
const ROAMING: i64 = 24;
const ADMIN: i64 = 25;

/// These tests use the same two businesses, so they take turns.
static TURN: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn here(business: i64) -> i64 {
    business + 10
}
fn there(business: i64) -> i64 {
    business + 20
}

fn person(business: i64, user: i64) -> AuthUser {
    let mut app = EffectiveAppAccess {
        app_id: APP_POS.into(),
        licensed: true,
        has_access: true,
        ..Default::default()
    };
    let mut grant = |permission: &str, locations: &[i64]| {
        app.permissions.push(permission.into());
        app.permission_scopes.insert(
            permission.into(),
            locations
                .iter()
                .map(|id| Scope {
                    scope_type: "pos_location".into(),
                    id: id.to_string(),
                })
                .collect(),
        );
    };
    grant("pos:orders:view", &[here(business), there(business)]);
    grant("pos:cash:view", &[here(business), there(business)]);
    if user == MANAGER {
        grant(APPROVE, &[here(business)]);
    }
    if user == ROAMING {
        grant(APPROVE, &[]);
    }
    AuthUser {
        user_id: user,
        business_id: business,
        effective_access: Some(EffectiveAccess {
            business_id: business,
            is_owner: user == OWNER,
            is_admin: user == ADMIN,
            apps: vec![app],
            ..Default::default()
        }),
        ..Default::default()
    }
}

struct Staff;
#[async_trait::async_trait]
impl EmployeeAccess for Staff {
    async fn load_employee(&self, business: i64, user: i64) -> Option<AuthUser> {
        Some(person(business, user))
    }
}
#[async_trait::async_trait]
impl TenantResolver for Staff {
    async fn resolve_business_id(&self, business: i64, _: i64) -> Result<i64, String> {
        Ok(business)
    }
}
#[async_trait::async_trait]
impl onion_activity::infrastructure::ActorNameReader for Staff {
    async fn business_user_name(&self, _: i64, user: i64) -> Result<String, String> {
        Ok(format!("Person {user}"))
    }
}

struct Shop {
    pool: MySqlPool,
    gate: Arc<Gate>,
    app: Router,
}

impl Shop {
    async fn open() -> Self {
        let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
            .await
            .unwrap();
        let gate = Arc::new(Gate::new("fixture", Arc::new(Staff)).with_history(pool.clone()));
        let backplane = Arc::new(onion_platform::backplane::Backplane::from_env().unwrap());
        let files = || onion_cdn::file_links::FileLinks {
            base: String::new(),
            secret: String::new(),
        };
        let app = router(Reviews {
            tenant: Arc::new(Staff),
            orders: Orders {
                repository: Arc::new(onion_pos_orders::infrastructure::SqlOrders(pool.clone())),
                backplane: backplane.clone(),
            },
            gate: gate.clone(),
            files: files(),
            pool: pool.clone(),
            expenses: Arc::new(Expenses {
                names: Arc::new(Staff),
                files: files(),
                store: onion_finance_expenses::infrastructure::Store(pool.clone()),
                tenant: Arc::new(Staff),
                backplane,
            }),
        });
        let shop = Self { pool, gate, app };
        shop.clear().await;
        for b in [NORTH, SOUTH] {
            shop.run(format!("INSERT INTO businesses (id,name,owner_id,currency,timezone) VALUES ({b},'Review test {b}',{b},'USD','UTC')")).await;
            for (location, row) in [(here(b), 1), (there(b), 2)] {
                shop.run(format!("INSERT INTO pos_locations (id,business_id,owner_id,name,currency) VALUES ({location},{b},{b},'Cafe {row}','USD')")).await;
                for user in [CASHIER, MANAGER, OWNER, ROAMING, ADMIN] {
                    let id = roster(b, location, user);
                    shop.run(format!("INSERT INTO pos_users (id,owner_id,business_id,location_id,user_id,name) VALUES ({id},{b},{b},{location},{user},'Staff {user}')")).await;
                }
                shop.assign(b, location, MANAGER).await;
            }
        }
        shop
    }

    async fn clear(&self) {
        self.run(format!("DELETE l FROM finance_journal_lines l JOIN finance_journal_entries e ON e.id=l.entry_id WHERE e.business_id IN ({NORTH},{SOUTH})")).await;
        for table in [
            "pos_audit_log",
            "pos_outbox",
            "pos_register_entry_items",
            "pos_register_entry_links",
            "pos_register_entry_reviews",
            "pos_cash_movements",
            "finance_expense_review_events",
            "finance_outbox",
            "finance_expenses",
            "finance_journal_entries",
            "finance_accounts",
            "pos_session_close_counts",
            "pos_sessions",
            "pos_users",
            "pos_member_locations",
            "pos_locations",
            "crm_customers",
        ] {
            self.run(format!(
                "DELETE FROM {table} WHERE business_id IN ({NORTH},{SOUTH})"
            ))
            .await;
        }
        self.run(format!(
            "DELETE FROM businesses WHERE id IN ({NORTH},{SOUTH})"
        ))
        .await;
    }

    /// Team assigns a person to a location.
    async fn assign(&self, business: i64, location: i64, user: i64) {
        self.run(format!("INSERT INTO pos_member_locations (business_id,user_id,location_id) VALUES ({business},{user},{location})")).await;
    }

    async fn run(&self, sql: String) -> i64 {
        sqlx::query(sqlx::AssertSqlSafe(sql))
            .execute(&self.pool)
            .await
            .unwrap()
            .last_insert_id() as i64
    }

    async fn count(&self, sql: String) -> i64 {
        sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    /// An entry of 12.5 USD from the drawer, by the cashier with their PIN.
    async fn entry(&self, business: i64, location: i64, kind: &str) -> i64 {
        let by = roster(business, location, CASHIER);
        self.run(format!("INSERT INTO pos_cash_movements (business_id,branch_id,terminal_id,session_id,employee_id,recorded_by_user_id,pos_user_id,type,amount,currency,base_amount,base_currency,from_place,to_place,description,review_status) VALUES ({business},{location},{REGISTER},1,{CASHIER},{DEVICE},{by},'{kind}',12.5,'USD',12.5,'USD','drawer','outside','Ice','pending')")).await
    }

    async fn set(&self, id: i64, change: &str) {
        self.run(format!(
            "UPDATE pos_cash_movements SET {change} WHERE id={id}"
        ))
        .await;
    }

    async fn status(&self, id: i64) -> (String, i32, Option<i64>) {
        sqlx::query_as(
            "SELECT review_status,review_version,reviewed_by FROM pos_cash_movements WHERE id=?",
        )
        .bind(id)
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }

    /// Everything about an entry that money depends on.
    async fn money(&self, id: i64) -> String {
        sqlx::query_scalar("SELECT CONCAT_WS('|',type,amount,currency,base_amount,base_currency,from_place,to_place,session_id) FROM pos_cash_movements WHERE id=?")
            .bind(id)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    async fn reviews(&self, business: i64) -> i64 {
        self.count(format!(
            "SELECT COUNT(*) FROM pos_register_entry_reviews WHERE business_id={business}"
        ))
        .await
    }

    fn token(&self, business: i64, location: i64, user: i64) -> String {
        self.gate
            .issue(
                business,
                location,
                user,
                roster(business, location, user),
                DEVICE,
            )
            .unwrap()
            .0
    }

    async fn send(
        &self,
        business: i64,
        request: axum::http::request::Builder,
        body: Body,
    ) -> (u16, Value) {
        let request = request
            .extension(person(business, DEVICE))
            .body(body)
            .unwrap();
        let response = self.app.clone().oneshot(request).await.unwrap();
        let status = response.status().as_u16();
        let bytes = to_bytes(response.into_body(), 1 << 20).await.unwrap();
        (status, serde_json::from_slice(&bytes).unwrap_or_default())
    }

    /// Both legs of a swap of 100 USD into 92 EUR, the money out first.
    async fn swap(&self, business: i64, location: i64, key: &str) -> (i64, i64) {
        let mut legs = [0; 2];
        for (leg, (kind, change)) in legs.iter_mut().zip([
            ("swap_out", "amount=100,base_amount=100,to_place='exchange'"),
            (
                "swap_in",
                "amount=92,currency='EUR',base_amount=100,from_place='exchange',to_place='drawer'",
            ),
        ]) {
            *leg = self.entry(business, location, kind).await;
            self.set(*leg, &format!("swap_key='{key}',{change}")).await;
        }
        (legs[0], legs[1])
    }

    async fn page(&self, business: i64, location: i64, user: i64, after: i64) -> (u16, Value) {
        self.typed(business, location, user, after, "").await
    }

    async fn typed(
        &self,
        business: i64,
        location: i64,
        user: i64,
        after: i64,
        types: &str,
    ) -> (u16, Value) {
        let request = Request::builder()
            .uri(format!(
                "/pos/register-review/v1/entries?location_id={location}&cursor={after}{types}"
            ))
            .header(
                onion_platform::posoperator::HEADER,
                self.token(business, location, user),
            );
        self.send(business, request, Body::empty()).await
    }

    async fn decide(
        &self,
        business: i64,
        location: i64,
        user: i64,
        entry: i64,
        more: Value,
    ) -> (u16, Value) {
        let mut body = json!({
            "location_id": location.to_string(), "entry_id": entry.to_string(),
            "review_version": 0, "operator_token": self.token(business, location, user),
        });
        for (key, value) in more.as_object().unwrap() {
            body[key] = value.clone();
        }
        let request = Request::builder()
            .method("POST")
            .uri("/pos/register-review/v1/decisions")
            .header("content-type", "application/json");
        self.send(business, request, Body::from(body.to_string()))
            .await
    }
}

fn roster(business: i64, location: i64, user: i64) -> i64 {
    location * 1000 + user + if business == NORTH { 0 } else { 500 }
}

/// An empty list is left out of the answer; a refusal has no cursor or count
/// either and must not pass for one.
fn ids(page: &Value) -> Vec<i64> {
    assert!(page["message"].is_null(), "{page}");
    page["reviews"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|row| row["entry"]["id"].as_str().unwrap().parse().unwrap())
        .collect()
}

fn code(answer: &(u16, Value)) -> (u16, &str) {
    (answer.0, answer.1["code"].as_str().unwrap_or_default())
}

fn confirm() -> Value {
    json!({"action": "confirm"})
}
fn reject(reason: &str) -> Value {
    json!({"action": "reject", "reason": reason})
}

/// One test, because each part starts from the same two businesses.
#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn a_manager_reviews_expenses_at_the_till() {
    let _turn = TURN.lock().await;
    let shop = Shop::open().await;
    let (a, b) = (here(NORTH), there(NORTH));

    // What waits: this location's expenses, oldest first.
    let first = shop.entry(NORTH, a, "expense").await;
    shop.run(format!("INSERT INTO pos_register_entry_items (business_id,entry_id,line_no,product_id,quantity) VALUES ({NORTH},{first},1,1,2)")).await;
    shop.entry(NORTH, a, "drop").await;
    let elsewhere = shop.entry(NORTH, b, "expense").await;
    let foreign = shop.entry(SOUTH, here(SOUTH), "expense").await;
    let undone = shop.entry(NORTH, a, "expense").await;
    shop.set(undone, "review_status='voided'").await;
    let mine = shop.entry(NORTH, a, "expense").await;
    let my_id = roster(NORTH, a, MANAGER);
    shop.set(mine, &format!("employee_id={MANAGER}")).await;
    // Their PIN on it is enough, whoever it was booked on.
    let my_pin = shop.entry(NORTH, a, "expense").await;
    shop.set(my_pin, &format!("pos_user_id={my_id}")).await;
    let nobody = shop.entry(NORTH, a, "expense").await;
    shop.set(nobody, &format!("employee_id={DEVICE},pos_user_id=NULL"))
        .await;
    let euros = shop.entry(NORTH, a, "expense").await;
    shop.set(euros, "currency='EUR',base_amount=NULL,base_currency=''")
        .await;
    let valued = shop.entry(NORTH, a, "expense").await;
    shop.set(
        valued,
        "currency='EUR',base_amount=13.5,exchange_rate='1.08'",
    )
    .await;
    let (status, page) = shop.page(NORTH, a, MANAGER, 0).await;
    assert_eq!(status, 200, "{page}");
    assert_eq!(ids(&page), [first, mine, my_pin, nobody, euros, valued]);
    assert_eq!(page["waiting"], 4, "their own is left out: {page}");
    assert!(page["next_cursor"].is_null(), "{page}");
    let flag = |name: &str| -> Vec<bool> {
        let rows = page["reviews"].as_array().unwrap();
        rows.iter()
            .map(|row| row[name].as_bool().unwrap_or_default())
            .collect()
    };
    assert_eq!(flag("own"), [false, true, true, false, false, false]);
    assert_eq!(
        flag("without_pin"),
        [false, false, false, true, false, false]
    );
    assert_eq!(
        flag("needs_rate"),
        [false, false, false, false, true, false]
    );
    assert_eq!(flag("has_goods"), [true, false, false, false, false, false]);
    assert_eq!(page["reviews"][0]["employee_name"], "Staff 21");

    // Who may look: the right to approve at that very location, by PIN.
    assert_eq!(shop.page(NORTH, a, CASHIER, 0).await.0, 403);
    assert_eq!(shop.page(NORTH, b, MANAGER, 0).await.0, 403);
    assert_eq!(ids(&shop.page(NORTH, b, OWNER, 0).await.1), [elsewhere]);
    let bare = Request::builder().uri(format!("/pos/register-review/v1/entries?location_id={a}"));
    assert_eq!(shop.send(NORTH, bare, Body::empty()).await.0, 400);
    // A PIN given at another business or location opens nothing here.
    for token in [
        shop.token(SOUTH, here(SOUTH), OWNER),
        shop.token(NORTH, b, OWNER),
    ] {
        let borrowed = Request::builder()
            .uri(format!("/pos/register-review/v1/entries?location_id={a}"))
            .header(onion_platform::posoperator::HEADER, token);
        assert!(matches!(
            shop.send(NORTH, borrowed, Body::empty()).await.0,
            401 | 403
        ));
    }

    // A role for every location and a PIN are not enough: Team says where they
    // work, checked each time, also for a PIN given before they were taken off.
    let refused = (403, "location_not_assigned");
    for location in [a, b] {
        assert_eq!(code(&shop.page(NORTH, location, ROAMING, 0).await), refused);
    }
    shop.assign(SOUTH, here(SOUTH), ROAMING).await;
    assert_eq!(code(&shop.page(NORTH, a, ROAMING, 0).await), refused);
    shop.assign(NORTH, a, ROAMING).await;
    assert_eq!(shop.page(NORTH, a, ROAMING, 0).await.0, 200);
    assert_eq!(code(&shop.page(NORTH, b, ROAMING, 0).await), refused);
    shop.run(format!(
        "DELETE FROM pos_member_locations WHERE business_id={NORTH} AND user_id={ROAMING}"
    ))
    .await;
    assert_eq!(code(&shop.page(NORTH, a, ROAMING, 0).await), refused);
    assert_eq!(
        code(&shop.decide(NORTH, a, ROAMING, first, confirm()).await),
        refused
    );
    assert_eq!(shop.status(first).await.0, "pending");

    // Once the manager signs out, the PIN they gave opens and decides nothing.
    let ended = shop.token(NORTH, a, MANAGER);
    let sign_in = shop.gate.sign_in(&ended, NORTH, DEVICE).ok().unwrap();
    let key = sign_in.history_key("people.signed_out", DEVICE);
    shop.run(format!("INSERT INTO pos_audit_log (business_id,branch_id,employee_id,action,entity_type,details,history_key) VALUES ({NORTH},{a},{MANAGER},'people.signed_out','person','{{}}','{key}')")).await;
    let late = json!({"action": "confirm", "operator_token": ended});
    assert_eq!(shop.decide(NORTH, a, MANAGER, first, late).await.0, 401);
    let late = Request::builder()
        .uri(format!("/pos/register-review/v1/entries?location_id={a}"))
        .header(onion_platform::posoperator::HEADER, ended);
    assert_eq!(shop.send(NORTH, late, Body::empty()).await.0, 401);
    assert_eq!(shop.status(first).await.0, "pending");

    // The same people decide, and only on what is at their location.
    assert_eq!(
        shop.decide(NORTH, a, CASHIER, first, confirm()).await.0,
        403
    );
    assert_eq!(
        shop.decide(NORTH, b, MANAGER, elsewhere, confirm()).await.0,
        403
    );
    for entry in [elsewhere, foreign, 1] {
        assert_eq!(
            shop.decide(NORTH, a, MANAGER, entry, confirm()).await.0,
            404
        );
    }
    for entry in [mine, my_pin] {
        assert_eq!(
            code(&shop.decide(NORTH, a, MANAGER, entry, confirm()).await),
            (403, "register_entry_own")
        );
    }
    for (entry, body) in [
        (first, reject(" ")),
        (first, json!({"action": "settle", "reason": "Paid back"})),
        (first, json!({"action": "confirm", "operator_token": ""})),
    ] {
        assert_eq!(shop.decide(NORTH, a, MANAGER, entry, body).await.0, 400);
    }
    assert_eq!(
        shop.count(format!("SELECT COUNT(*) FROM finance_expense_review_events WHERE business_id IN ({NORTH},{SOUTH})")).await,
        0
    );

    // Confirmed, although the till had not filed the expense in Finance yet.
    for _ in 0..2 {
        let (status, done) = shop.decide(NORTH, a, MANAGER, first, confirm()).await;
        assert_eq!(
            (status, &done["review_status"]),
            (200, &json!("approved")),
            "{done}"
        );
    }
    assert_eq!(
        shop.status(first).await,
        ("approved".into(), 1, Some(MANAGER))
    );
    assert_eq!(
        code(
            &shop
                .decide(NORTH, a, OWNER, first, reject("Not ours"))
                .await
        ),
        (409, "register_review_decided")
    );

    // Knowing the new version does not overturn it: that is Finance's to do.
    let overturn = json!({"action": "reject", "reason": "Not ours", "review_version": 1});
    assert_eq!(
        code(&shop.decide(NORTH, a, OWNER, first, overturn).await),
        (409, "register_review_decided")
    );
    assert_eq!(shop.status(first).await.0, "approved");

    // Rejected once, whatever is sent again.
    for _ in 0..2 {
        let (status, done) = shop
            .decide(NORTH, a, MANAGER, nobody, reject("No receipt"))
            .await;
        assert_eq!(
            (status, &done["review_status"]),
            (200, &json!("rejected")),
            "{done}"
        );
    }
    assert_eq!(
        shop.status(nobody).await,
        ("rejected".into(), 1, Some(MANAGER))
    );
    for (user, body) in [
        (MANAGER, reject("Another reason")),
        (OWNER, reject("No receipt")),
        (OWNER, confirm()),
    ] {
        assert_eq!(
            code(&shop.decide(NORTH, a, user, nobody, body).await),
            (409, "register_review_decided")
        );
    }
    for entry in [first, nobody] {
        for table in [
            format!("finance_expense_review_events v JOIN finance_expenses e ON e.id=v.expense_id WHERE e.business_id={NORTH} AND e.source_id={entry}"),
            format!("pos_audit_log WHERE business_id={NORTH} AND action='register.entry.reviewed' AND entity_id={entry} AND terminal_id={REGISTER}"),
        ] {
            assert_eq!(shop.count(format!("SELECT COUNT(*) FROM {table}")).await, 1, "{table}");
        }
    }

    // Money without a rate has no value to confirm, but can be rejected.
    assert_eq!(
        code(&shop.decide(NORTH, a, MANAGER, euros, confirm()).await),
        (409, "register_review_needs_rate")
    );
    assert_eq!(
        shop.decide(NORTH, a, MANAGER, euros, reject("Private"))
            .await
            .0,
        200
    );

    // Decided in Finance, or undone, before the till heard of it.
    let late = shop.entry(NORTH, a, "expense").await;
    let gone = shop.entry(NORTH, a, "expense").await;
    for (entry, state) in [(late, "approved"), (gone, "voided")] {
        shop.run(format!("INSERT INTO finance_expenses (owner_id,business_id,description,amount,currency,expense_date,status,source_type,source_id,review_status) VALUES ({NORTH},{NORTH},'Ice',12.5,'USD','2026-12-26','approved','pos_register_entry',{entry},'{state}')")).await;
    }
    assert_eq!(
        ids(&shop.page(NORTH, a, OWNER, 0).await.1),
        [mine, my_pin, valued]
    );
    assert_eq!(
        code(&shop.decide(NORTH, a, MANAGER, gone, reject("Late")).await),
        (409, "register_entry_undone")
    );
    // Undone before it reached Finance: no decision may turn it into an expense.
    for body in [confirm(), reject("Late")] {
        assert_eq!(
            code(&shop.decide(NORTH, a, MANAGER, undone, body).await),
            (409, "register_entry_undone")
        );
    }
    let filed = format!(
        "SELECT COUNT(*) FROM finance_expenses WHERE business_id={NORTH} AND source_id={undone}"
    );
    assert_eq!(shop.count(filed).await, 0);
    let unknown = shop.entry(NORTH, a, "bill_payment").await;
    assert_eq!(
        code(&shop.decide(NORTH, a, MANAGER, unknown, confirm()).await),
        (409, "register_entry_not_reviewable")
    );

    // Two managers at once: one decision counts, and the other hears of it.
    let raced = shop.entry(NORTH, a, "expense").await;
    let (one, two) = tokio::join!(
        shop.decide(NORTH, a, MANAGER, raced, reject("Mine")),
        shop.decide(NORTH, a, OWNER, raced, reject("Yours"))
    );
    let mut answers = [one.0, two.0];
    answers.sort();
    assert_eq!(answers, [200, 409], "{one:?} {two:?}");

    undos_race_decisions(&shop, a).await;
    other_entries(&shop).await;

    // Pages follow each other without a gap or a repeat.
    let mut all = Vec::new();
    for _ in 0..PAGE_AND_MORE {
        all.push(shop.entry(NORTH, b, "expense").await);
    }
    all.insert(0, elsewhere);
    let (_, page) = shop.page(NORTH, b, OWNER, 0).await;
    let next: i64 = page["next_cursor"].as_str().unwrap().parse().unwrap();
    let mut read = ids(&page);
    assert_eq!((read.len(), next), (store::PAGE, all[store::PAGE - 1]));
    assert_eq!(page["waiting"], all.len());
    let (_, page) = shop.page(NORTH, b, OWNER, next).await;
    read.extend(ids(&page));
    assert_eq!(read, all);
    assert!(page["next_cursor"].is_null());
    shop.clear().await;
}

const PAGE_AND_MORE: usize = store::PAGE + 1;

/// The cashier undoes an entry while a manager rejects it: one of them wins,
/// the other is told, and Finance and the till agree on who.
async fn undos_race_decisions(shop: &Shop, location: i64) {
    use crate::register::infrastructure::void;
    let session = location * 10;
    shop.run(format!("INSERT INTO pos_sessions (id,business_id,owner_id,staff_id,location_id,status) VALUES ({session},{NORTH},{NORTH},{DEVICE},{location},'open')")).await;
    let alone = shop.entry(NORTH, location, "expense").await;
    let started = std::time::Instant::now();
    shop.decide(NORTH, location, MANAGER, alone, reject("No receipt"))
        .await;
    let decision = started.elapsed();
    for round in 0..=12 {
        let entry = shop.entry(NORTH, location, "expense").await;
        let key = format!("race-entry-{round}");
        shop.set(
            entry,
            &format!("session_id={session},client_entry_id='{key}'"),
        )
        .await;
        let undo = void::Undo {
            business: NORTH,
            branch: location,
            session,
            device: DEVICE,
            employee: CASHIER,
            roster: Some(roster(NORTH, location, CASHIER)),
            key: format!("race-undo-{round}"),
            target: void::Target::Entry(key),
            reason: "wrong_amount".into(),
            note: None,
            occurred: None,
        };
        // The undo starts a little later each round, until the decision is
        // through: it takes longer to get to the entry than the undo does.
        let (undone, decided) = tokio::join!(
            async {
                tokio::time::sleep(decision * round / 10).await;
                void::undo(&shop.pool, &undo).await
            },
            shop.decide(NORTH, location, MANAGER, entry, reject("No receipt"))
        );
        let end = match undone {
            Ok(_) => {
                assert_eq!(
                    code(&decided),
                    (409, "register_entry_undone"),
                    "{decided:?}"
                );
                "voided"
            }
            Err(void::Refusal::Rejected) => {
                assert_eq!(decided.0, 200, "{decided:?}");
                "rejected"
            }
            Err(other) => panic!("{other:?} {decided:?}"),
        };
        assert_eq!(shop.status(entry).await.0, end);
        let finance = format!("SELECT COUNT(*) FROM finance_expenses WHERE business_id={NORTH} AND source_id={entry} AND status='rejected' AND review_status='{end}'");
        assert_eq!(shop.count(finance).await, 1, "{end}");
    }
}

const ALL: &str =
    "&types=expense,cash_in,cash_out,drop,swap_out,customer_payment,customer_deposit,delivery_on_account";

/// The entries that are not expenses: a confirm marks them and moves nothing,
/// and a rejection takes their money back.
async fn other_entries(shop: &Shop) {
    let (b, a) = (SOUTH, here(SOUTH));
    shop.run(format!(
        "DELETE FROM pos_cash_movements WHERE business_id={b}"
    ))
    .await;
    let customer = shop
        .run(format!(
            "INSERT INTO crm_customers (business_id,owner_id,first_name,last_name) VALUES ({b},{b},'Maya','Haddad')"
        ))
        .await;
    let expense = shop.entry(b, a, "expense").await;
    let cash_in = shop.entry(b, a, "cash_in").await;
    let cash_out = shop.entry(b, a, "cash_out").await;
    let drop = shop.entry(b, a, "drop").await;
    // Foreign and without a rate: only an expense waits for one.
    shop.set(drop, "currency='EUR',base_amount=NULL,base_currency=''")
        .await;
    let (out, incoming) = shop.swap(b, a, "swap-one-1").await;
    let payment = shop.entry(b, a, "customer_payment").await;
    shop.set(payment, &format!("customer_id={customer}")).await;
    let deposit = shop.entry(b, a, "customer_deposit").await;
    // Goods left on credit: no money moved, and the bill is not goods.
    let delivery = shop.entry(b, a, "delivery_on_account").await;
    shop.set(delivery, "currency='EUR',base_amount=NULL,base_currency='',payment_method='on_account',from_place='payable'").await;
    shop.run(format!("INSERT INTO pos_register_entry_links (business_id,entry_id,kind,record_id) VALUES ({b},{delivery},'finance_bill',77)")).await;
    shop.entry(b, a, "bill_payment").await;
    let old = shop.entry(b, a, "drop").await;
    shop.set(old, "review_status='none'").await;

    // A till that names no types gets expenses only, and never a type it did
    // not name or the server does not review.
    assert_eq!(ids(&shop.page(b, a, OWNER, 0).await.1), [expense]);
    for (types, shown) in [
        ("&types=", vec![expense]),
        ("&types=drop,%20cash_in", vec![cash_in, drop]),
        ("&types=bill_payment", vec![]),
        ("&types=swap_in,nonsense", vec![]),
    ] {
        let (status, page) = shop.typed(b, a, OWNER, 0, types).await;
        assert_eq!((status, ids(&page)), (200, shown.clone()), "{types}");
        // A count of zero is left out of the answer.
        let waiting = page["waiting"].as_u64().unwrap_or_default();
        assert_eq!(waiting, shown.len() as u64, "{types}");
    }
    let all = [
        expense, cash_in, cash_out, drop, out, payment, deposit, delivery,
    ];
    let (_, page) = shop.typed(b, a, OWNER, 0, ALL).await;
    assert_eq!(ids(&page), all);
    assert_eq!(page["waiting"], all.len(), "a swap counts once");
    let rows = page["reviews"].as_array().unwrap();
    let flag = |name: &str| -> Vec<bool> {
        rows.iter()
            .map(|row| row[name].as_bool().unwrap_or_default())
            .collect()
    };
    assert_eq!(
        flag("can_reject"),
        [true, true, false, true, true, false, false, false]
    );
    assert_eq!(flag("needs_rate"), [false; 8]);
    assert_eq!(flag("has_goods"), [false; 8]);
    assert_eq!(rows[7]["entry"]["bill_id"], "77");
    assert_eq!(rows[4]["swap_in"]["id"], incoming.to_string());
    assert_eq!(rows[4]["swap_in"]["currency"], "EUR");
    assert!(rows[3]["swap_in"].is_null());
    assert_eq!(rows[5]["customer_name"], "Maya Haddad");

    // What is refused, and leaves the entry waiting.
    for (entry, body, answer) in [
        (
            cash_out,
            reject("Why"),
            (409, "register_entry_confirm_only"),
        ),
        (payment, reject("Why"), (409, "register_entry_confirm_only")),
        (deposit, reject("Why"), (409, "register_entry_confirm_only")),
        (
            delivery,
            reject("Why"),
            (409, "register_entry_confirm_only"),
        ),
        (old, confirm(), (409, "register_entry_not_reviewable")),
        (old, reject("Why"), (409, "register_entry_not_reviewable")),
        (
            drop,
            json!({"action": "confirm", "review_version": 1}),
            (409, "register_review_decided"),
        ),
    ] {
        assert_eq!(code(&shop.decide(b, a, OWNER, entry, body).await), answer);
    }
    assert_eq!(shop.decide(b, a, OWNER, incoming, confirm()).await.0, 404);
    assert_eq!(shop.decide(b, a, CASHIER, drop, confirm()).await.0, 403);
    let mine = shop.entry(b, a, "drop").await;
    shop.set(mine, &format!("employee_id={MANAGER}")).await;
    assert_eq!(
        code(&shop.decide(b, a, MANAGER, mine, confirm()).await),
        (403, "register_entry_own")
    );
    assert_eq!(shop.reviews(b).await, 0);

    // Decided once, whatever is sent again.
    for (entry, body, end) in [
        (cash_in, reject("Not from us"), "rejected"),
        (cash_out, confirm(), "approved"),
        (drop, reject("Counted twice"), "rejected"),
        (out, reject("Wrong rate"), "rejected"),
        (payment, confirm(), "approved"),
        (deposit, confirm(), "approved"),
        (delivery, confirm(), "approved"),
    ] {
        let before = shop.money(entry).await;
        for _ in 0..2 {
            let (status, done) = shop.decide(b, a, MANAGER, entry, body.clone()).await;
            assert_eq!(
                (status, &done["review_status"], &done["review_version"]),
                (200, &json!(end), &json!(1)),
                "{done}"
            );
        }
        assert_eq!(shop.status(entry).await, (end.into(), 1, Some(MANAGER)));
        assert_eq!(shop.money(entry).await, before);
        // Someone else may agree with a confirmed entry, and only with that.
        let agreed = shop.decide(b, a, OWNER, entry, confirm()).await;
        assert_eq!(agreed.0, if end == "approved" { 200 } else { 409 });
        assert_eq!(
            shop.count(format!("SELECT COUNT(*) FROM pos_register_entry_reviews WHERE business_id={b} AND entry_id={entry} AND actor_id={MANAGER} AND (amount IS NULL)=(action='confirm')")).await,
            1
        );
        // One History line at the entry's register, whose states differ in the
        // decision alone.
        let (was, is, register, session, corrects, by): (String, String, Option<i64>, Option<i64>, Option<i64>, i64) = sqlx::query_as("SELECT CAST(before_state AS CHAR),CAST(after_state AS CHAR),terminal_id,session_id,corrects_id,recorded_by_user_id FROM pos_audit_log WHERE business_id=? AND action='register.entry.reviewed' AND entity_id=?")
            .bind(b).bind(entry).fetch_one(&shop.pool).await.unwrap();
        let mut was: Value = serde_json::from_str(&was).unwrap();
        let is: Value = serde_json::from_str(&is).unwrap();
        assert_eq!(
            (&was["review_status"], &is["review_status"]),
            (&json!("pending"), &json!(end))
        );
        assert_eq!(is["reviewed_by"], format!("Person {MANAGER}"));
        was["review_status"] = json!(end);
        was["reviewed_by"] = is["reviewed_by"].clone();
        assert_eq!(was, is);
        assert_eq!(
            (register, session, corrects, by),
            (Some(REGISTER), Some(1), None, DEVICE)
        );
    }
    assert_eq!(
        shop.status(incoming).await,
        ("rejected".into(), 1, Some(MANAGER)),
        "both legs are decided together"
    );
    for body in [reject("Another reason"), confirm()] {
        assert_eq!(
            code(&shop.decide(b, a, MANAGER, drop, body).await),
            (409, "register_review_decided")
        );
    }
    // Only the rejected ones went back, a swap by both its legs, each with a
    // fact for the journal. Finance's own records stay out of it.
    let back: Vec<i64> = sqlx::query_scalar(
        "SELECT void_of_id FROM pos_cash_movements WHERE business_id=? AND type='void' ORDER BY void_of_id",
    )
    .bind(b)
    .fetch_all(&shop.pool)
    .await
    .unwrap();
    assert_eq!(back, [cash_in, drop, out, incoming]);
    for (table, facts) in [
        ("pos_outbox", 4),
        ("finance_outbox", 0),
        ("finance_expenses", 0),
    ] {
        let sql = format!("SELECT COUNT(*) FROM {table} WHERE business_id={b}");
        assert_eq!(shop.count(sql).await, facts, "{table}");
    }

    // The line of the entry, or of the swap, is the one the decision corrects.
    let (other, _) = shop.swap(b, a, "swap-two-2").await;
    let line = shop.run(format!("INSERT INTO pos_audit_log (business_id,branch_id,employee_id,action,entity_type,entity_id,details,history_key) VALUES ({b},{a},{CASHIER},'register.currency.swapped','register_entry',{other},'{{}}','register.currency.swapped:{other}')")).await;
    shop.decide(b, a, OWNER, other, confirm()).await;
    let corrects = format!("SELECT corrects_id FROM pos_audit_log WHERE business_id={b} AND action='register.entry.reviewed' AND entity_id={other}");
    assert_eq!(shop.count(corrects).await, line);

    // The answer was lost and the cashier undid the entry since: the same
    // decision is still answered, and a new one is not taken.
    shop.set(cash_out, "review_status='voided'").await;
    let (status, again) = shop.decide(b, a, MANAGER, cash_out, confirm()).await;
    assert_eq!((status, &again["review_status"]), (200, &json!("voided")));
    assert_eq!(
        code(&shop.decide(b, a, OWNER, cash_out, confirm()).await),
        (409, "register_entry_undone")
    );
    let undone = shop.entry(b, a, "drop").await;
    shop.set(undone, "review_status='voided'").await;
    assert_eq!(
        code(&shop.decide(b, a, OWNER, undone, confirm()).await),
        (409, "register_entry_undone")
    );

    // Two managers at once: one decision, one row, one line.
    for round in 0..5 {
        let (raced, _) = shop.swap(b, a, &format!("swap-raced-{round}")).await;
        let (one, two) = tokio::join!(
            shop.decide(b, a, MANAGER, raced, reject("Mine")),
            shop.decide(b, a, OWNER, raced, reject("Yours"))
        );
        let mut answers = [one.0, two.0];
        answers.sort();
        assert_eq!(answers, [200, 409], "{one:?} {two:?}");
        for table in [
            format!("pos_register_entry_reviews WHERE business_id={b} AND entry_id={raced}"),
            format!("pos_audit_log WHERE business_id={b} AND action='register.entry.reviewed' AND entity_id={raced}"),
        ] {
            assert_eq!(shop.count(format!("SELECT COUNT(*) FROM {table}")).await, 1, "{table}");
        }
    }
    undos_race_marks(shop, b, a).await;

    // A swap at the end of a page brings its other leg and is not cut in two.
    shop.run(format!(
        "DELETE FROM pos_cash_movements WHERE business_id={b}"
    ))
    .await;
    let mut all = Vec::new();
    for _ in 1..store::PAGE {
        all.push(shop.entry(b, a, "drop").await);
    }
    let (last, other_leg) = shop.swap(b, a, "swap-page-1").await;
    let after = shop.entry(b, a, "drop").await;
    all.push(last);
    let (_, page) = shop.typed(b, a, OWNER, 0, ALL).await;
    assert_eq!(ids(&page), all);
    assert_eq!(page["next_cursor"], last.to_string());
    let end = &page["reviews"][store::PAGE - 1];
    assert_eq!(end["swap_in"]["id"], other_leg.to_string());
    assert_eq!(ids(&shop.typed(b, a, OWNER, last, ALL).await.1), [after]);
}

/// The cashier undoes an entry or a swap while a manager rejects it: one of them
/// wins, the other is told, and the money goes back once.
async fn undos_race_marks(shop: &Shop, business: i64, location: i64) {
    use crate::register::infrastructure::void;
    let session = location * 10;
    shop.run(format!("INSERT INTO pos_sessions (id,business_id,owner_id,staff_id,location_id,status) VALUES ({session},{business},{business},{DEVICE},{location},'open')")).await;
    let alone = shop.entry(business, location, "cash_in").await;
    let started = std::time::Instant::now();
    shop.decide(business, location, MANAGER, alone, reject("Mine"))
        .await;
    let decision = started.elapsed();
    let mut first = 0;
    for round in 0..=20 {
        let key = format!("race-mark-{round}");
        let (entry, target) = if round % 2 == 0 {
            let entry = shop.entry(business, location, "cash_in").await;
            shop.set(
                entry,
                &format!("session_id={session},client_entry_id='{key}'"),
            )
            .await;
            (entry, void::Target::Entry(key.clone()))
        } else {
            let (out, incoming) = shop.swap(business, location, &key).await;
            for leg in [out, incoming] {
                shop.set(leg, &format!("session_id={session}")).await;
            }
            (out, void::Target::Swap(key.clone()))
        };
        let undo = void::Undo {
            business,
            branch: location,
            session,
            device: DEVICE,
            employee: CASHIER,
            roster: Some(roster(business, location, CASHIER)),
            key: format!("race-undo-mark-{round}"),
            target,
            reason: "wrong_amount".into(),
            note: None,
            occurred: None,
        };
        let (undone, decided) = tokio::join!(
            async {
                tokio::time::sleep(decision * round / 16).await;
                void::undo(&shop.pool, &undo).await
            },
            shop.decide(business, location, MANAGER, entry, reject("Mine"))
        );
        let rejected = decided.0 == 200;
        if rejected {
            first += 1;
            assert!(
                matches!(undone, Err(void::Refusal::Rejected)),
                "{undone:?} {decided:?}"
            );
        } else {
            assert!(undone.is_ok(), "{undone:?} {decided:?}");
            assert_eq!(
                code(&decided),
                (409, "register_entry_undone"),
                "{decided:?}"
            );
        }
        let (end, by) = if rejected {
            ("rejected", MANAGER)
        } else {
            ("voided", CASHIER)
        };
        assert_eq!(shop.status(entry).await.0, end);
        let kept = shop.count(format!("SELECT COUNT(*) FROM pos_register_entry_reviews WHERE business_id={business} AND entry_id={entry}")).await;
        assert_eq!(kept, i64::from(rejected));
        let back = shop.count(format!("SELECT COUNT(*) FROM pos_cash_movements v JOIN pos_cash_movements m ON m.id=v.void_of_id WHERE v.business_id={business} AND v.employee_id={by} AND (m.id={entry} OR m.swap_key='{key}')")).await;
        assert_eq!(back, if round % 2 == 0 { 1 } else { 2 });
    }
    println!("decisions that came before the undo: {first} of 21");
    // Whatever a rejection moved, the entry can no longer be undone.
    let payout = shop.entry(business, location, "cash_out").await;
    shop.set(
        payout,
        &format!("session_id={session},client_entry_id='rejected-payout',review_status='rejected'"),
    )
    .await;
    let undo = void::Undo {
        business,
        branch: location,
        session,
        device: DEVICE,
        employee: CASHIER,
        roster: Some(roster(business, location, CASHIER)),
        key: "undo-rejected-payout".into(),
        target: void::Target::Entry("rejected-payout".into()),
        reason: "wrong_amount".into(),
        note: None,
        occurred: None,
    };
    assert!(matches!(
        void::undo(&shop.pool, &undo).await,
        Err(void::Refusal::Rejected)
    ));
}
