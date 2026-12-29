//! A till deleted an entry the server had refused: one History line says who, whose and why, and
//! nothing else changes.

use super::stock_use_tests::*;
use super::waste_tests::*;
use super::*;
use onion_pos_orders::application::resume::Gate;
use serde_json::{json, Value};
use sqlx::MySqlPool;

const ROSTER: i64 = 97371;

async fn discard(
    s: &Arc<Register>,
    user: AuthUser,
    token: Option<&str>,
    body: Value,
) -> (StatusCode, Value) {
    let mut request = Request::builder().method("POST");
    if let Some(token) = token {
        request = request.header("X-POS-Operator-Token", token);
    }
    let request = request
        .body(axum::body::Body::from(body.to_string()))
        .unwrap();
    let response = discard::record(State(s.clone()), Extension(user), request)
        .await
        .unwrap_or_else(|error| error);
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), 1 << 16)
        .await
        .unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

fn discarded(key: &str) -> Value {
    let now = chrono::Utc::now();
    json!({
        "branch_id": TILL.to_string(), "product_id": FLOUR.to_string(), "quantity": 1.5,
        "use_kind": "waste", "reason": "expired", "note": "left out", "client_key": key,
        "occurred_at": (now - chrono::Duration::hours(1)).to_rfc3339(),
        "discarded_at": now.to_rfc3339(), "made_by_name": "Cashier",
        "refusal": "The Register is not turned on for this business",
    })
}

fn till() -> AuthUser {
    member(A, DEVICE, &[], TILL)
}

async fn last(pool: &MySqlPool) -> (String, i64, String, String, Value) {
    history(pool, A).await.pop().unwrap()
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn stock_discard_says_who_and_whose_and_why_once() {
    let _serial = SERIAL.lock().await;
    // The Register is off, which is what the entry was refused for.
    let pool = shop(false).await;
    let s = service(&pool, SECRET);
    let token = |user, roster| s.gate.issue(A, TILL, user, roster, DEVICE).unwrap().0;
    let cashier = token(CASHIER, ROSTER);
    // Somebody else at the till, whose own grants do not include the Register.
    let manager = token(NO_GRANT, 97374);

    let body = with(
        discarded("discard-key-01"),
        "made_by_token",
        cashier.as_str(),
    );
    let (status, answer) = discard(&s, till(), Some(&manager), body.clone()).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert_eq!(answer["recorded"], true);
    let (action, who, reason, note, state) = last(&pool).await;
    assert_eq!(action, "stock.entry_discarded");
    assert_eq!(
        (who, reason.as_str(), note.as_str()),
        (NO_GRANT, "expired", "left out")
    );
    assert_eq!(state["name"], "Flour");
    assert_eq!(state["quantity"], "1.5 unit");
    assert_eq!(state["use_kind"], "waste");
    assert_eq!(state["made_by"], "Cashier");
    assert_eq!(
        state["refusal"],
        "The Register is not turned on for this business"
    );
    assert!(state["entry_made_at"].is_string() && state["discarded_at"].is_string());
    for absent in ["actor_state", "claimed_by", "made_by_state", "entry_state"] {
        assert!(state.get(absent).is_none(), "{absent}: {state}");
    }

    // Sent again, and by two tabs at once: the first line stands.
    let (status, again) = discard(&s, till(), Some(&cashier), body).await;
    assert_eq!(
        (status, &again["recorded"] == true),
        (StatusCode::OK, false)
    );
    let (one, two) = tokio::join!(
        discard(&s, till(), Some(&cashier), discarded("discard-key-02")),
        discard(&s, till(), Some(&cashier), discarded("discard-key-02")),
    );
    assert_eq!((one.0, two.0), (StatusCode::OK, StatusCode::OK));
    assert_ne!(one.1["recorded"] == true, two.1["recorded"] == true);
    // Without the maker's sign-in the till's own word is marked as that.
    let state = last(&pool).await.4;
    assert_eq!(
        (&state["made_by"], &state["made_by_state"]),
        (&json!("Cashier"), &json!("told"))
    );

    assert_eq!(history(&pool, A).await.len(), 2);
    assert_eq!(on_hand(&pool, A, FLOUR).await.unwrap(), 100.0);
    assert_eq!(count(&pool, "pos_stock_uses").await, 0);
    assert!(facts(&pool, A).await.is_empty());
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn stock_discard_is_kept_under_the_account_when_the_person_is_not_proven() {
    let _serial = SERIAL.lock().await;
    let pool = shop(true).await;
    let s = service(&pool, SECRET);
    let token = s.gate.issue(A, TILL, CASHIER, ROSTER, DEVICE).unwrap().0;

    // Another account at the same location, and a sign-in that had ended before Discard.
    let other = || member(A, OTHER_DEVICE, &[], TILL);
    let ended = expired(CASHIER, ROSTER);
    for (index, (user, token)) in [(other(), &token), (till(), &ended)]
        .into_iter()
        .enumerate()
    {
        let account = user.user_id;
        let body = discarded(&format!("unproven-key-{index}"));
        let (status, answer) = discard(&s, user, Some(token), body).await;
        assert_eq!(status, StatusCode::OK, "{answer}");
        let (_, who, _, _, state) = last(&pool).await;
        assert_eq!(who, account);
        assert_eq!(state["actor_state"], "unproven");
        assert_eq!(state["claimed_by"], "Cashier");
    }
    // The till has moved to another location since, which its account may use too.
    let moved = s
        .gate
        .issue(A, OTHER_TILL, CASHIER, ROSTER, DEVICE)
        .unwrap()
        .0;
    let (status, answer) =
        discard(&s, owner(A, false), Some(&moved), discarded("moved-key-01")).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let state = last(&pool).await.4;
    assert_eq!(
        (&state["actor_state"], &state["claimed_by"]),
        (&json!("unproven"), &json!("Cashier"))
    );
    // The till clock is an hour behind, so Discard reads as before the sign-in.
    let behind = (chrono::Utc::now() - chrono::Duration::hours(1)).to_rfc3339();
    let body = with(discarded("behind-key-01"), "discarded_at", behind);
    let (status, answer) = discard(&s, till(), Some(&token), body).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let (_, who, _, _, state) = last(&pool).await;
    assert_eq!((who, state.get("actor_state")), (CASHIER, None));
    // Discarded while signed in, sent after the sign-in ended: still proven.
    let then = (chrono::Utc::now() - chrono::Duration::hours(2)).to_rfc3339();
    let body = with(discarded("late-discard-01"), "discarded_at", then);
    let (status, answer) = discard(&s, till(), Some(&ended), body).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let (_, who, _, _, state) = last(&pool).await;
    assert_eq!(who, CASHIER);
    assert!(state.get("actor_state").is_none());

    // Nothing is written without a sign-in this server gave for this location, by an account
    // without access to it, or for a location of another business.
    let kept = history(&pool, A).await.len();
    let forged = service(&pool, "another-secret")
        .gate
        .issue(A, TILL, CASHIER, ROSTER, DEVICE)
        .unwrap()
        .0;
    let abroad = s.gate.issue(B, TILL, CASHIER, ROSTER, DEVICE).unwrap().0;
    let foreign = s.gate.issue(A, B_TILL, CASHIER, ROSTER, DEVICE).unwrap().0;
    let body = || discarded("refused-key-01");
    let b_till = with(body(), "branch_id", B_TILL.to_string());
    for (who, user, token, body, expected) in [
        ("no token", till(), None, body(), StatusCode::UNAUTHORIZED),
        (
            "forged",
            till(),
            Some(&forged),
            body(),
            StatusCode::UNAUTHORIZED,
        ),
        (
            "sign-in of another business",
            till(),
            Some(&abroad),
            body(),
            StatusCode::UNAUTHORIZED,
        ),
        (
            "account of another location",
            member(A, DEVICE, &["pos:register:use"], OTHER_TILL),
            Some(&token),
            body(),
            StatusCode::FORBIDDEN,
        ),
        (
            "other business",
            owner(A, false),
            Some(&foreign),
            b_till,
            StatusCode::NOT_FOUND,
        ),
        (
            "no key",
            till(),
            Some(&token),
            with(body(), "client_key", ""),
            StatusCode::BAD_REQUEST,
        ),
        (
            "no such kind",
            till(),
            Some(&token),
            with(body(), "use_kind", "sold"),
            StatusCode::BAD_REQUEST,
        ),
        (
            "no time",
            till(),
            Some(&token),
            with(body(), "discarded_at", "soon"),
            StatusCode::BAD_REQUEST,
        ),
    ] {
        let (status, answer) = discard(&s, user, token.map(String::as_str), body).await;
        assert_eq!(status, expected, "{who}: {answer}");
    }
    assert_eq!(history(&pool, A).await.len(), kept);
    assert!(history(&pool, B).await.is_empty());
}

/// A sign-in that was signed out proves nobody any more, as for every other PIN request.
#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn stock_discard_after_the_sign_out_is_kept_under_the_account() {
    let _serial = SERIAL.lock().await;
    let pool = shop(true).await;
    let s = service(&pool, SECRET);
    let issue = || s.gate.issue(A, TILL, CASHIER, ROSTER, DEVICE).unwrap().0;
    let (left, stayed) = (issue(), issue());
    let sign_in = s.gate.sign_in(&left, A, DEVICE).ok().unwrap();
    let sign_out = |business: i64| {
        sqlx::query(
            "INSERT INTO pos_audit_log(business_id,branch_id,employee_id,action,entity_type,details,history_key)
             VALUES(?,?,?,'people.signed_out','pos_user','{}',?)",
        )
        .bind(business)
        .bind(TILL)
        .bind(CASHIER)
        .bind(sign_in.history_key("people.signed_out", DEVICE))
        .execute(&pool)
    };
    // The same key in another business ends nothing here.
    sign_out(B).await.unwrap();
    let send = |token: String, key: &'static str| {
        let s = s.clone();
        async move { discard(&s, till(), Some(&token), discarded(key)).await }
    };
    assert_eq!(send(left.clone(), "signed-in-01").await.0, StatusCode::OK);
    assert_eq!(last(&pool).await.1, CASHIER);

    sign_out(A).await.unwrap();
    let (status, answer) = send(left, "signed-out-01").await;
    assert_eq!(
        (status, &answer["recorded"]),
        (StatusCode::OK, &json!(true))
    );
    let (_, who, _, _, state) = last(&pool).await;
    assert_eq!(who, DEVICE);
    assert_eq!(state["actor_state"], "unproven");
    assert_eq!(state["claimed_by"], "Cashier");
    // Another sign-in of the same person still counts.
    assert_eq!(send(stayed.clone(), "signed-in-02").await.0, StatusCode::OK);
    let (_, who, _, _, state) = last(&pool).await;
    assert_eq!((who, state.get("actor_state")), (CASHIER, None));

    // Whether it was signed out cannot be read: the line is kept, and claims no proof.
    let unreadable =
        MySqlPool::connect_lazy(&std::env::var("ONION_TEST_DATABASE_URL").unwrap()).unwrap();
    unreadable.close().await;
    let mut s = service(&pool, SECRET);
    Arc::get_mut(&mut s).unwrap().gate =
        Arc::new(Gate::new(SECRET, Arc::new(Access)).with_history(unreadable));
    let (status, _) = discard(&s, till(), Some(&stayed), discarded("unreadable-01")).await;
    assert_eq!(status, StatusCode::OK);
    let (_, who, _, _, state) = last(&pool).await;
    assert_eq!((who, &state["actor_state"]), (DEVICE, &json!("unproven")));
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn stock_discard_of_an_entry_the_server_holds_says_so_only_in_history() {
    let _serial = SERIAL.lock().await;
    let pool = shop(true).await;
    let s = service(&pool, SECRET);
    let token = s.gate.issue(A, TILL, CASHIER, ROSTER, DEVICE).unwrap().0;
    let send = |body: Value| discard(&s, till(), Some(&token), body);
    for key in ["held-key-0001", "held-key-0002"] {
        let (status, answer) =
            waste(&s, till(), Some(&token), entry("waste", FLOUR, 1.5, key)).await;
        assert_eq!(status, StatusCode::OK, "{answer}");
    }

    let held = send(discarded("held-key-0001")).await;
    let state = last(&pool).await.4;
    assert_eq!(state["entry_state"], "recorded");
    let id: i64 =
        sqlx::query_scalar("SELECT id FROM pos_stock_uses WHERE client_key='held-key-0001'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(state["stock_use_id"], id);
    // The till hears the same for a key the server never saw.
    assert_eq!(held, send(discarded("held-key-0003")).await);
    assert!(last(&pool).await.4.get("entry_state").is_none());
    // Another product under the same key is not that entry.
    let other = with(discarded("held-key-0002"), "product_id", CAKE.to_string());
    assert_eq!(send(other).await.0, StatusCode::OK);
    assert!(last(&pool).await.4.get("entry_state").is_none());

    // What the till sends is never a reason to lose the line: a deleted product, long text, a
    // clock that runs ahead.
    let ahead = (chrono::Utc::now() + chrono::Duration::days(1)).to_rfc3339();
    let mut odd = with(discarded("held-key-0004"), "product_id", "99999999");
    odd["refusal"] = json!("é".repeat(400));
    odd["reason"] = json!("r".repeat(400));
    odd["note"] = json!("n".repeat(2000));
    odd["discarded_at"] = json!(ahead);
    let (status, answer) = send(odd).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let (_, who, reason, note, state) = last(&pool).await;
    assert_eq!((who, reason.len(), note.len()), (CASHIER, 255, 1000));
    assert_eq!(state["refusal"].as_str().unwrap().chars().count(), 255);
    assert!(state.get("name").is_none());
    assert!(state["discarded_at"].as_str().unwrap() < ahead.as_str());
    assert_eq!(on_hand(&pool, A, FLOUR).await.unwrap(), 97.0);
}

/// The first send is still writing the entry: neither a retry nor a discard may take it for new.
#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn stock_entry_still_being_written_is_not_called_new() {
    let _serial = SERIAL.lock().await;
    let pool = shop(true).await;
    let s = service(&pool, SECRET);
    let token = s.gate.issue(A, TILL, CASHIER, ROSTER, DEVICE).unwrap().0;
    let body = || {
        let mut body = discarded("writing-key-01");
        body["from_register"] = json!(true);
        body
    };
    let made = chrono::DateTime::parse_from_rfc3339(body()["occurred_at"].as_str().unwrap())
        .unwrap()
        .naive_utc();
    let entry = with(body(), "occurred_at", made.and_utc().to_rfc3339());

    let mut first = pool.begin().await.unwrap();
    sqlx::query(
        "INSERT INTO pos_stock_uses(business_id,client_key,use_kind,location_id,product_id,quantity,reason,actor_id,actor_verified,recorded_by,occurred_at,movement_id)
         VALUES(?,'writing-key-01','waste',?,?,1.5,'expired',?,TRUE,?,?,4471)",
    )
    .bind(A)
    .bind(TILL)
    .bind(FLOUR)
    .bind(CASHIER)
    .bind(DEVICE)
    .bind(made)
    .execute(&mut *first)
    .await
    .unwrap();
    // The PIN sign-in belongs to another account, so the retry only asks for the first answer.
    let other = || member(A, OTHER_DEVICE, &[], TILL);
    let (status, _) = waste(&s, other(), Some(&token), entry.clone()).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    let (status, _) = discard(&s, till(), Some(&token), body()).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert!(history(&pool, A).await.is_empty());

    first.commit().await.unwrap();
    let (status, answer) = waste(&s, other(), Some(&token), entry).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert_eq!(
        (&answer["duplicate"], &answer["movement_id"]),
        (&json!(true), &json!("4471"))
    );
    let (status, answer) = discard(&s, till(), Some(&token), body()).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert_eq!(last(&pool).await.4["entry_state"], "recorded");
}
