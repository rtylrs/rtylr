use super::{
    goods_tests::{
        businesses, cashier, cleanup, count, enter, insert, item, order, ordered, product, seed,
        stock, supplier, till, SERIAL,
    },
    safe_tests::{actor, register},
    *,
};
use onion_finance_accounts::infrastructure::register::RegisterEntrySubscriber;
use onion_platform::eventbus::{Event, EventSubscriber};
use onion_pos_sessions::{application::SessionsService, infrastructure::SqlxSessionRepository};
use serde_json::{json, Value};
use sqlx::{mysql::MySqlPoolOptions, MySqlPool};

struct Tenant;

#[async_trait::async_trait]
impl onion_platform::tenant::TenantResolver for Tenant {
    async fn resolve_business_id(&self, business_id: i64, _: i64) -> Result<i64, String> {
        Ok(business_id)
    }
}

/// Clears what a delivery leaves outside the Register: bills and the journal.
async fn clear(pool: &MySqlPool, base: i64) -> sqlx::Result<()> {
    for business in businesses(base) {
        for sql in [
            "DELETE l FROM finance_journal_lines l JOIN finance_journal_entries e ON e.id=l.entry_id WHERE e.business_id=?",
            "DELETE FROM finance_journal_entries WHERE business_id=?",
            "DELETE FROM finance_accounts WHERE business_id=?",
            "DELETE FROM finance_bills WHERE business_id=?",
            "DELETE FROM cdn_files WHERE business_id=?",
        ] {
            sqlx::query(sql).bind(business).execute(pool).await?;
        }
    }
    cleanup(pool, base).await
}

async fn connect() -> sqlx::Result<MySqlPool> {
    MySqlPoolOptions::new()
        .max_connections(6)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
}

fn delivery(fields: Value) -> Value {
    let mut data = json!({"type": "delivery_on_account", "amount": 120.5});
    for (field, value) in fields.as_object().unwrap() {
        data[field] = value.clone();
    }
    data
}

/// The bill a delivery opened: supplier, name, amount, currency, due date,
/// status, reference and description.
type Bill = (
    Option<i64>,
    String,
    String,
    String,
    String,
    String,
    Option<String>,
    String,
);

async fn bill(pool: &MySqlPool, business: i64, entry: &Value) -> Bill {
    sqlx::query_as(
        "SELECT supplier_id,supplier_name,CAST(amount AS CHAR),currency,CAST(due_date AS CHAR),
                CAST(status AS CHAR),reference,COALESCE(description,'')
         FROM finance_bills WHERE business_id=? AND source_type='pos_register_entry' AND source_id=? AND id=?",
    )
    .bind(business)
    .bind(entry["id"].as_str().unwrap().parse::<i64>().unwrap())
    .bind(entry["bill_id"].as_str().unwrap().parse::<i64>().unwrap())
    .fetch_one(pool)
    .await
    .unwrap()
}

/// The entry's day in the business's time zone (UTC here), plus `days`.
async fn due(pool: &MySqlPool, business: i64, entry: &Value, days: i64) -> String {
    sqlx::query_scalar(
        "SELECT CAST(DATE_ADD(DATE(COALESCE(occurred_at,created_at)), INTERVAL ? DAY) AS CHAR)
         FROM pos_cash_movements WHERE business_id=? AND id=?",
    )
    .bind(days)
    .bind(business)
    .bind(entry["id"].as_str().unwrap().parse::<i64>().unwrap())
    .fetch_one(pool)
    .await
    .unwrap()
}

/// Posts the entry's Finance fact the way the outbox consumer does.
async fn post(pool: &MySqlPool, business: i64, entry: &Value) -> Vec<(String, String, String)> {
    let id = entry["id"].as_str().unwrap().parse::<i64>().unwrap();
    let payload: String = sqlx::query_scalar(
        "SELECT CAST(payload AS CHAR) FROM pos_outbox WHERE business_id=? AND subject_type='pos_register_entry' AND subject_id=?",
    )
    .bind(business)
    .bind(id)
    .fetch_one(pool)
    .await
    .unwrap();
    let subscriber = RegisterEntrySubscriber::new(
        pool.clone(),
        Arc::new(onion_platform::backplane::Backplane::from_env().unwrap()),
    );
    let fact = Event {
        id: id as u64,
        business_id: business,
        event_type: "pos_register_entry_recorded".into(),
        subject_type: "pos_register_entry".into(),
        subject_id: id,
        occurred_at: chrono::NaiveDateTime::default(),
        payload,
        dedupe_key: format!("pos_register_entry_recorded:pos_register_entry:{id}"),
    };
    // Delivered twice, as an outbox may.
    subscriber.dispatch_event(&fact).await.unwrap();
    subscriber.dispatch_event(&fact).await.unwrap();
    sqlx::query_as(
        "SELECT a.code,CAST(l.debit AS CHAR),CAST(l.credit AS CHAR)
         FROM finance_journal_entries e JOIN finance_journal_lines l ON l.entry_id=e.id
         JOIN finance_accounts a ON a.id=l.account_id AND a.business_id=e.business_id
         WHERE e.business_id=? AND e.source_type='pos_register_entry' AND e.source_id=?
         ORDER BY l.debit DESC",
    )
    .bind(business)
    .bind(id)
    .fetch_all(pool)
    .await
    .unwrap()
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn a_delivery_on_account_opens_one_bill_and_leaves_the_drawer() -> sqlx::Result<()> {
    let _serial = SERIAL.lock().await;
    const BASE: i64 = 99_347_000;
    let [biz_n, biz_s, _] = businesses(BASE);
    let pool = connect().await?;
    clear(&pool, BASE).await?;
    seed(&pool, BASE).await?;
    let service = register(pool.clone());
    let (north, session, _) = till(biz_n);
    let owner = || actor(biz_n, true, false, None);
    let dairy = supplier(&pool, biz_n, "Dairy").await?;
    let milk = product(&pool, biz_n, "Milk", false).await?;
    let sessions = SessionsService::new(
        Arc::new(SqlxSessionRepository::new(pool.clone())),
        Arc::new(Tenant),
    );
    let drawer = || async {
        sessions
            .cash(biz_n, &owner(), session)
            .await
            .unwrap()
            .expected_cents()
    };
    let before = drawer().await;

    let fields = || {
        delivery(json!({
            "supplier_id": dairy.to_string(), "supplier_name": "Dairy",
            "reference_number": "INV-77", "description": "Milk crates",
            "items": [item(milk, "4")],
        }))
    };
    let first = enter(&service, owner(), biz_n, "deliver-01", fields())
        .await
        .unwrap();
    let entry = &first["entry"];
    assert_ne!(first["duplicate"], true);
    assert_eq!(
        (
            entry["from_place"].as_str(),
            entry["to_place"].as_str(),
            entry["payment_method"].as_str()
        ),
        (Some("payable"), Some("outside"), Some("on_account"))
    );
    assert_eq!(entry["items"][0]["quantity"], "4.000");
    let opened = bill(&pool, biz_n, entry).await;
    assert_eq!(
        opened,
        (
            Some(dairy),
            "Dairy".into(),
            "120.50".into(),
            "USD".into(),
            due(&pool, biz_n, entry, 30).await,
            "pending".into(),
            Some("INV-77".into()),
            opened.7.clone(),
        )
    );
    assert!(opened.7.contains("INV-77"), "{}", opened.7);
    assert!(opened.7.contains("Milk crates"), "{}", opened.7);

    // A retry is the same entry and bill; nothing is added twice.
    let again = enter(&service, owner(), biz_n, "deliver-01", fields())
        .await
        .unwrap();
    assert_eq!(again["duplicate"], true);
    assert_eq!(again["entry"]["bill_id"], entry["bill_id"]);
    assert_eq!(
        count(
            &pool,
            "SELECT COUNT(*) FROM finance_bills WHERE business_id=?",
            biz_n
        )
        .await,
        1
    );
    assert_eq!(stock(&pool, biz_n, north, milk).await, "4.000");

    // The same entry sent twice at once, by supplier id alone so no name lock
    // orders them, still makes one entry, one bill, one link and one fact. An
    // amount near the most an entry takes keeps its cents on the bill.
    let mut open = Vec::new();
    for _ in 0..6 {
        open.push(pool.acquire().await?);
    }
    drop(open);
    let large = || delivery(json!({"supplier_id": dairy.to_string(), "amount": 9876543210987.65}));
    let (first, second) = tokio::join!(
        enter(&service, owner(), biz_n, "racing-001", large()),
        enter(&service, owner(), biz_n, "racing-001", large()),
    );
    let (first, second) = (first.unwrap(), second.unwrap());
    let mut duplicates = [
        first["duplicate"].as_bool().unwrap_or(false),
        second["duplicate"].as_bool().unwrap_or(false),
    ];
    duplicates.sort();
    assert_eq!(duplicates, [false, true]);
    assert!(first["entry"]["bill_id"].is_string());
    assert_eq!(first["entry"]["bill_id"], second["entry"]["bill_id"]);
    for (sql, expected) in [
        ("SELECT COUNT(*) FROM pos_cash_movements WHERE business_id=? AND client_entry_id='racing-001'", 1),
        ("SELECT COUNT(*) FROM finance_bills b JOIN pos_cash_movements m ON m.business_id=b.business_id AND m.id=b.source_id
          WHERE b.business_id=? AND b.source_type='pos_register_entry' AND m.client_entry_id='racing-001'", 1),
        ("SELECT COUNT(*) FROM pos_register_entry_links k JOIN pos_cash_movements m ON m.business_id=k.business_id AND m.id=k.entry_id
          WHERE k.business_id=? AND k.kind='finance_bill' AND m.client_entry_id='racing-001'", 1),
        ("SELECT COUNT(*) FROM pos_outbox o JOIN pos_cash_movements m ON m.business_id=o.business_id AND m.id=o.subject_id
          WHERE o.business_id=? AND o.subject_type='pos_register_entry' AND m.client_entry_id='racing-001'", 1),
    ] {
        assert_eq!(count(&pool, sql, biz_n).await, expected, "{sql}");
    }
    assert_eq!(
        bill(&pool, biz_n, &first["entry"]).await.2,
        "9876543210987.65"
    );

    // No cash moved: the drawer expects what it did, and the bill, not an
    // expense, is the Finance record.
    assert_eq!(drawer().await, before);
    assert_eq!(
        count(
            &pool,
            "SELECT COUNT(*) FROM finance_expenses WHERE business_id=?",
            biz_n
        )
        .await,
        0
    );
    let history: Option<String> = sqlx::query_scalar(
        "SELECT CAST(JSON_UNQUOTE(JSON_EXTRACT(after_state,'$.bill_id')) AS CHAR) FROM pos_audit_log
         WHERE business_id=? AND action='register.entry.recorded' AND entity_id=?",
    )
    .bind(biz_n)
    .bind(entry["id"].as_str().unwrap())
    .fetch_one(&pool)
    .await?;
    assert_eq!(history.as_deref(), entry["bill_id"].as_str());

    // The journal owes the supplier: Dr 6000, Cr 2000, once.
    assert_eq!(
        post(&pool, biz_n, entry).await,
        vec![
            ("6000".into(), "120.500".into(), "0.000".into()),
            ("2000".into(), "0.000".into(), "120.500".into()),
        ]
    );
    let accounts: (String, String) = sqlx::query_as(
        "SELECT name,CAST(type AS CHAR) FROM finance_accounts WHERE business_id=? AND code='2000'",
    )
    .bind(biz_n)
    .fetch_one(&pool)
    .await?;
    assert_eq!(accounts, ("Accounts payable".into(), "liability".into()));

    // The other business sees none of it.
    assert_eq!(
        count(
            &pool,
            "SELECT COUNT(*) FROM finance_bills WHERE business_id=?",
            biz_s
        )
        .await,
        0
    );
    clear(&pool, BASE).await?;
    Ok(())
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn a_delivery_on_account_follows_its_due_date_supplier_and_rules() -> sqlx::Result<()> {
    let _serial = SERIAL.lock().await;
    const BASE: i64 = 99_348_000;
    let [biz_n, biz_s, biz_d] = businesses(BASE);
    let pool = connect().await?;
    clear(&pool, BASE).await?;
    seed(&pool, BASE).await?;
    let mut service = register(pool.clone());
    Arc::get_mut(&mut service).unwrap().files.base = "https://api.voxire.test".into();
    let (north, _, _) = till(biz_n);
    let owner = || actor(biz_n, true, false, None);
    let terms = insert(
        &pool,
        "INSERT INTO erp_suppliers (owner_id,business_id,name,payment_terms,is_active) VALUES (?,?,'Bakery','Net 15',TRUE)",
        &[json!(biz_n), json!(biz_n)],
    )
    .await?;
    let foreign = supplier(&pool, biz_s, "Fresh Farm").await?;

    // The due date the cashier set wins; else the supplier's terms, counted
    // from the entry's day.
    let set = enter(
        &service,
        owner(),
        biz_n,
        "due-set-01",
        delivery(
            json!({"supplier_id": terms.to_string(), "supplier_name": "Bakery", "due_date": "2027-02-01"}),
        ),
    )
    .await
    .unwrap();
    assert_eq!(bill(&pool, biz_n, &set["entry"]).await.4, "2027-02-01");
    let net = enter(
        &service,
        owner(),
        biz_n,
        "due-net-01",
        delivery(json!({"supplier_id": terms.to_string(), "supplier_name": "Bakery", "occurred_at": "2026-12-01T10:00:00Z"})),
    )
    .await
    .unwrap();
    assert_eq!(bill(&pool, biz_n, &net["entry"]).await.4, "2026-12-16");
    // A set date out of range is moved to a year and a day on, not refused:
    // the entry may have been made offline.
    let far = enter(
        &service,
        owner(),
        biz_n,
        "due-far-01",
        delivery(json!({"supplier_id": terms.to_string(), "supplier_name": "Bakery", "occurred_at": "2026-12-01T10:00:00Z", "due_date": "9999-12-31"})),
    )
    .await
    .unwrap();
    assert_eq!(bill(&pool, biz_n, &far["entry"]).await.4, "2027-12-02");

    // The bill names the purchase order its goods counted against, and leaves
    // off one the goods skipped as another supplier's.
    let bread = product(&pool, biz_n, "Bread", false).await?;
    let mill = supplier(&pool, biz_n, "Mill").await?;
    let bill_order = |entry: Value| {
        let pool = pool.clone();
        async move {
            sqlx::query_scalar::<_, Option<i64>>(
                "SELECT purchase_order_id FROM finance_bills WHERE business_id=? AND id=?",
            )
            .bind(biz_n)
            .bind(entry["bill_id"].as_str().unwrap().parse::<i64>().unwrap())
            .fetch_one(&pool)
            .await
            .unwrap()
        }
    };
    let (own_po, own_lines) =
        order(&pool, biz_n, terms, "sent", None, &[(bread, "5", "2.00")]).await?;
    let counted = enter(
        &service,
        owner(),
        biz_n,
        "po-own-01",
        delivery(json!({"supplier_id": terms.to_string(), "supplier_name": "Bakery", "purchase_order_id": own_po.to_string(), "items": [ordered(bread, "2", own_lines[0])]})),
    )
    .await
    .unwrap();
    assert_eq!(bill_order(counted["entry"].clone()).await, Some(own_po));
    let (mill_po, mill_lines) =
        order(&pool, biz_n, mill, "sent", None, &[(bread, "5", "2.00")]).await?;
    let skipped = enter(
        &service,
        owner(),
        biz_n,
        "po-mill-01",
        delivery(json!({"supplier_id": terms.to_string(), "supplier_name": "Bakery", "purchase_order_id": mill_po.to_string(), "items": [ordered(bread, "2", mill_lines[0])]})),
    )
    .await
    .unwrap();
    assert_eq!(skipped["entry"]["purchase_order_id"], mill_po.to_string());
    assert_eq!(bill_order(skipped["entry"].clone()).await, None);

    // Another business's supplier is ignored: the typed name is this
    // business's own supplier, added once.
    let typed = enter(
        &service,
        owner(),
        biz_n,
        "foreign-01",
        delivery(json!({"supplier_id": foreign.to_string(), "supplier_name": "Fresh Farm"})),
    )
    .await
    .unwrap();
    let typed_bill = bill(&pool, biz_n, &typed["entry"]).await;
    assert_ne!(typed_bill.0, Some(foreign));
    assert_eq!(typed_bill.1, "Fresh Farm");
    let own: i64 = sqlx::query_scalar(
        "SELECT id FROM erp_suppliers WHERE business_id=? AND name='Fresh Farm'",
    )
    .bind(biz_n)
    .fetch_one(&pool)
    .await?;
    assert_eq!(typed_bill.0, Some(own));
    assert_eq!(typed_bill.4, due(&pool, biz_n, &typed["entry"], 30).await);

    // Another business's supplier and no name: the entry is kept, since it
    // may have been made offline, and History flags its bill, which has no
    // supplier to pay from the till.
    let unnamed = enter(
        &service,
        owner(),
        biz_n,
        "foreign-02",
        delivery(json!({"supplier_id": foreign.to_string()})),
    )
    .await
    .unwrap();
    let unnamed_bill = bill(&pool, biz_n, &unnamed["entry"]).await;
    assert_eq!((unnamed_bill.0, unnamed_bill.1.as_str()), (None, ""));
    let flagged: Option<String> = sqlx::query_scalar(
        "SELECT reason FROM pos_audit_log WHERE business_id=? AND action='register.entry.bill_flagged' AND entity_id=?",
    )
    .bind(biz_n)
    .bind(unnamed["entry"]["id"].as_str().unwrap())
    .fetch_optional(&pool)
    .await?;
    assert_eq!(flagged.as_deref(), Some("bill_without_supplier"));
    let unflagged: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM pos_audit_log WHERE business_id=? AND action='register.entry.bill_flagged' AND entity_id=?",
    )
    .bind(biz_n)
    .bind(typed["entry"]["id"].as_str().unwrap())
    .fetch_one(&pool)
    .await?;
    assert_eq!(unflagged, 0);

    // Refused before anything is written: a third decimal, no supplier, a
    // method other than on account, a due date on another type or not a
    // date, and a business without the Register.
    let named = || json!({"supplier_name": "Bakery"});
    for (key, business, fields, status) in [
        (
            "cents-0001",
            biz_n,
            delivery(json!({"supplier_name": "Bakery", "amount": 10.125})),
            StatusCode::BAD_REQUEST,
        ),
        (
            "nobody-001",
            biz_n,
            delivery(json!({})),
            StatusCode::BAD_REQUEST,
        ),
        (
            "method-001",
            biz_n,
            delivery(json!({"supplier_name": "Bakery", "payment_method": "cash"})),
            StatusCode::BAD_REQUEST,
        ),
        (
            "expdue-001",
            biz_n,
            json!({"supplier_name": "Bakery", "due_date": "2027-02-01"}),
            StatusCode::BAD_REQUEST,
        ),
        (
            "baddue-001",
            biz_n,
            delivery(json!({"supplier_name": "Bakery", "due_date": "2027-02-30"})),
            StatusCode::BAD_REQUEST,
        ),
        ("dark-00001", biz_d, delivery(named()), StatusCode::CONFLICT),
    ] {
        let user = actor(business, true, false, None);
        assert_eq!(
            enter(&service, user, business, key, fields).await,
            Err(status),
            "{key}"
        );
    }
    for business in [biz_n, biz_d] {
        assert_eq!(
            count(
                &pool,
                "SELECT COUNT(*) FROM pos_cash_movements WHERE business_id=? AND client_entry_id IN ('cents-0001','nobody-001','method-001','expdue-001','baddue-001','dark-00001')",
                business
            )
            .await,
            0
        );
    }
    assert_eq!(
        count(
            &pool,
            "SELECT COUNT(*) FROM finance_bills WHERE business_id=?",
            biz_d
        )
        .await,
        0
    );

    // Who may record one: the owner (above), an admin and a cashier with
    // "Use the Register"; a member without it may not.
    assert_eq!(
        enter(
            &service,
            actor(biz_n, false, false, None),
            biz_n,
            "member-001",
            delivery(named())
        )
        .await,
        Err(StatusCode::FORBIDDEN)
    );
    for (key, user) in [
        ("admin-0001", actor(biz_n, false, true, None)),
        ("cashier-01", cashier(biz_n, north)),
    ] {
        let response = enter(&service, user, biz_n, key, delivery(named()))
            .await
            .unwrap();
        assert!(response["entry"]["bill_id"].is_string(), "{key}");
    }
    assert_eq!(
        count(
            &pool,
            "SELECT COUNT(*) FROM finance_bills WHERE business_id=?",
            biz_n
        )
        .await,
        9
    );

    // The invoice photo taken after the entry reaches its bill.
    let uuid = "7d2c1f8e-4b6a-4c3d-9e2f-1a2b3c4d5e6f";
    sqlx::query(
        "INSERT INTO cdn_files (file_uuid,business_id,is_public,storage_key,mime_type,size,original_filename)
         VALUES (?,?,TRUE,?,'image/jpeg',1,'invoice.jpg')",
    )
    .bind(uuid)
    .bind(biz_n)
    .bind(format!("test/{uuid}"))
    .execute(&pool)
    .await?;
    let photo = format!("https://api.voxire.test/files/{uuid}");
    let request = Request::new(axum::body::Body::from(
        json!({
            "id": set["entry"]["id"], "branch_id": north.to_string(), "attachment_url": photo,
        })
        .to_string(),
    ));
    receipt::attach(State(service.clone()), Extension(owner()), request)
        .await
        .map_err(|error| sqlx::Error::Protocol(error.status().to_string()))?;
    let attached: Option<String> = sqlx::query_scalar(
        "SELECT attachment_url FROM finance_bills WHERE business_id=? AND source_id=?",
    )
    .bind(biz_n)
    .bind(set["entry"]["id"].as_str().unwrap())
    .fetch_one(&pool)
    .await?;
    assert_eq!(attached, Some(photo));
    clear(&pool, BASE).await?;
    Ok(())
}
