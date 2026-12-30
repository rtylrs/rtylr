use super::*;
use axum::body::{to_bytes, Body};
use onion_platform::{
    authorization::{EffectiveAccess, EffectiveAppAccess},
    backplane::Backplane,
    tenant::TenantResolver,
};
use serde_json::{json, Value};
use sqlx::MySqlPool;

struct Tenant;
#[async_trait::async_trait]
impl TenantResolver for Tenant {
    async fn resolve_business_id(&self, business_id: i64, _: i64) -> Result<i64, String> {
        Ok(business_id)
    }
}
struct Names;
#[async_trait::async_trait]
impl onion_activity::infrastructure::ActorNameReader for Names {
    async fn business_user_name(&self, _: i64, _: i64) -> Result<String, String> {
        Ok("Nadia".into())
    }
}

const APPROVE: &str = "finance:expenses:approve";
const REVIEWER: i64 = 9;

fn member(business_id: i64, is_owner: bool, is_admin: bool, permissions: &[String]) -> AuthUser {
    AuthUser {
        user_id: REVIEWER,
        business_id,
        effective_access: Some(EffectiveAccess {
            business_id,
            is_owner,
            is_admin,
            apps: vec![EffectiveAppAccess {
                app_id: APP_FINANCE.into(),
                licensed: true,
                has_access: true,
                permissions: permissions.to_vec(),
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    }
}
fn manager(business_id: i64) -> AuthUser {
    member(business_id, false, false, &[APPROVE.into()])
}

struct Shop {
    pool: MySqlPool,
    service: Arc<Expenses>,
}
impl Shop {
    async fn open(businesses: &[i64]) -> Self {
        let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
            .await
            .unwrap();
        let shop = Self {
            service: Arc::new(Expenses {
                names: Arc::new(Names),
                files: onion_cdn::file_links::FileLinks {
                    base: String::new(),
                    secret: String::new(),
                },
                store: crate::infrastructure::Store(pool.clone()),
                tenant: Arc::new(Tenant),
                backplane: Arc::new(Backplane::from_env().unwrap()),
            }),
            pool,
        };
        shop.clear(businesses).await;
        for b in businesses {
            sqlx::query(
                "INSERT INTO businesses(id,owner_id,name,currency) VALUES(?,?,CONCAT('Review shop ',id),'USD')",
            )
            .bind(b)
            .bind(b)
            .execute(&shop.pool)
            .await
            .unwrap();
        }
        shop
    }
    async fn clear(&self, businesses: &[i64]) {
        for b in businesses {
            for table in [
                "finance_expenses",
                "finance_expense_review_events",
                "finance_accounts",
                "finance_outbox",
                "pos_cash_movements",
                "pos_audit_log",
            ] {
                sqlx::query(sqlx::AssertSqlSafe(format!(
                    "DELETE FROM {table} WHERE business_id=?"
                )))
                .bind(b)
                .execute(&self.pool)
                .await
                .unwrap();
            }
            sqlx::query("DELETE FROM businesses WHERE id=?")
                .bind(b)
                .execute(&self.pool)
                .await
                .unwrap();
        }
    }
    /// A till expense and its Register entry, both under the same id. Other tests save expenses
    /// under automatic ids at the same time, and the next one is always above the highest id so
    /// far. So a test adds its highest id first: the ones below it are never given out.
    async fn expense(&self, b: i64, id: i64, paid: &str, currency: &str, value: Option<&str>) {
        sqlx::query("INSERT INTO pos_cash_movements(id,business_id,branch_id,terminal_id,session_id,employee_id,type,amount,currency,base_currency,review_status) VALUES(?,?,8,40,1,1,'expense',?,?,'USD','pending')")
            .bind(id).bind(b).bind(paid).bind(currency).execute(&self.pool).await.unwrap();
        let foreign = currency != "USD";
        sqlx::query("INSERT INTO finance_expenses(id,owner_id,business_id,description,amount,currency,expense_date,status,source_type,source_id,review_status,original_amount,original_currency)
            VALUES(?,?,?,'Ice',?,?,'2026-12-20',?,'pos_register_entry',?,'pending',?,?)")
            .bind(id).bind(b).bind(b)
            .bind(value.unwrap_or(paid))
            .bind(if value.is_some() { "USD" } else { currency })
            .bind(if foreign && value.is_none() { "pending" } else { "approved" })
            .bind(id)
            .bind(foreign.then_some(paid))
            .bind(foreign.then_some(currency))
            .execute(&self.pool).await.unwrap();
    }
    async fn account(&self, b: i64, code: &str, kind: &str, currency: &str, active: bool) -> i64 {
        sqlx::query("INSERT INTO finance_accounts(owner_id,business_id,name,code,type,currency,is_active) VALUES(?,?,?,?,?,?,?)")
            .bind(b).bind(b).bind(code).bind(code).bind(kind).bind(currency).bind(active)
            .execute(&self.pool).await.unwrap().last_insert_id() as i64
    }
    async fn send(&self, user: AuthUser, id: i64, body: Value) -> (u16, String) {
        let request = Request::builder()
            .method("PATCH")
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap();
        let (Ok(response) | Err(response)) = review::submit(
            State(self.service.clone()),
            Extension(user),
            Path(id.to_string()),
            request,
        )
        .await;
        let status = response.status().as_u16();
        let body = to_bytes(response.into_body(), 1 << 20).await.unwrap();
        let body: Value = serde_json::from_slice(&body).unwrap_or_default();
        (status, body["code"].as_str().unwrap_or_default().to_owned())
    }
    async fn act(&self, b: i64, id: i64, version: i32, action: &str) -> (u16, String) {
        self.send(
            manager(b),
            id,
            json!({"action":action,"review_version":version,"reason":format!("Why {action}")}),
        )
        .await
    }
    /// status, review_status, review_version, reason and value of an expense.
    async fn state(&self, id: i64) -> (String, String, i32, Option<String>, String) {
        sqlx::query_as("SELECT status,review_status,review_version,review_reason,CONCAT(CAST(amount AS CHAR),' ',currency) FROM finance_expenses WHERE id=?")
            .bind(id).fetch_one(&self.pool).await.unwrap()
    }
    async fn count(&self, table: &str, b: i64) -> i64 {
        sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT COUNT(*) FROM {table} WHERE business_id=?"
        )))
        .bind(b)
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }
}
fn ok() -> (u16, String) {
    (200, String::new())
}
fn refused(status: u16, code: &str) -> (u16, String) {
    (status, code.into())
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn only_an_approver_of_the_business_rejects_settles_and_writes_off() {
    let (a, b) = (9_615_001_i64, 9_615_002_i64);
    let shop = Shop::open(&[a, b]).await;
    let grants: Vec<String> = sqlx::query_scalar(
        "SELECT p.permission_key FROM authorization_role_permissions p JOIN authorization_roles r ON r.id=p.role_id
         WHERE r.business_id=0 AND r.is_system=TRUE AND r.role_key='finance.manager'",
    )
    .fetch_all(&shop.pool)
    .await
    .unwrap();
    let allowed = [
        ("owner", member(a, true, false, &[])),
        ("admin", member(a, false, true, &[])),
        ("member with the role", member(a, false, false, &grants)),
    ];
    let denied = [
        ("member without the role", member(a, false, false, &[]), 403),
        (
            "member who only records expenses",
            member(
                a,
                false,
                false,
                &[
                    "finance:expenses:view".into(),
                    "finance:expenses:create".into(),
                ],
            ),
            403,
        ),
        ("manager of another business", manager(b), 404),
    ];
    let mut id = a * 100 + 99;
    for (who, user) in allowed {
        for end in ["settle", "write_off"] {
            id -= 1;
            shop.expense(a, id, "40.00", "USD", None).await;
            for (version, action) in [(0, "reject"), (1, end)] {
                let body = json!({"action":action,"review_version":version,"reason":"Not ours"});
                for (other, user, code) in &denied {
                    let answer = shop.send(user.clone(), id, body.clone()).await;
                    assert_eq!(answer.0, *code, "{other} on {action}");
                }
                assert_eq!(shop.state(id).await.2, version);
                assert_eq!(
                    shop.send(user.clone(), id, body).await,
                    ok(),
                    "{who} {action}"
                );
            }
        }
    }
    assert_eq!(shop.count("finance_outbox", b).await, 0);
    assert_eq!(shop.count("finance_expense_review_events", b).await, 0);
    shop.clear(&[a, b]).await;
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn a_rejected_expense_ends_once_settled_or_written_off() {
    let (a, b) = (9_615_003_i64, 9_615_004_i64);
    let shop = Shop::open(&[a, b]).await;
    let (settled, written_off, voided) = (a * 100 + 1, a * 100 + 2, a * 100 + 3);
    for id in [voided, written_off, settled] {
        shop.expense(a, id, "40.00", "USD", None).await;
    }
    let foreign = b * 100 + 1;
    shop.expense(b, foreign, "40.00", "USD", None).await;

    // From pending, or from approved, with a reason and the version on screen.
    for action in ["settle", "write_off"] {
        assert_eq!(
            shop.act(a, settled, 0, action).await,
            refused(409, "register_expense_not_rejected")
        );
    }
    let silent = json!({"action":"reject","review_version":0,"reason":" "});
    assert_eq!(shop.send(manager(a), settled, silent).await.0, 400);
    assert_eq!(shop.act(a, written_off, 0, "confirm").await, ok());
    assert_eq!(
        shop.act(a, written_off, 0, "reject").await,
        refused(409, "expense_review_stale")
    );
    assert_eq!(shop.act(a, settled, 0, "reject").await, ok());
    assert_eq!(shop.act(a, written_off, 1, "reject").await, ok());
    assert_eq!(
        shop.state(settled).await,
        (
            "rejected".into(),
            "rejected".into(),
            1,
            Some("Why reject".into()),
            "40.000 USD".into()
        )
    );

    // Rejected: nothing but settle or write off, on the version on screen.
    let fix = json!({"action":"correct","review_version":1,"description":"Ice","reason":"Why"});
    assert_eq!(
        shop.send(manager(a), settled, fix).await,
        refused(409, "register_expense_rejected")
    );
    for action in ["confirm", "reject"] {
        assert_eq!(
            shop.act(a, settled, 1, action).await,
            refused(409, "register_expense_rejected")
        );
    }
    assert_eq!(
        shop.act(a, settled, 0, "settle").await,
        refused(409, "expense_review_stale")
    );

    // One answer wins when two managers send theirs at the same time.
    let (x, y) = tokio::join!(
        shop.act(a, settled, 1, "settle"),
        shop.act(a, settled, 1, "settle")
    );
    let mut answers = [x, y];
    answers.sort();
    assert_eq!(answers, [ok(), refused(409, "register_expense_settled")]);
    assert_eq!(shop.act(a, written_off, 2, "write_off").await, ok());

    // Finished: every action is refused, whatever version it names.
    for (id, last, code) in [
        (settled, 2, "register_expense_settled"),
        (written_off, 3, "register_expense_written_off"),
    ] {
        for version in [last - 1, last] {
            for action in ["confirm", "reject", "settle", "write_off"] {
                assert_eq!(
                    shop.act(a, id, version, action).await,
                    refused(409, code),
                    "{action} v{version}"
                );
            }
        }
    }
    assert_eq!(
        shop.state(settled).await,
        (
            "rejected".into(),
            "settled".into(),
            2,
            Some("Why settle".into()),
            "40.000 USD".into()
        )
    );
    // A loss still counts as a cost, so reports go on reading it as approved.
    assert_eq!(
        shop.state(written_off).await,
        (
            "approved".into(),
            "written_off".into(),
            3,
            Some("Why write_off".into()),
            "40.000 USD".into()
        )
    );

    // The cashier undid the entry at the till: its review is over too.
    sqlx::query("UPDATE finance_expenses SET status='rejected',review_status='voided' WHERE id=?")
        .bind(voided)
        .execute(&shop.pool)
        .await
        .unwrap();
    for action in ["confirm", "reject", "settle", "write_off"] {
        assert_eq!(
            shop.act(a, voided, 0, action).await,
            refused(409, "register_expense_voided")
        );
    }

    let actions: Vec<(i64, i32, String, String, String, i64)> = sqlx::query_as(
        "SELECT expense_id,review_version,action,CAST(amount AS CHAR),currency,actor_id
         FROM finance_expense_review_events WHERE business_id=? ORDER BY expense_id,review_version",
    )
    .bind(a)
    .fetch_all(&shop.pool)
    .await
    .unwrap();
    let row = |id: i64, version: i32, action: &str| {
        (
            id,
            version,
            action.into(),
            "40.000".into(),
            "USD".into(),
            REVIEWER,
        )
    };
    assert_eq!(
        actions,
        [
            row(settled, 1, "reject"),
            row(settled, 2, "settle"),
            row(written_off, 1, "confirm"),
            row(written_off, 2, "reject"),
            row(written_off, 3, "write_off"),
        ]
    );
    assert_eq!(shop.state(foreign).await.2, 0);
    assert_eq!(shop.count("finance_outbox", b).await, 0);
    shop.clear(&[a, b]).await;
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn settle_takes_only_an_active_asset_account_in_the_currency_paid() {
    let (a, b) = (9_615_005_i64, 9_615_006_i64);
    let shop = Shop::open(&[a, b]).await;
    let (lira, dinar) = (a * 100 + 1, a * 100 + 2);
    shop.expense(a, dinar, "4.125", "KWD", Some("13.42")).await;
    shop.expense(a, lira, "1000000.00", "LBP", Some("11.17"))
        .await;
    let refusals = [
        (
            "another business's",
            shop.account(b, "1000", "asset", "LBP", true).await,
        ),
        (
            "another currency's",
            shop.account(a, "1000", "asset", "USD", true).await,
        ),
        (
            "a liability",
            shop.account(a, "2000", "liability", "LBP", true).await,
        ),
        (
            "an expense",
            shop.account(a, "6000", "expense", "LBP", true).await,
        ),
        (
            "an inactive",
            shop.account(a, "1020", "asset", "LBP", false).await,
        ),
        (
            "the amounts to recover",
            shop.account(a, "1210", "asset", "LBP", true).await,
        ),
        (
            "a drawer's",
            shop.account(a, "1050-8", "asset", "LBP", true).await,
        ),
        (
            "a safe's",
            shop.account(a, "1060-8", "asset", "LBP", true).await,
        ),
        ("a missing", i64::MAX),
        ("a negative", -1),
    ];
    let bank = shop.account(a, "1010", "asset", "LBP", true).await;
    assert_eq!(shop.act(a, lira, 0, "reject").await, ok());
    let settle = |account: i64| json!({"action":"settle","review_version":1,"reason":"Refunded","account_id":account.to_string()});
    for (which, account) in refusals {
        assert_eq!(
            shop.send(manager(a), lira, settle(account)).await,
            refused(400, "settle_account_invalid"),
            "{which} account"
        );
    }
    assert_eq!(shop.state(lira).await.1, "rejected");
    assert_eq!(shop.send(manager(a), lira, settle(bank)).await, ok());
    // Named by none, the money came back to Cash.
    assert_eq!(shop.act(a, dinar, 0, "reject").await, ok());
    assert_eq!(shop.act(a, dinar, 1, "settle").await, ok());
    let settled: Vec<(i64, String, String, Option<i64>)> = sqlx::query_as(
        "SELECT expense_id,CAST(amount AS CHAR),currency,account_id FROM finance_expense_review_events
         WHERE business_id=? AND action='settle' ORDER BY expense_id",
    )
    .bind(a)
    .fetch_all(&shop.pool)
    .await
    .unwrap();
    assert_eq!(
        settled,
        [
            (lira, "1000000.000".into(), "LBP".into(), Some(bank)),
            (dinar, "4.125".into(), "KWD".into(), None),
        ]
    );
    shop.clear(&[a, b]).await;
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn an_expense_with_no_value_is_valued_when_it_is_written_off() {
    let a = 9_615_007_i64;
    let shop = Shop::open(&[a]).await;
    let (lira, dollars) = (a * 100 + 1, a * 100 + 2);
    shop.expense(a, dollars, "40.00", "USD", None).await;
    shop.expense(a, lira, "1000000.00", "LBP", None).await;
    let write_off = |rate: Option<&str>| json!({"action":"write_off","review_version":1,"reason":"Gone","exchange_rate":rate});
    for id in [lira, dollars] {
        assert_eq!(shop.act(a, id, 0, "reject").await, ok());
    }
    assert_eq!(
        shop.send(manager(a), lira, write_off(None)).await,
        refused(409, "expense_not_valued")
    );
    assert_eq!(
        shop.send(manager(a), lira, write_off(Some("0"))).await,
        refused(400, "invalid_exchange_rate")
    );
    assert_eq!(
        shop.send(manager(a), dollars, write_off(Some("89500")))
            .await,
        refused(409, "exchange_rate_not_needed")
    );
    assert_eq!(
        shop.send(manager(a), lira, write_off(Some("89500"))).await,
        ok()
    );
    let (status, review, _, _, value) = shop.state(lira).await;
    assert_eq!(
        (status.as_str(), review.as_str(), value.as_str()),
        ("approved", "written_off", "11.170 USD")
    );
    shop.clear(&[a]).await;
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn every_action_reaches_the_till_entry_and_its_history_once() {
    let (a, b) = (9_615_008_i64, 9_615_009_i64);
    let shop = Shop::open(&[a, b]).await;
    let (settled, written_off, other) = (a * 100 + 1, a * 100 + 2, b * 100 + 1);
    for id in [written_off, settled] {
        shop.expense(a, id, "4.125", "KWD", Some("13.42")).await;
    }
    shop.expense(b, other, "4.125", "KWD", Some("13.42")).await;
    for (id, version, action) in [
        (settled, 0, "reject"),
        (settled, 1, "settle"),
        (written_off, 0, "confirm"),
        (written_off, 1, "reject"),
        (written_off, 2, "write_off"),
    ] {
        assert_eq!(shop.act(a, id, version, action).await, ok());
    }
    // Reading the expense again delivers nothing twice.
    for id in [settled, written_off] {
        shop.service.read(a, id, true).await.unwrap();
    }
    let mirror: Vec<(i64, String, i32, Option<i64>, String)> = sqlx::query_as(
        "SELECT id,review_status,review_version,reviewed_by,CAST(amount AS CHAR) FROM pos_cash_movements WHERE business_id=? ORDER BY id",
    )
    .bind(a)
    .fetch_all(&shop.pool)
    .await
    .unwrap();
    assert_eq!(
        mirror,
        [
            (settled, "settled".into(), 2, Some(REVIEWER), "4.125".into()),
            (
                written_off,
                "written_off".into(),
                3,
                Some(REVIEWER),
                "4.125".into()
            ),
        ]
    );
    let history: Vec<(i64, String, i64, String, String, String, String)> = sqlx::query_as(
        "SELECT entity_id,action,employee_id,reason,
                CAST(JSON_UNQUOTE(JSON_EXTRACT(before_state,'$.review_status')) AS CHAR),
                CAST(JSON_UNQUOTE(JSON_EXTRACT(after_state,'$.review_status')) AS CHAR),
                CAST(JSON_UNQUOTE(JSON_EXTRACT(after_state,'$.reviewed_by')) AS CHAR)
         FROM pos_audit_log WHERE business_id=? ORDER BY entity_id,id",
    )
    .bind(a)
    .fetch_all(&shop.pool)
    .await
    .unwrap();
    let line = |id: i64, reason: &str, before: &str, after: &str| {
        (
            id,
            "register.entry.reviewed".to_string(),
            REVIEWER,
            reason.to_string(),
            before.to_string(),
            after.to_string(),
            "Nadia".to_string(),
        )
    };
    assert_eq!(
        history,
        [
            line(settled, "Why reject", "pending", "rejected"),
            line(settled, "Why settle", "rejected", "settled"),
            line(written_off, "", "pending", "approved"),
            line(written_off, "Why reject", "approved", "rejected"),
            line(written_off, "Why write_off", "rejected", "written_off"),
        ]
    );
    // Every line names the register of its entry, so that register's History has it.
    let registers: Vec<Option<i64>> =
        sqlx::query_scalar("SELECT DISTINCT terminal_id FROM pos_audit_log WHERE business_id=?")
            .bind(a)
            .fetch_all(&shop.pool)
            .await
            .unwrap();
    assert_eq!(registers, [Some(40)]);
    // Every line says in both states that the entry has no PIN, so it is no edit.
    let marked: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM pos_audit_log WHERE business_id=?
            AND before_state->>'$.without_pin'='true' AND after_state->>'$.without_pin'='true'",
    )
    .bind(a)
    .fetch_one(&shop.pool)
    .await
    .unwrap();
    assert_eq!(marked, 5);
    let untouched: (String, i32) =
        sqlx::query_as("SELECT review_status,review_version FROM pos_cash_movements WHERE id=?")
            .bind(other)
            .fetch_one(&shop.pool)
            .await
            .unwrap();
    assert_eq!(untouched, ("pending".into(), 0));
    assert_eq!(shop.count("pos_audit_log", b).await, 0);
    shop.clear(&[a, b]).await;
}
