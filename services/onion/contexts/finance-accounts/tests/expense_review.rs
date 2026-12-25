use chrono::{NaiveDate, NaiveDateTime};
use onion_finance_accounts::infrastructure::{
    expense_review::{replay_held_expense_reviews, ExpenseReviewSubscriber},
    register::{replay_held_register_facts, RegisterEntrySubscriber},
};
use onion_finance_expenses::{
    domain::review::normalize,
    infrastructure::{register::ExpensesSubscriber, Store as Expenses},
};
use onion_finance_reports::{domain::Range, infrastructure::Store as Reports};
use onion_platform::{
    backplane::Backplane,
    eventbus::{Event, EventSubscriber, Publisher},
};
use serde_json::json;
use sqlx::MySqlPool;
use std::sync::Arc;
use voxie_contracts::contracts::finance::expenses::v1::types::ReviewRegisterExpenseBody;

/// The replay reads every business, so these tests take turns.
static SERIAL: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

type Line = (String, String, String, String);
const PAID_ON: &str = "2026-12-20";
const REVIEWER: i64 = 9;

struct Till {
    pool: MySqlPool,
    businesses: Vec<i64>,
}
impl Till {
    async fn open(businesses: &[i64]) -> Self {
        let till = Self {
            pool: MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
                .await
                .unwrap(),
            businesses: businesses.to_vec(),
        };
        till.clean().await;
        for b in businesses {
            till.run(&format!(
                "INSERT INTO businesses(id,owner_id,name,currency) VALUES({b},{b},'Review till {b}','USD')"
            ))
            .await;
        }
        till
    }
    fn ids(&self) -> String {
        let ids: Vec<_> = self.businesses.iter().map(i64::to_string).collect();
        ids.join(",")
    }
    async fn run(&self, sql: &str) {
        sqlx::query(sqlx::AssertSqlSafe(sql))
            .execute(&self.pool)
            .await
            .unwrap();
    }
    async fn clean(&self) {
        let ids = self.ids();
        self.run(&format!("DELETE l FROM finance_journal_lines l JOIN finance_journal_entries e ON e.id=l.entry_id WHERE e.business_id IN ({ids})")).await;
        for table in [
            "finance_journal_entries",
            "finance_accounts",
            "finance_expenses",
            "finance_expense_review_events",
            "finance_outbox",
            "pos_outbox",
            "platform_events",
            "pos_cash_movements",
            "pos_audit_log",
        ] {
            self.run(&format!("DELETE FROM {table} WHERE business_id IN ({ids})"))
                .await;
        }
        self.run(&format!("DELETE FROM businesses WHERE id IN ({ids})"))
            .await;
    }
    /// A cashier pays an expense from the drawer. The Register is on, so the
    /// till also records the fact Finance reads.
    async fn pay(&self, b: i64, id: i64, paid: &str, currency: &str, value: Option<(&str, &str)>) {
        self.run(&format!("INSERT INTO pos_cash_movements(id,business_id,branch_id,session_id,employee_id,type,amount,currency,base_currency,review_status) VALUES({id},{b},8,1,1,'expense',{paid},'{currency}','USD','pending')")).await;
        let mut fact = json!({
            "location_id": 8, "location_name": "Hamra", "type": "expense", "from": "drawer", "to": "outside",
            "amount": paid, "currency": currency, "occurred_on": PAID_ON, "description": "Ice",
        });
        if currency == "USD" {
            fact["base_amount"] = json!(paid);
            fact["base_currency"] = json!("USD");
        } else if let Some((amount, rate)) = value {
            fact["base_amount"] = json!(amount);
            fact["base_currency"] = json!("USD");
            fact["exchange_rate"] = json!(rate);
        }
        sqlx::query("INSERT INTO pos_outbox(business_id,event_type,subject_type,subject_id,payload,dedupe_key,occurred_at) VALUES(?,'pos_register_entry_recorded','pos_register_entry',?,?,?,UTC_TIMESTAMP())")
            .bind(b).bind(id).bind(fact.to_string())
            .bind(format!("pos_register_entry_recorded:pos_register_entry:{id}"))
            .execute(&self.pool).await.unwrap();
    }
    async fn expense_of(&self, b: i64, entry: i64) -> i64 {
        sqlx::query_scalar("SELECT id FROM finance_expenses WHERE business_id=? AND source_type='pos_register_entry' AND source_id=?")
            .bind(b).bind(entry).fetch_one(&self.pool).await.unwrap()
    }
    async fn review(&self, b: i64, entry: i64, version: i32, action: &str, account: Option<i64>) {
        let body = normalize(ReviewRegisterExpenseBody {
            action: action.into(),
            review_version: Some(version),
            description: Some("Ice cubes".into()),
            reason: Some(format!("Why {action}")),
            account_id: account,
            ..Default::default()
        })
        .unwrap();
        Expenses(self.pool.clone())
            .review(b, self.expense_of(b, entry).await, REVIEWER, "Nadia", body)
            .await
            .unwrap();
    }
    /// The review's own id, which its journal entry is posted under.
    async fn review_id(&self, b: i64, entry: i64, version: i32) -> i64 {
        sqlx::query_scalar("SELECT id FROM finance_expense_review_events WHERE business_id=? AND expense_id=? AND review_version=?")
            .bind(b).bind(self.expense_of(b, entry).await).bind(version)
            .fetch_one(&self.pool).await.unwrap()
    }
    /// Moves one outbox's facts into the event log, as the worker's relay does.
    async fn relay(&self, outbox: &str) {
        let rows = sqlx::query_as::<_, (u64, i64, String, String, i64, String, String, NaiveDateTime)>(sqlx::AssertSqlSafe(format!(
            "SELECT id,business_id,event_type,subject_type,subject_id,CAST(payload AS CHAR),dedupe_key,CAST(occurred_at AS DATETIME)
             FROM {outbox} WHERE relayed_at IS NULL AND business_id IN ({}) ORDER BY id",
            self.ids()
        )))
        .fetch_all(&self.pool)
        .await
        .unwrap();
        for (id, business_id, event_type, subject_type, subject_id, payload, key, occurred_at) in
            rows
        {
            Publisher::new(self.pool.clone())
                .record(Event {
                    id: 0,
                    business_id,
                    event_type,
                    subject_type,
                    subject_id,
                    occurred_at,
                    payload,
                    dedupe_key: format!("{outbox}:{key}"),
                })
                .await
                .unwrap();
            self.run(&format!(
                "UPDATE {outbox} SET relayed_at=NOW() WHERE id={id}"
            ))
            .await;
        }
    }
    async fn pending(&self) -> Vec<Event> {
        sqlx::query_as::<_, (u64, i64, String, String, i64, String, NaiveDateTime)>(sqlx::AssertSqlSafe(format!(
            "SELECT id,business_id,event_type,subject_type,subject_id,CAST(payload AS CHAR),CAST(occurred_at AS DATETIME)
             FROM platform_events WHERE business_id IN ({}) AND dispatched_at IS NULL ORDER BY id",
            self.ids()
        )))
        .fetch_all(&self.pool)
        .await
        .unwrap()
        .into_iter()
        .map(|(id, business_id, event_type, subject_type, subject_id, payload, occurred_at)| Event {
            id,
            business_id,
            event_type,
            subject_type,
            subject_id,
            occurred_at,
            payload,
            dedupe_key: String::new(),
        })
        .collect()
    }
    fn reviews(&self) -> ExpenseReviewSubscriber {
        ExpenseReviewSubscriber::new(self.pool.clone(), Arc::new(Backplane::from_env().unwrap()))
    }
    /// One worker run over the event log. Returns why facts were left for the next.
    async fn dispatch(&self) -> Vec<String> {
        let backplane = Arc::new(Backplane::from_env().unwrap());
        let subscribers: [Box<dyn EventSubscriber>; 3] = [
            Box::new(RegisterEntrySubscriber::new(
                self.pool.clone(),
                backplane.clone(),
            )),
            Box::new(ExpensesSubscriber::new(self.pool.clone(), backplane)),
            Box::new(self.reviews()),
        ];
        let mut held = Vec::new();
        'events: for event in self.pending().await {
            for subscriber in &subscribers {
                if let Err(error) = subscriber.dispatch_event(&event).await {
                    held.push(error);
                    continue 'events;
                }
            }
            self.run(&format!(
                "UPDATE platform_events SET dispatched_at=NOW() WHERE id={}",
                event.id
            ))
            .await;
        }
        held
    }
    async fn deliver(&self) {
        self.relay("pos_outbox").await;
        self.relay("finance_outbox").await;
        assert_eq!(self.dispatch().await, Vec::<String>::new());
    }
    async fn lines(&self, b: i64, source: &str, id: i64) -> Vec<Line> {
        sqlx::query_as(
            "SELECT a.code,a.currency,CAST(l.debit AS CHAR),CAST(l.credit AS CHAR)
             FROM finance_journal_entries e JOIN finance_journal_lines l ON l.entry_id=e.id
             JOIN finance_accounts a ON a.id=l.account_id AND a.business_id=e.business_id
             WHERE e.business_id=? AND e.source_type=? AND e.source_id=? AND e.status='posted' ORDER BY l.id",
        )
        .bind(b).bind(source).bind(id).fetch_all(&self.pool).await.unwrap()
    }
    async fn review_lines(&self, b: i64, entry: i64, version: i32) -> Vec<Line> {
        let id = self.review_id(b, entry, version).await;
        self.lines(b, "finance_expense_review", id).await
    }
    async fn entries(&self, b: i64) -> i64 {
        sqlx::query_scalar("SELECT COUNT(*) FROM finance_journal_entries WHERE business_id=?")
            .bind(b)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }
    /// Debits less credits of an account code, per currency.
    async fn balance(&self, b: i64, code: &str) -> Vec<(String, String)> {
        sqlx::query_as(
            "SELECT a.currency,CAST(SUM(l.debit-l.credit) AS CHAR) FROM finance_journal_lines l
             JOIN finance_journal_entries e ON e.id=l.entry_id JOIN finance_accounts a ON a.id=l.account_id
             WHERE e.business_id=? AND a.code=? GROUP BY a.currency ORDER BY a.currency",
        )
        .bind(b).bind(code).fetch_all(&self.pool).await.unwrap()
    }
    async fn account(&self, b: i64, code: &str, currency: &str) -> i64 {
        sqlx::query("INSERT INTO finance_accounts(owner_id,business_id,name,code,type,currency,is_active) VALUES(?,?,?,?,'asset',?,1)")
            .bind(b).bind(b).bind(code).bind(code).bind(currency)
            .execute(&self.pool).await.unwrap().last_insert_id() as i64
    }
}
fn pair(debit: &str, credit: &str, currency: &str, amount: &str) -> Vec<Line> {
    vec![
        (debit.into(), currency.into(), amount.into(), "0.000".into()),
        (
            credit.into(),
            currency.into(),
            "0.000".into(),
            amount.into(),
        ),
    ]
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn each_review_that_moves_money_posts_once_in_the_currency_paid() {
    let _turn = SERIAL.lock().await;
    let (a, b) = (9_616_001_i64, 9_616_002_i64);
    let till = Till::open(&[a, b]).await;
    let (dollars, lira, dinar, kept) = (a * 100 + 1, a * 100 + 2, a * 100 + 3, a * 100 + 4);
    till.pay(a, dollars, "40.00", "USD", None).await;
    till.pay(a, lira, "1000000.00", "LBP", Some(("11.170", "89500")))
        .await;
    till.pay(a, dinar, "4.125", "KWD", Some(("13.420", "0.307375")))
        .await;
    till.pay(a, kept, "7.00", "USD", None).await;
    till.pay(b, b * 100 + 1, "40.00", "USD", None).await;
    till.deliver().await;
    assert_eq!((till.entries(a).await, till.entries(b).await), (4, 1));

    // Confirming and correcting post nothing.
    till.review(a, kept, 0, "confirm", None).await;
    till.review(a, kept, 1, "correct", None).await;
    till.deliver().await;
    assert_eq!(till.entries(a).await, 4);

    for entry in [dollars, lira, dinar] {
        till.review(a, entry, 0, "reject", None).await;
    }
    till.deliver().await;
    for (entry, currency, amount) in [
        (dollars, "USD", "40.000"),
        (lira, "LBP", "1000000.000"),
        (dinar, "KWD", "4.125"),
    ] {
        assert_eq!(
            till.review_lines(a, entry, 1).await,
            pair("1210", "6000", currency, amount)
        );
    }

    let bank = till.account(a, "1010", "LBP").await;
    till.review(a, dollars, 1, "settle", None).await;
    till.review(a, lira, 1, "settle", Some(bank)).await;
    till.review(a, dinar, 1, "write_off", None).await;
    till.deliver().await;
    assert_eq!(
        till.review_lines(a, dollars, 2).await,
        pair("1000", "1210", "USD", "40.000")
    );
    assert_eq!(
        till.review_lines(a, lira, 2).await,
        pair("1010", "1210", "LBP", "1000000.000")
    );
    assert_eq!(
        till.review_lines(a, dinar, 2).await,
        pair("6900", "1210", "KWD", "4.125")
    );
    assert_eq!(till.entries(a).await, 10);
    let settled = |currency: &str| (currency.to_string(), "0.000".to_string());
    assert_eq!(
        till.balance(a, "1210").await,
        [settled("KWD"), settled("LBP"), settled("USD")]
    );

    // Delivered again, at the same time, nothing posts twice.
    till.run(&format!(
        "UPDATE platform_events SET dispatched_at=NULL WHERE business_id={a}"
    ))
    .await;
    let (first, second) = tokio::join!(till.dispatch(), till.dispatch());
    assert_eq!((first.len(), second.len()), (0, 0), "{first:?} {second:?}");
    assert_eq!(till.entries(a).await, 10);

    // The other business keeps its one entry, on its own accounts.
    assert_eq!(till.entries(b).await, 1);
    assert_eq!(till.balance(b, "1210").await, []);
    let foreign: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT COUNT(*) FROM finance_journal_lines l JOIN finance_journal_entries e ON e.id=l.entry_id
         JOIN finance_accounts a ON a.id=l.account_id WHERE e.business_id IN ({a},{b}) AND a.business_id<>e.business_id"
    )))
    .fetch_one(&till.pool)
    .await
    .unwrap();
    assert_eq!(foreign, 0);
    till.clean().await;
}

/// The cost of the month in every Finance report, and in the journal.
async fn costs(till: &Till, b: i64) -> [f64; 6] {
    let reports = Reports(till.pool.clone());
    let month = || Range::new("month".into(), PAID_ON);
    let day = NaiveDate::parse_from_str(PAID_ON, "%Y-%m-%d").unwrap();
    let pl = reports.pl(b, month()).await.unwrap();
    [
        pl.operating_expenses,
        pl.expenses_by_category.iter().map(|c| c.amount).sum(),
        reports.dashboard(b, day).await.unwrap().total_expenses_mtd,
        reports.flow(b, month()).await.unwrap().operating_outflow,
        reports.daily(b, month()).await.unwrap().outflows,
        -reports
            .sheet(b, NaiveDate::from_ymd_opt(2100, 1, 1).unwrap())
            .await
            .unwrap()
            .net_income,
    ]
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn reports_count_a_written_off_expense_and_leave_out_a_rejected_or_settled_one() {
    let _turn = SERIAL.lock().await;
    let (a, b) = (9_616_003_i64, 9_616_004_i64);
    let till = Till::open(&[a, b]).await;
    let (back, lost, kept) = (a * 100 + 1, a * 100 + 2, a * 100 + 3);
    till.pay(a, back, "40.00", "USD", None).await;
    till.pay(a, lost, "25.00", "USD", None).await;
    till.pay(a, kept, "10.00", "USD", None).await;
    till.pay(b, b * 100 + 1, "5.00", "USD", None).await;
    till.deliver().await;
    assert_eq!(costs(&till, a).await, [75.; 6]);

    till.review(a, back, 0, "reject", None).await;
    till.review(a, lost, 0, "reject", None).await;
    till.deliver().await;
    assert_eq!(costs(&till, a).await, [10.; 6]);

    till.review(a, back, 1, "settle", None).await;
    till.deliver().await;
    assert_eq!(costs(&till, a).await, [10.; 6]);

    till.review(a, lost, 1, "write_off", None).await;
    till.deliver().await;
    assert_eq!(costs(&till, a).await, [35.; 6]);
    assert_eq!(costs(&till, b).await, [5.; 6]);

    // The list keeps all three, each with where it stands.
    let listed: Vec<_> = Expenses(till.pool.clone())
        .list(a, None, 50, 0)
        .await
        .unwrap()
        .into_iter()
        .map(|e| (e.source_id.unwrap(), e.status, e.review_status.unwrap()))
        .collect();
    let row = |id: i64, status: &str, review: &str| (id, status.to_string(), review.to_string());
    assert_eq!(
        listed,
        [
            row(kept, "approved", "pending"),
            row(lost, "approved", "written_off"),
            row(back, "rejected", "settled"),
        ]
    );

    // An expense with no value yet waits as pending. Rejected, it waits no more.
    let unvalued = a * 100 + 4;
    till.pay(a, unvalued, "1000000.00", "LBP", None).await;
    till.deliver().await;
    let month = || Range::new("month".into(), PAID_ON);
    let reports = Reports(till.pool.clone());
    assert_eq!(
        reports.pl(a, month()).await.unwrap().pending_expense_count,
        1
    );
    till.review(a, unvalued, 0, "reject", None).await;
    till.deliver().await;
    assert_eq!(
        reports.pl(a, month()).await.unwrap().pending_expense_count,
        0
    );
    assert_eq!(costs(&till, a).await, [35.; 6]);
    till.clean().await;
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn a_review_waits_until_its_entry_is_in_the_journal() {
    let _turn = SERIAL.lock().await;
    let a = 9_616_005_i64;
    let till = Till::open(&[a]).await;
    let entry = a * 100 + 1;
    till.pay(a, entry, "40.00", "USD", None).await;
    // The till showed the expense to Finance directly; its fact is on its way.
    till.relay("pos_outbox").await;
    let fact = till.pending().await.remove(0);
    ExpensesSubscriber::new(till.pool.clone(), Arc::new(Backplane::from_env().unwrap()))
        .dispatch_event(&fact)
        .await
        .unwrap();
    till.run(&format!(
        "DELETE FROM platform_events WHERE business_id={a}"
    ))
    .await;
    till.run(&format!(
        "UPDATE pos_outbox SET relayed_at=NULL WHERE business_id={a}"
    ))
    .await;

    till.review(a, entry, 0, "reject", None).await;
    till.review(a, entry, 1, "settle", None).await;
    till.relay("finance_outbox").await;
    for _ in 0..2 {
        let held = till.dispatch().await;
        assert_eq!(held.len(), 2, "{held:?}");
        assert!(
            held.iter().all(|e| e.contains("not in the journal yet")),
            "{held:?}"
        );
        assert_eq!(till.entries(a).await, 0);
    }
    // The till knows the answer meanwhile.
    let mirror: (String, i32) =
        sqlx::query_as("SELECT review_status,review_version FROM pos_cash_movements WHERE id=?")
            .bind(entry)
            .fetch_one(&till.pool)
            .await
            .unwrap();
    assert_eq!(mirror, ("settled".into(), 2));

    // Settling first posts the rejection it ends, and neither posts again.
    till.relay("pos_outbox").await;
    let events = till.pending().await;
    let (original, reviews): (Vec<_>, Vec<_>) = events
        .into_iter()
        .partition(|e| e.subject_type == "pos_register_entry");
    RegisterEntrySubscriber::new(till.pool.clone(), Arc::new(Backplane::from_env().unwrap()))
        .dispatch_event(&original[0])
        .await
        .unwrap();
    for event in reviews.iter().rev() {
        till.reviews().dispatch_event(event).await.unwrap();
    }
    assert_eq!(
        till.review_lines(a, entry, 1).await,
        pair("1210", "6000", "USD", "40.000")
    );
    assert_eq!(
        till.review_lines(a, entry, 2).await,
        pair("1000", "1210", "USD", "40.000")
    );
    till.deliver().await;
    assert_eq!(till.entries(a).await, 3);
    till.clean().await;
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn an_entry_that_never_reached_finance_posts_nothing() {
    let _turn = SERIAL.lock().await;
    let a = 9_616_006_i64;
    let till = Till::open(&[a]).await;
    let (back, lost) = (a * 100 + 1, a * 100 + 2);
    for entry in [back, lost] {
        till.pay(a, entry, "40.00", "USD", None).await;
    }
    till.deliver().await;
    // As with the Register off: the expense is there, no fact was ever sent.
    till.run(&format!("DELETE l FROM finance_journal_lines l JOIN finance_journal_entries e ON e.id=l.entry_id WHERE e.business_id={a}")).await;
    for table in [
        "finance_journal_entries",
        "finance_accounts",
        "platform_events",
        "pos_outbox",
    ] {
        till.run(&format!("DELETE FROM {table} WHERE business_id={a}"))
            .await;
    }
    for (entry, end) in [(back, "settle"), (lost, "write_off")] {
        till.review(a, entry, 0, "reject", None).await;
        till.review(a, entry, 1, end, None).await;
    }
    till.deliver().await;
    assert_eq!(till.entries(a).await, 0);
    assert_eq!(till.balance(a, "1210").await, []);
    till.clean().await;
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn a_review_an_older_worker_acknowledged_is_posted_once_by_the_replay() {
    let _turn = SERIAL.lock().await;
    let a = 9_616_007_i64;
    let till = Till::open(&[a]).await;
    let entry = a * 100 + 1;
    till.pay(a, entry, "4.125", "KWD", Some(("13.420", "0.307375")))
        .await;
    till.deliver().await;
    till.review(a, entry, 0, "confirm", None).await;
    till.review(a, entry, 1, "reject", None).await;
    till.review(a, entry, 2, "write_off", None).await;
    till.relay("finance_outbox").await;
    // A review from before this release names neither its row nor its action.
    till.run(&format!("UPDATE platform_events SET payload=JSON_REMOVE(payload,'$.review_event_id','$.action') WHERE business_id={a} AND JSON_EXTRACT(payload,'$.version')=1")).await;
    till.run(&format!(
        "UPDATE platform_events SET dispatched_at=NOW() WHERE business_id={a}"
    ))
    .await;
    assert_eq!(till.entries(a).await, 1);
    let since = chrono::Utc::now().naive_utc() - chrono::Duration::hours(1);
    for posted in [2, 0] {
        let outcome = replay_held_expense_reviews(&till.pool, since).await;
        assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
        assert_eq!(outcome.result.posted, posted);
    }
    assert_eq!(
        till.review_lines(a, entry, 2).await,
        pair("1210", "6000", "KWD", "4.125")
    );
    assert_eq!(
        till.review_lines(a, entry, 3).await,
        pair("6900", "1210", "KWD", "4.125")
    );
    assert_eq!(till.entries(a).await, 3);
    till.clean().await;
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn a_review_is_dated_the_day_it_was_made_where_the_business_is() {
    let _turn = SERIAL.lock().await;
    let a = 9_616_008_i64;
    let till = Till::open(&[a]).await;
    let entry = a * 100 + 1;
    till.run(&format!(
        "UPDATE businesses SET timezone='Asia/Beirut' WHERE id={a}"
    ))
    .await;
    till.pay(a, entry, "40.00", "USD", None).await;
    till.deliver().await;
    till.review(a, entry, 0, "reject", None).await;
    till.run(&format!("UPDATE finance_expense_review_events SET created_at='2026-12-31 23:30:00' WHERE business_id={a}")).await;
    till.deliver().await;
    let review = till.review_id(a, entry, 1).await;
    let (day, description): (String, String) = sqlx::query_as(
        "SELECT DATE_FORMAT(date,'%Y-%m-%d'),description FROM finance_journal_entries
         WHERE business_id=? AND source_type='finance_expense_review' AND source_id=?",
    )
    .bind(a)
    .bind(review)
    .fetch_one(&till.pool)
    .await
    .unwrap();
    assert_eq!(day, "2027-01-01");
    assert_eq!(description, "Register expense rejected: Ice");
    till.clean().await;
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn an_account_changed_after_the_review_never_strands_the_money() {
    let _turn = SERIAL.lock().await;
    let a = 9_616_009_i64;
    let till = Till::open(&[a]).await;
    let entries: Vec<i64> = (1..=7).map(|n| a * 100 + n).collect();
    for entry in &entries {
        till.pay(a, *entry, "1000000.00", "LBP", Some(("11.170", "89500")))
            .await;
    }
    till.deliver().await;
    // The cost account is relabelled as dollars: what was paid stays in pounds.
    till.run(&format!(
        "UPDATE finance_accounts SET currency='USD' WHERE business_id={a} AND code='6000'"
    ))
    .await;
    for entry in &entries[..6] {
        till.review(a, *entry, 0, "reject", None).await;
    }
    till.deliver().await;
    assert_eq!(
        till.balance(a, "1210").await,
        [("LBP".to_string(), "6000000.000".to_string())]
    );

    // Each chosen account stops qualifying before the worker posts.
    let mut chosen = Vec::new();
    for (code, entry) in ["1011", "1012", "1013", "1014", "1015"]
        .into_iter()
        .zip(&entries)
    {
        let account = till.account(a, code, "LBP").await;
        till.review(a, *entry, 1, "settle", Some(account)).await;
        chosen.push(account);
    }
    for (change, account) in [
        "DELETE FROM finance_accounts",
        "UPDATE finance_accounts SET is_active=0",
        "UPDATE finance_accounts SET currency='USD'",
        "UPDATE finance_accounts SET type='expense'",
        "UPDATE finance_accounts SET code='1060-9'",
    ]
    .into_iter()
    .zip(chosen)
    {
        till.run(&format!("{change} WHERE business_id={a} AND id={account}"))
            .await;
    }
    // The cost account is gone too: one expense is a loss all the same,
    // and another can still be rejected.
    till.run(&format!(
        "DELETE FROM finance_accounts WHERE business_id={a} AND code='6000'"
    ))
    .await;
    till.review(a, entries[5], 1, "write_off", None).await;
    till.review(a, entries[6], 0, "reject", None).await;
    till.deliver().await;
    for entry in &entries[..5] {
        assert_eq!(
            till.review_lines(a, *entry, 2).await,
            pair("1000", "1210", "LBP", "1000000.000")
        );
    }
    assert_eq!(
        till.review_lines(a, entries[5], 2).await,
        pair("6900", "1210", "LBP", "1000000.000")
    );
    assert_eq!(
        till.balance(a, "1210").await,
        [("LBP".to_string(), "1000000.000".to_string())],
        "only the last rejection is still to recover"
    );
    till.clean().await;
}

impl Till {
    /// The cashier undoes an entry. The fact names the entry and no places.
    async fn undo(&self, b: i64, void: i64, entry: i64, amount: &str, currency: &str) {
        let fact = json!({
            "location_id": 8, "location_name": "Hamra", "type": "void", "voids_id": entry,
            "amount": amount, "currency": currency, "occurred_on": PAID_ON, "description": "Wrong amount",
        });
        sqlx::query("INSERT INTO pos_outbox(business_id,event_type,subject_type,subject_id,payload,dedupe_key,occurred_at) VALUES(?,'pos_register_entry_recorded','pos_register_entry',?,?,?,UTC_TIMESTAMP())")
            .bind(b).bind(void).bind(fact.to_string())
            .bind(format!("pos_register_entry_recorded:pos_register_entry:{void}"))
            .execute(&self.pool).await.unwrap();
    }
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn an_undone_entry_is_taken_back_out_of_the_accounts_it_was_posted_to() {
    let _turn = SERIAL.lock().await;
    let (a, b) = (9_616_008_i64, 9_616_009_i64);
    let till = Till::open(&[a, b]).await;
    let (lira, dollars, early, lost) = (a * 100 + 1, a * 100 + 2, a * 100 + 3, a * 100 + 4);
    let void = |entry: i64| entry + 50;
    till.pay(a, lira, "1000000.00", "LBP", Some(("11.170", "89500")))
        .await;
    till.pay(b, b * 100 + 1, "40.00", "USD", None).await;
    till.deliver().await;
    let posted = till.lines(a, "pos_register_entry", lira).await;
    assert_eq!(posted.len(), 2);

    // The owner renumbers the cost account. The undo still goes to it.
    till.run(&format!(
        "UPDATE finance_accounts SET code='6001' WHERE business_id={a} AND code='6000'"
    ))
    .await;
    till.undo(a, void(lira), lira, "1000000.000", "LBP").await;
    till.deliver().await;
    assert_eq!(
        till.balance(a, "6001").await,
        [("LBP".to_string(), "0.000".to_string())]
    );
    let mirrored = till.lines(a, "pos_register_entry", void(lira)).await;
    assert_eq!(mirrored.len(), 2);
    for (line, back) in posted.iter().zip(&mirrored) {
        assert_eq!((&line.2, &line.3), (&back.3, &back.2));
    }

    // Delivered again, and replayed after a worker lost the entry, it posts once.
    till.run(&format!(
        "UPDATE platform_events SET dispatched_at=NULL WHERE business_id={a}"
    ))
    .await;
    assert_eq!(till.dispatch().await, Vec::<String>::new());
    assert_eq!(till.entries(a).await, 2);
    till.run(&format!("DELETE l FROM finance_journal_lines l JOIN finance_journal_entries e ON e.id=l.entry_id WHERE e.business_id={a} AND e.source_id={}", void(lira))).await;
    till.run(&format!(
        "DELETE FROM finance_journal_entries WHERE business_id={a} AND source_id={}",
        void(lira)
    ))
    .await;
    let since = NaiveDate::from_ymd_opt(2020, 1, 1)
        .unwrap()
        .and_hms_opt(0, 0, 0)
        .unwrap();
    replay_held_register_facts(&till.pool, since).await;
    replay_held_register_facts(&till.pool, since).await;
    assert_eq!(till.entries(a).await, 2);

    // Ahead of the entry it undoes, it waits.
    till.pay(a, dollars, "40.00", "USD", None).await;
    till.undo(a, void(early), early, "3.00", "USD").await;
    till.relay("pos_outbox").await;
    till.pay(a, early, "3.00", "USD", None).await;
    let held = till.dispatch().await;
    assert_eq!(held.len(), 1, "{held:?}");
    assert!(held[0].contains("its undo waits"), "{held:?}");
    till.relay("pos_outbox").await;
    till.dispatch().await;
    till.deliver().await;
    assert_eq!(till.entries(a).await, 5);

    // An amount that is not the one posted is never forced in, and an entry
    // that never reached Finance leaves nothing to take back.
    till.undo(a, void(dollars), dollars, "39.00", "USD").await;
    till.undo(a, void(lost), lost, "9.00", "USD").await;
    till.relay("pos_outbox").await;
    let held = till.dispatch().await;
    assert_eq!(held.len(), 1, "{held:?}");
    assert!(held[0].contains("is not in the journal for"), "{held:?}");
    assert_eq!((till.entries(a).await, till.entries(b).await), (5, 1));
    till.clean().await;
}
