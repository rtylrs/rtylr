//! A rejection takes the money of a cash in, a drop or a swap back, once.

use super::*;
use onion_finance_accounts::infrastructure::register::RegisterEntrySubscriber;
use onion_platform::eventbus::{Event, EventSubscriber};
use onion_pos_sessions::{
    application::{CloseLock, SessionRepository},
    domain::CloseSessionInput,
    infrastructure::SqlxSessionRepository,
};
use std::time::Duration;

const B: i64 = NORTH;

/// The rows that take an entry's money back, as text.
async fn taken_back(shop: &Shop, entry: i64) -> Vec<String> {
    sqlx::query_scalar("SELECT CONCAT_WS('|',type,TRIM(TRAILING '.' FROM TRIM(TRAILING '0' FROM amount)),currency,from_place,to_place,session_id,employee_id,pos_user_id,recorded_by_user_id,terminal_id,review_status,reason) FROM pos_cash_movements WHERE void_of_id=? ORDER BY id")
        .bind(entry)
        .fetch_all(&shop.pool)
        .await
        .unwrap()
}

fn back(money: &str, session: i64, reason: &str) -> String {
    let by = roster(B, here(B), MANAGER);
    format!("void|{money}|{session}|{MANAGER}|{by}|{DEVICE}|{REGISTER}|none|{reason}")
}

struct Drawer<'a> {
    shop: &'a Shop,
    sessions: SqlxSessionRepository,
    id: i64,
}

impl Drawer<'_> {
    async fn open(shop: &Shop, id: i64) -> Drawer<'_> {
        shop.run(format!("INSERT INTO pos_sessions (id,business_id,owner_id,staff_id,location_id,status,opening_cash) VALUES ({id},{B},{B},{DEVICE},{},'open',100)", here(B))).await;
        Drawer {
            shop,
            sessions: SqlxSessionRepository::new(shop.pool.clone()),
            id,
        }
    }

    /// An entry of this session, between places as the till records them.
    async fn entry(&self, kind: &str, from: &str, to: &str, money: &str) -> i64 {
        let place = |name: &str| match name {
            "drawer" => self.id.to_string(),
            "safe" => here(B).to_string(),
            _ => "NULL".into(),
        };
        let entry = self.shop.entry(B, here(B), kind).await;
        let (from_id, to_id) = (place(from), place(to));
        self.shop.set(entry, &format!("session_id={},from_place='{from}',from_place_id={from_id},to_place='{to}',to_place_id={to_id},{money}", self.id)).await;
        entry
    }

    async fn drop(&self, amount: &str) -> i64 {
        let money = format!("amount={amount},base_amount={amount}");
        self.entry("drop", "drawer", "safe", &money).await
    }

    async fn swap(&self, key: &str) -> (i64, i64) {
        let out = self
            .entry(
                "swap_out",
                "drawer",
                "exchange",
                &format!("swap_key='{key}',amount=10,base_amount=10"),
            )
            .await;
        let incoming = self
            .entry(
                "swap_in",
                "exchange",
                "drawer",
                &format!("swap_key='{key}',amount=895000,currency='LBP',base_amount=10"),
            )
            .await;
        (out, incoming)
    }

    /// The drawer as the till counts it now, and what each kind of entry adds up to.
    async fn cash(&self) -> (String, usize) {
        let session = self.sessions.get(B, self.id).await.unwrap();
        let cash = self.sessions.session_cash(&session).await.unwrap();
        let others: Vec<_> = cash
            .other_currencies
            .iter()
            .map(|c| (c.currency.clone(), c.cash_in.0, c.cash_out.0))
            .collect();
        let shown = format!(
            "{} {} {} {} {} {others:?}",
            cash.drops, cash.paid_ins, cash.paid_outs, cash.swaps_in, cash.swaps_out
        );
        (shown, cash.movement_totals.len())
    }

    async fn close(&self) -> i64 {
        let input = CloseSessionInput {
            id: self.id,
            owner_id: B,
            business_id: B,
            staff_id: DEVICE,
            closing_float: 0.0,
            ..Default::default()
        };
        let counts = self
            .sessions
            .close(&input, Some(here(B)), CloseLock::ById)
            .await
            .unwrap();
        counts
            .iter()
            .find(|c| c.currency == "USD")
            .unwrap()
            .expected
            .0
    }

    async fn counts(&self) -> String {
        sqlx::query_scalar("SELECT GROUP_CONCAT(CONCAT_WS('|',currency,expected,counted,difference) ORDER BY id) FROM pos_session_close_counts WHERE session_id=?")
            .bind(self.id)
            .fetch_one(&self.shop.pool)
            .await
            .unwrap()
    }
}

async fn safe(shop: &Shop, currency: &str) -> f64 {
    crate::register::infrastructure::balances(&shop.pool, B, here(B))
        .await
        .unwrap()
        .iter()
        .find(|(code, _)| code == currency)
        .map_or(0.0, |(_, amount)| amount.float64())
}

fn rejected(version: i32, seen: i32) -> (Value, Value) {
    let mut body = reject("Not right");
    body["review_version"] = json!(seen);
    let answer = json!({"review_status": "rejected", "review_version": version});
    (body, answer)
}

async fn rejects(shop: &Shop, user: i64, entry: i64, version: i32, seen: i32) {
    let (body, answer) = rejected(version, seen);
    let (status, done) = shop.decide(B, here(B), user, entry, body).await;
    assert_eq!(status, 200, "{done}");
    for field in ["review_status", "review_version"] {
        assert_eq!(done[field], answer[field], "{done}");
    }
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn a_rejection_takes_the_money_back_once_while_the_drawer_is_open() {
    let _turn = TURN.lock().await;
    let shop = Shop::open().await;
    let drawer = Drawer::open(&shop, B + 30).await;
    let untouched = drawer.cash().await;
    let coins = drawer
        .entry("cash_in", "outside", "drawer", "amount=5,base_amount=5")
        .await;
    let top_up = drawer
        .entry("cash_in", "safe", "drawer", "amount=2,base_amount=2")
        .await;
    let dropped = drawer.drop("40").await;
    let (out, incoming) = drawer.swap("money-swap-1").await;
    assert_ne!(drawer.cash().await, untouched);
    assert_eq!(safe(&shop, "USD").await, 38.0);

    for (entry, row) in [
        (coins, "5|USD|drawer|outside"),
        (top_up, "2|USD|drawer|safe"),
        (dropped, "40|USD|safe|drawer"),
        (out, "10|USD|exchange|drawer"),
    ] {
        // Sent again, as a till without an answer does.
        for _ in 0..2 {
            rejects(&shop, MANAGER, entry, 1, 0).await;
        }
        // Rejected by someone else, and again with the version it has now.
        for (user, seen) in [(OWNER, 0), (OWNER, 1), (MANAGER, 1)] {
            let answer = shop
                .decide(B, here(B), user, entry, rejected(0, seen).0)
                .await;
            assert_eq!(code(&answer), (409, "register_review_decided"));
        }
        assert_eq!(
            taken_back(&shop, entry).await,
            [back(row, drawer.id, "Not right")]
        );
        assert_eq!(
            shop.status(entry).await,
            ("rejected".into(), 1, Some(MANAGER))
        );
        let kept: String = sqlx::query_scalar("SELECT CONCAT_WS('|',m.amount=r.amount,r.currency) FROM pos_register_entry_reviews r JOIN pos_cash_movements m ON m.id=r.entry_id WHERE r.business_id=? AND r.entry_kind='register_entry' AND r.entry_id=?")
            .bind(B).bind(entry).fetch_one(&shop.pool).await.unwrap();
        assert_eq!(kept, "1|USD");
    }
    assert_eq!(
        taken_back(&shop, incoming).await,
        [back("895000|LBP|drawer|exchange", drawer.id, "Not right")],
        "each leg goes back in its own currency"
    );
    assert_eq!(shop.status(incoming).await.0, "rejected");
    // The drawer holds and lists what it did before them, and so does the safe.
    let (mut shown, kinds) = drawer.cash().await;
    shown = shown.replace("(\"LBP\", 0, 0)", "");
    assert_eq!((shown, kinds), untouched);
    assert_eq!(safe(&shop, "USD").await, 0.0);

    // Another business does not find the entry, and nothing of it moves.
    let foreign = drawer.drop("7").await;
    let answer = shop
        .decide(SOUTH, here(SOUTH), MANAGER, foreign, rejected(0, 0).0)
        .await;
    assert_eq!(answer.0, 404);
    let elsewhere = shop
        .decide(B, there(B), OWNER, foreign, rejected(0, 0).0)
        .await;
    assert_eq!(elsewhere.0, 404);
    assert_eq!(taken_back(&shop, foreign).await, [""; 0]);
    shop.clear().await;
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn a_rejection_after_the_close_leaves_the_count_as_it_was() {
    let _turn = TURN.lock().await;
    let shop = Shop::open().await;
    let drawer = Drawer::open(&shop, B + 31).await;
    let dropped = drawer.drop("40").await;
    let (out, incoming) = drawer.swap("money-swap-2").await;
    assert_eq!(drawer.close().await, 50_000);
    let (counts, cash) = (drawer.counts().await, drawer.cash().await);
    rejects(&shop, MANAGER, dropped, 1, 0).await;
    rejects(&shop, MANAGER, out, 1, 0).await;
    assert_eq!(
        taken_back(&shop, dropped).await,
        [back("40|USD|safe|drawer", 0, "Not right")]
    );
    assert_eq!(
        taken_back(&shop, incoming).await,
        [back("895000|LBP|drawer|exchange", 0, "Not right")]
    );
    assert_eq!((drawer.counts().await, drawer.cash().await), (counts, cash));
    assert_eq!(safe(&shop, "USD").await, 0.0);
    shop.clear().await;
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn a_rejection_is_in_the_count_of_a_close_or_after_it() {
    let _turn = TURN.lock().await;
    let shop = Shop::open().await;
    let mut counted = 0;
    for round in 0..=16 {
        let drawer = Drawer::open(&shop, B + 40 + round).await;
        let dropped = drawer.drop("40").await;
        // One waits a little longer each round, first the one and then the other.
        let wait = |ms: i64| tokio::time::sleep(Duration::from_millis(ms.max(0) as u64));
        let (expected, answer) = tokio::join!(
            async {
                wait((round - 8) * 3).await;
                drawer.close().await
            },
            async {
                wait((8 - round) * 3).await;
                shop.decide(B, here(B), MANAGER, dropped, rejected(1, 0).0)
                    .await
            }
        );
        assert_eq!(answer.0, 200, "{}", answer.1);
        let (session, holds) = if expected == 100_000 {
            counted += 1;
            (drawer.id, 100_000)
        } else {
            (0, 60_000)
        };
        assert_eq!(expected, holds);
        assert_eq!(
            taken_back(&shop, dropped).await,
            [back("40|USD|safe|drawer", session, "Not right")]
        );
    }
    println!("rejections in the count of the close: {counted} of 17");
    shop.clear().await;
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn a_confirmed_entry_can_still_be_rejected_with_its_version() {
    let _turn = TURN.lock().await;
    let shop = Shop::open().await;
    let drawer = Drawer::open(&shop, B + 32).await;
    let dropped = drawer.drop("40").await;
    let (status, done) = shop.decide(B, here(B), OWNER, dropped, confirm()).await;
    assert_eq!((status, &done["review_version"]), (200, &json!(1)));
    assert_eq!(taken_back(&shop, dropped).await, [""; 0]);
    let stale = shop
        .decide(B, here(B), MANAGER, dropped, rejected(0, 0).0)
        .await;
    assert_eq!(code(&stale), (409, "register_review_decided"));
    for _ in 0..2 {
        rejects(&shop, MANAGER, dropped, 2, 1).await;
    }
    assert_eq!(taken_back(&shop, dropped).await.len(), 1);
    // The confirm is answered as it was, but nobody can confirm it any more.
    let (status, late) = shop.decide(B, here(B), OWNER, dropped, confirm()).await;
    assert_eq!((status, &late["review_status"]), (200, &json!("rejected")));
    for (user, seen) in [(MANAGER, 0), (MANAGER, 2), (OWNER, 1)] {
        let again = json!({"action": "confirm", "review_version": seen});
        let answer = shop.decide(B, here(B), user, dropped, again).await;
        assert_eq!(code(&answer), (409, "register_review_decided"), "{seen}");
    }
    let lines: Vec<(i64, Option<i64>)> = sqlx::query_as("SELECT id,corrects_id FROM pos_audit_log WHERE business_id=? AND entity_id=? AND action='register.entry.reviewed' ORDER BY id")
        .bind(B).bind(dropped).fetch_all(&shop.pool).await.unwrap();
    assert_eq!(lines.len(), 2);
    assert_eq!((lines[0].1, lines[1].1), (None, Some(lines[0].0)));

    // Two managers at once, on an entry that is confirmed.
    for _ in 0..5 {
        let raced = drawer.drop("3").await;
        shop.decide(B, here(B), OWNER, raced, confirm()).await;
        let (one, two) = tokio::join!(
            shop.decide(B, here(B), MANAGER, raced, rejected(2, 1).0),
            shop.decide(B, here(B), OWNER, raced, rejected(2, 1).0)
        );
        let mut answers = [one.0, two.0];
        answers.sort();
        assert_eq!(answers, [200, 409], "{one:?} {two:?}");
        assert_eq!(taken_back(&shop, raced).await.len(), 1);
    }

    // A server from before marked it rejected, moved nothing and kept no amount.
    let old = drawer.drop("9").await;
    shop.set(
        old,
        &format!("review_status='rejected',review_version=1,reviewed_by={OWNER}"),
    )
    .await;
    shop.run(format!("INSERT INTO pos_register_entry_reviews (business_id,entry_id,review_version,action,reason,actor_id) VALUES ({B},{old},1,'reject','Old',{OWNER})")).await;
    let confirmed = json!({"action": "confirm", "review_version": 1});
    let answer = shop.decide(B, here(B), OWNER, old, confirmed).await;
    assert_eq!(code(&answer), (409, "register_review_decided"));
    rejects(&shop, MANAGER, old, 2, 1).await;
    assert_eq!(taken_back(&shop, old).await.len(), 1);
    let more = shop.decide(B, here(B), OWNER, old, rejected(0, 2).0).await;
    assert_eq!(code(&more), (409, "register_review_decided"));
    assert_eq!(taken_back(&shop, old).await.len(), 1);
    shop.clear().await;
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn an_owner_or_admin_rejects_an_entry_without_a_pin() {
    let _turn = TURN.lock().await;
    let shop = Shop::open().await;
    let drawer = Drawer::open(&shop, B + 36).await;
    let refused = (403, "register_reject_needs_admin");
    let mut entries = Vec::new();
    for turn in 1..=2 {
        let coins = drawer
            .entry("cash_in", "outside", "drawer", "amount=5,base_amount=5")
            .await;
        let (out, incoming) = drawer.swap(&format!("no-pin-{turn}")).await;
        entries.extend([coins, drawer.drop("40").await, out]);
        shop.set(incoming, "pos_user_id=NULL").await;
    }
    for (index, entry) in entries.into_iter().enumerate() {
        shop.set(entry, &format!("employee_id={DEVICE},pos_user_id=NULL"))
            .await;
        // The first three are rejected as they wait, the others once confirmed.
        let seen = i32::from(index >= 3);
        for (user, can) in [(MANAGER, false), (OWNER, true), (ADMIN, true)] {
            let (_, page) = shop.typed(B, here(B), user, entry - 1, ALL).await;
            let row = &page["reviews"][0];
            assert_eq!(row["entry"]["id"], entry.to_string());
            assert_eq!(row["can_reject"].as_bool().unwrap_or_default(), can);
        }
        if seen == 1 {
            let (status, done) = shop.decide(B, here(B), MANAGER, entry, confirm()).await;
            assert_eq!(status, 200, "a manager confirms it: {done}");
        }
        let answer = shop
            .decide(B, here(B), MANAGER, entry, rejected(0, seen).0)
            .await;
        assert_eq!(code(&answer), refused);
        assert_eq!(taken_back(&shop, entry).await, [""; 0]);
        let user = if index % 2 == 0 { OWNER } else { ADMIN };
        rejects(&shop, user, entry, seen + 1, seen).await;
        assert_eq!(taken_back(&shop, entry).await.len(), 1);
        let (was, is): (String, String) = sqlx::query_as("SELECT CAST(before_state AS CHAR),CAST(after_state AS CHAR) FROM pos_audit_log WHERE business_id=? AND entity_id=? AND action='register.entry.reviewed' ORDER BY id DESC LIMIT 1")
            .bind(B).bind(entry).fetch_one(&shop.pool).await.unwrap();
        for state in [was, is] {
            let state: Value = serde_json::from_str(&state).unwrap();
            assert_eq!(state["without_pin"], true, "the line says it has no PIN");
        }
    }
    // With a PIN nothing changes, and an expense without one stays as it was.
    let known = drawer.drop("3").await;
    rejects(&shop, MANAGER, known, 1, 0).await;
    let expense = shop.entry(B, here(B), "expense").await;
    shop.set(expense, &format!("employee_id={DEVICE},pos_user_id=NULL"))
        .await;
    let (_, page) = shop.typed(B, here(B), MANAGER, expense - 1, ALL).await;
    assert_eq!(page["reviews"][0]["can_reject"], true);
    let answer = shop
        .decide(B, here(B), MANAGER, expense, rejected(0, 0).0)
        .await;
    assert_eq!(answer.0, 200, "{}", answer.1);
    shop.clear().await;
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn a_rejection_that_empties_the_safe_below_zero_is_flagged() {
    let _turn = TURN.lock().await;
    let shop = Shop::open().await;
    let drawer = Drawer::open(&shop, B + 33).await;
    let (first, second) = (drawer.drop("40").await, drawer.drop("5").await);
    // Most of it went back to the drawer since.
    drawer
        .entry("cash_in", "safe", "drawer", "amount=30,base_amount=30")
        .await;
    rejects(&shop, MANAGER, second, 1, 0).await;
    let flags = format!("SELECT COUNT(*) FROM pos_audit_log WHERE business_id={B} AND action='register.entry.safe_flagged'");
    assert_eq!(shop.count(flags.clone()).await, 0);
    for _ in 0..2 {
        rejects(&shop, MANAGER, first, 1, 0).await;
    }
    assert_eq!(safe(&shop, "USD").await, -30.0);
    assert_eq!(shop.count(flags).await, 1);
    let (state, by): (String, i64) = sqlx::query_as("SELECT CAST(after_state AS CHAR),employee_id FROM pos_audit_log WHERE business_id=? AND entity_id=? AND action='register.entry.safe_flagged'")
        .bind(B).bind(first).fetch_one(&shop.pool).await.unwrap();
    let state: Value = serde_json::from_str(&state).unwrap();
    assert_eq!(
        (state, by),
        (
            json!({"flags": ["safe_below_zero"], "currency": "USD", "amount": "-30.00"}),
            MANAGER
        )
    );
    shop.clear().await;
}

/// Hands the fact of one row to Finance, as the worker does.
async fn deliver(shop: &Shop, row: i64) -> Result<(), String> {
    let payload: String = sqlx::query_scalar("SELECT CAST(payload AS CHAR) FROM pos_outbox WHERE business_id=? AND subject_type='pos_register_entry' AND subject_id=?")
        .bind(B).bind(row).fetch_one(&shop.pool).await.unwrap();
    let backplane = onion_platform::backplane::Backplane::from_env().unwrap();
    RegisterEntrySubscriber::new(shop.pool.clone(), Arc::new(backplane))
        .dispatch_event(&Event {
            id: row as u64,
            business_id: B,
            event_type: "pos_register_entry_recorded".into(),
            subject_type: "pos_register_entry".into(),
            subject_id: row,
            occurred_at: chrono::NaiveDateTime::default(),
            payload,
            dedupe_key: format!("pos_register_entry_recorded:pos_register_entry:{row}"),
        })
        .await
}

async fn void_row(shop: &Shop, entry: i64) -> i64 {
    shop.count(format!(
        "SELECT id FROM pos_cash_movements WHERE void_of_id={entry}"
    ))
    .await
}

/// Journal lines, and the accounts whose balance is not zero.
async fn journal(shop: &Shop) -> (i64, i64) {
    let lines = shop.count(format!("SELECT COUNT(*) FROM finance_journal_lines l JOIN finance_journal_entries e ON e.id=l.entry_id WHERE e.business_id={B}")).await;
    let uneven = shop.count(format!("SELECT COUNT(*) FROM (SELECT l.account_id FROM finance_journal_lines l JOIN finance_journal_entries e ON e.id=l.entry_id WHERE e.business_id={B} GROUP BY l.account_id HAVING SUM(l.debit)<>SUM(l.credit)) a")).await;
    (lines, uneven)
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn a_rejected_entry_nets_to_zero_in_the_journal_in_its_currency() {
    let _turn = TURN.lock().await;
    let shop = Shop::open().await;
    let drawer = Drawer::open(&shop, B + 34).await;
    let mut posted = 0;
    for (currency, amount) in [("USD", "12.5"), ("LBP", "895000"), ("KWD", "1.255")] {
        let money =
            format!("amount={amount},currency='{currency}',base_amount=NULL,base_currency=''");
        for (kind, from, to) in [("cash_in", "outside", "drawer"), ("drop", "drawer", "safe")] {
            let entry = drawer.entry(kind, from, to, &money).await;
            publish(&shop, entry).await;
            rejects(&shop, MANAGER, entry, 1, 0).await;
            let void = void_row(&shop, entry).await;
            // The rejection's fact may come first: it waits for the entry's.
            assert!(deliver(&shop, void).await.is_err());
            assert_eq!(journal(&shop).await, (posted, 0));
            deliver(&shop, entry).await.unwrap();
            assert_eq!(journal(&shop).await, (posted + 2, 2), "{currency} {kind}");
            for _ in 0..2 {
                deliver(&shop, void).await.unwrap();
            }
            posted += 4;
            assert_eq!(journal(&shop).await, (posted, 0), "{currency} {kind}");
        }
    }
    let (out, incoming) = drawer.swap("money-swap-3").await;
    for leg in [out, incoming] {
        publish(&shop, leg).await;
        deliver(&shop, leg).await.unwrap();
    }
    rejects(&shop, MANAGER, out, 1, 0).await;
    for leg in [out, incoming] {
        deliver(&shop, void_row(&shop, leg).await).await.unwrap();
    }
    posted += 8;
    assert_eq!(journal(&shop).await, (posted, 0));

    // Recorded while Register accounting was off: nothing to take back there.
    let quiet = drawer.drop("4").await;
    rejects(&shop, MANAGER, quiet, 1, 0).await;
    deliver(&shop, void_row(&shop, quiet).await).await.unwrap();
    assert_eq!(journal(&shop).await, (posted, 0));
    shop.clear().await;
}

/// The fact the till sends when it records an entry with accounting on.
async fn publish(shop: &Shop, entry: i64) {
    let recorded = store::entry(&shop.pool, B, here(B), entry)
        .await
        .unwrap()
        .unwrap();
    let mut conn = shop.pool.acquire().await.unwrap();
    crate::register::posting::publish(&mut conn, &recorded, "Cafe 1".into(), "UTC".into())
        .await
        .unwrap();
}
