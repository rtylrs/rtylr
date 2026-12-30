use super::{adjustments, checkout, create, reads, resume};
use crate::domain::resume::{Edit, Failure, Line, Refusal};
use sqlx::{MySqlConnection, MySqlPool};

const BUSINESS: i64 = 8_201;
const OTHER: i64 = 8_202;

async fn pool() -> MySqlPool {
    sqlx::mysql::MySqlPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap()
}

/// A small menu whose ids are `own` higher. Tests that run at the same time each give their own
/// number: rows under the same id wait for each other, and MySQL may end that as a deadlock.
async fn menu(conn: &mut MySqlConnection, own: i64) -> sqlx::Result<()> {
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "SET @own={own};
         INSERT INTO erp_products(id,owner_id,business_id,name,sku,sale_price,tax_rate,is_active,is_supply) VALUES
         (82001001+@own,8201,8201,'Tea','T-1',4.50,11,TRUE,FALSE),(82001002+@own,8201,8201,'Cake',NULL,7.25,0,TRUE,FALSE),
         (82001003+@own,8201,8201,'Retired',NULL,1,0,FALSE,FALSE),(82001004+@own,8201,8201,'Beans',NULL,1,0,TRUE,TRUE),
         (82001005+@own,8202,8202,'Foreign',NULL,1,0,TRUE,FALSE);
         INSERT INTO pos_combos(id,owner_id,business_id,name,price,is_active) VALUES
         (82002001+@own,8201,8201,'Breakfast',12,TRUE),(82002002+@own,8201,8201,'Old',1,FALSE),(82002003+@own,8202,8202,'Foreign',1,TRUE);
         INSERT INTO pos_modifiers(id,owner_id,business_id,name,price_delta) VALUES
         (82003001+@own,8201,8201,'Oat milk',0.75),(82003002+@own,8201,8201,'No sugar',-0.25),(82003003+@own,8202,8202,'Foreign',5),
         (82003004+@own,8201,8201,'Free cake',-9);",
    )))
    .execute(conn)
    .await
    .map(|_| ())
}

fn line(menu_item_id: i64, combo_id: i64, modifiers: &[i64]) -> Line {
    Line {
        menu_item_id,
        combo_id,
        modifier_ids: Some(modifiers.to_vec()),
        name: "untrusted".into(),
        sku: "untrusted".into(),
        quantity: 2.0,
        unit_price: 0.01,
        ..Default::default()
    }
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn sale_lines_are_priced_and_stored_in_order() -> sqlx::Result<()> {
    let pool = pool().await;
    let mut tx = pool.begin().await?;
    menu(&mut tx, 0).await?;
    let mut edit = Edit {
        items: vec![
            line(82_001_002, 0, &[]),
            line(82_001_001, 0, &[82_003_002, 82_003_001]),
            line(0, 82_002_001, &[82_003_001]),
            Line {
                notes: "it's \"hot\"".into(),
                quantity: 0.5,
                modifier_ids: None,
                ..line(82_001_001, 0, &[])
            },
        ],
        ..Default::default()
    };
    // More lines than one insert holds.
    edit.items
        .extend((0..resume::BATCH).map(|_| line(82_001_002, 0, &[])));
    assert!(
        resume::reprice(&mut tx, BUSINESS, resume::Discounter::Account(9), &mut edit)
            .await
            .is_ok()
    );
    assert!(resume::insert_lines(&mut tx, 82_004_001, &edit)
        .await
        .is_ok());
    type Stored = (
        Option<i64>,
        Option<i64>,
        String,
        Option<String>,
        String,
        String,
        String,
        String,
        Option<String>,
        String,
    );
    let rows = sqlx::query_as::<_, Stored>(
        "SELECT menu_item_id,combo_id,name,sku,CAST(quantity AS CHAR),CAST(unit_price AS CHAR),CAST(tax_rate AS CHAR),
         CAST(total AS CHAR),notes,CAST(modifiers AS CHAR) FROM pos_order_items WHERE order_id=82004001 ORDER BY id",
    )
    .fetch_all(&mut *tx)
    .await?;
    assert_eq!(rows.len(), 4 + resume::BATCH);
    let row = |product,
               combo,
               name: &str,
               sku: Option<&str>,
               amounts: [&str; 4],
               notes: Option<&str>,
               modifiers: &str| {
        let [quantity, price, tax, total] = amounts.map(String::from);
        (
            product,
            combo,
            name.to_owned(),
            sku.map(String::from),
            quantity,
            price,
            tax,
            total,
            notes.map(String::from),
            modifiers.to_owned(),
        )
    };
    let cake = row(
        Some(82_001_002),
        None,
        "Cake",
        None,
        ["2.000", "7.25", "0.00", "14.50"],
        None,
        "null",
    );
    assert_eq!(
        rows[..4],
        [
            cake.clone(),
            row(
                Some(82_001_001),
                None,
                "Tea",
                Some("T-1"),
                ["2.000", "5.00", "11.00", "11.10"],
                None,
                "[82003002, 82003001]",
            ),
            row(
                None,
                Some(82_002_001),
                "Breakfast",
                None,
                ["2.000", "12.75", "0.00", "25.50"],
                None,
                "[82003001]",
            ),
            row(
                Some(82_001_001),
                None,
                "Tea",
                Some("T-1"),
                ["0.500", "4.50", "11.00", "2.50"],
                Some("it's \"hot\""),
                "null",
            ),
        ]
    );
    assert!(rows[4..].iter().all(|r| *r == cake));
    tx.rollback().await
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn unavailable_items_are_reported_once_in_order() -> sqlx::Result<()> {
    let pool = pool().await;
    let mut tx = pool.begin().await?;
    menu(&mut tx, 10).await?;
    let mut edit = Edit {
        items: vec![
            line(82_001_015, 0, &[82_003_013]),
            line(82_001_013, 0, &[82_003_011, 82_003_011]),
            line(82_001_011, 0, &[82_003_011]),
            line(82_001_014, 0, &[82_003_019, 82_003_013]),
            line(82_001_015, 0, &[]),
            line(0, 82_002_013, &[]),
            line(0, 82_002_012, &[]),
            line(82_001_012, 0, &[82_003_014]),
        ],
        ..Default::default()
    };
    let Err(Failure::Prices(bad)) =
        resume::reprice(&mut tx, BUSINESS, resume::Discounter::Account(9), &mut edit).await
    else {
        panic!("unavailable items must be refused")
    };
    assert_eq!(
        bad.failing_menu_item_ids,
        [82_001_015, 82_001_013, 82_001_014, 82_001_012]
    );
    assert_eq!(bad.failing_combo_ids, [82_002_013, 82_002_012]);
    assert_eq!(
        bad.failing_modifier_ids,
        [82_003_013, 82_003_011, 82_003_019]
    );

    edit.items = vec![line(82_001_015, 0, &[]), line(82_001_011, 0, &[])];
    edit.items[1].discount_pct = 5.0;
    assert!(matches!(
        resume::reprice(&mut tx, BUSINESS, resume::Discounter::Account(9), &mut edit).await,
        Err(Failure::Discount)
    ));
    tx.rollback().await
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn line_discounts_follow_the_pin_users_own_settings() -> sqlx::Result<()> {
    let pool = pool().await;
    let mut tx = pool.begin().await?;
    menu(&mut tx, 20).await?;
    // The account (9) may discount up to 50% at 1; the PIN user (11) only up to
    // 10% at 1 (place 82006001), and not at all at 2 (place 82006002).
    sqlx::raw_sql(
        "INSERT INTO pos_users(id,owner_id,business_id,user_id,location_id,name,can_apply_discount,max_discount_pct,is_active) VALUES
         (82006000,8201,8201,9,1,'Owner',TRUE,50,TRUE),(82006001,8201,8201,11,1,'Sam',TRUE,10,TRUE),
         (82006002,8201,8201,11,2,'Sam',FALSE,0,TRUE);",
    )
    .execute(&mut *tx)
    .await?;
    let pin = |roster, location| {
        resume::Discounter::Pin(resume::Pin {
            roster,
            employee: 11,
            location,
        })
    };
    let account = resume::Discounter::Account(9);
    assert!(
        discounted(&mut tx, account, 40.).await.is_ok(),
        "no PIN: the account decides"
    );
    assert!(
        discounted(&mut tx, pin(82_006_001, 1), 10.).await.is_ok(),
        "within the PIN user's limit"
    );
    assert!(matches!(
        discounted(&mut tx, pin(82_006_001, 1), 40.).await,
        Err(Failure::Limit)
    ));
    assert!(matches!(
        discounted(&mut tx, pin(82_006_002, 2), 5.).await,
        Err(Failure::Discount)
    ));
    // A place read for another location, a token with no place, a place no longer active.
    for who in [pin(82_006_001, 2), resume::Discounter::Unplaced] {
        assert!(matches!(
            discounted(&mut tx, who, 5.).await,
            Err(Failure::Actor(Refusal::Roster))
        ));
    }
    sqlx::query("UPDATE pos_users SET is_active=FALSE WHERE id=82006001")
        .execute(&mut *tx)
        .await?;
    assert!(matches!(
        discounted(&mut tx, pin(82_006_001, 1), 5.).await,
        Err(Failure::Actor(Refusal::Roster))
    ));
    // Lines with no discount never ask.
    assert!(discounted(&mut tx, pin(82_006_001, 1), 0.).await.is_ok());
    tx.rollback().await
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn a_zero_limit_allows_no_line_discount_and_amounts_are_capped() -> sqlx::Result<()> {
    let pool = pool().await;
    let mut tx = pool.begin().await?;
    menu(&mut tx, 30).await?;
    // Two cakes at 7.25: a line of 14.50. The account (19) may take 50% off, the
    // PIN user (21) 10% at place 82006011, and the account 20 none: its limit is 0.
    sqlx::raw_sql(
        "INSERT INTO pos_users(id,owner_id,business_id,user_id,location_id,name,can_apply_discount,max_discount_pct,is_active) VALUES
         (82006010,8201,8201,19,1,'Owner',TRUE,50,TRUE),(82006011,8201,8201,21,1,'Sam',TRUE,10,TRUE),
         (82006013,8201,8201,20,1,'Zero',TRUE,0,TRUE);",
    )
    .execute(&mut *tx)
    .await?;
    let sam = resume::Discounter::Pin(resume::Pin {
        roster: 82_006_011,
        employee: 21,
        location: 1,
    });
    let account = resume::Discounter::Account(19);
    let zero = resume::Discounter::Account(20);
    let refused = |result: Result<(), Failure>, expected: &str| match result {
        Err(Failure::Setting(message)) => assert_eq!(message, expected),
        Err(Failure::Limit) => assert_eq!("limit", expected),
        Ok(()) => assert_eq!("ok", expected),
        Err(_) => panic!("unexpected refusal, expected {expected}"),
    };
    // A limit of 0 refuses percent and amount alike.
    refused(cut(&mut tx, zero, 5., 0.).await, resume::ZERO_LIMIT);
    refused(cut(&mut tx, zero, 0., 0.5).await, resume::ZERO_LIMIT);
    sqlx::query("UPDATE pos_users SET max_discount_pct=0 WHERE id=82006011")
        .execute(&mut *tx)
        .await?;
    refused(cut(&mut tx, sam, 0., 0.5).await, resume::ZERO_LIMIT);
    sqlx::query("UPDATE pos_users SET max_discount_pct=10 WHERE id=82006011")
        .execute(&mut *tx)
        .await?;
    // An amount counts against the limit at the line's real price, with its percent.
    refused(cut(&mut tx, account, 0., 7.25).await, "ok");
    refused(cut(&mut tx, account, 0., 7.30).await, "limit");
    refused(cut(&mut tx, sam, 0., 1.45).await, "ok");
    refused(cut(&mut tx, sam, 0., 1.50).await, "limit");
    refused(cut(&mut tx, sam, 5., 0.70).await, "ok");
    refused(cut(&mut tx, sam, 5., 1.).await, "limit");
    tx.rollback().await
}

/// One line of cake at location 1 with this discount, priced for `who`.
async fn discounted(
    conn: &mut MySqlConnection,
    who: resume::Discounter,
    pct: f64,
) -> Result<(), Failure> {
    cut(conn, who, pct, 0.).await
}

/// Two cakes (14.50) at location 1 with this percent and amount off, priced for `who`.
async fn cut(
    conn: &mut MySqlConnection,
    who: resume::Discounter,
    pct: f64,
    amount: f64,
) -> Result<(), Failure> {
    let cake =
        sqlx::query_scalar("SELECT id FROM erp_products WHERE business_id=? AND name='Cake'")
            .bind(BUSINESS)
            .fetch_one(&mut *conn)
            .await
            .unwrap();
    let mut edit = Edit {
        location_id: 1,
        items: vec![Line {
            discount_pct: pct,
            discount_amount: amount,
            ..line(cake, 0, &[])
        }],
        ..Default::default()
    };
    resume::reprice(conn, BUSINESS, who, &mut edit).await
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn split_moves_each_group_or_fails() -> sqlx::Result<()> {
    let pool = pool().await;
    let mut tx = pool.begin().await?;
    sqlx::raw_sql(
        "INSERT INTO pos_orders(id,owner_id,business_id,order_number,status,total,customer_phone) VALUES
         (82004001,8201,8201,'SPLIT-1','pending',30,'70111222'),(82004002,8201,8201,'SPLIT-2','pending',5,NULL);
         INSERT INTO pos_order_items(id,order_id,name,quantity,unit_price,tax_rate,total) VALUES
         (82005001,82004001,'A',1,10,10,11),(82005002,82004001,'B',2,5,0,10),(82005003,82004001,'C',1,9,0,9),
         (82005004,82004002,'D',1,5,0,5);",
    )
    .execute(&mut *tx)
    .await?;
    let groups = [vec![82_005_003, 82_005_001], vec![82_005_002]];
    let children = adjustments::split(&mut tx, BUSINESS, 82_004_001, &groups)
        .await
        .ok()
        .unwrap();
    for (child, items, total) in [
        (children[0], vec![82_005_001, 82_005_003], "20.00"),
        (children[1], vec![82_005_002], "10.00"),
    ] {
        let moved: Vec<i64> =
            sqlx::query_scalar("SELECT id FROM pos_order_items WHERE order_id=? ORDER BY id")
                .bind(child)
                .fetch_all(&mut *tx)
                .await?;
        assert_eq!(moved, items);
        // The phone tells the worker that a guest's menu order was counted at checkout.
        let stored: (String, Option<String>) =
            sqlx::query_as("SELECT CAST(total AS CHAR),customer_phone FROM pos_orders WHERE id=?")
                .bind(child)
                .fetch_one(&mut *tx)
                .await?;
        assert_eq!(stored, (total.into(), Some("70111222".into())));
    }
    let status: String = sqlx::query_scalar("SELECT status FROM pos_orders WHERE id=82004001")
        .fetch_one(&mut *tx)
        .await?;
    assert_eq!(status, "cancelled");
    // An item from another order must not be moved or counted.
    assert!(matches!(
        adjustments::split(
            &mut tx,
            BUSINESS,
            82_004_002,
            &[vec![82_005_004, 82_005_002]]
        )
        .await,
        Err(Failure::Internal)
    ));
    tx.rollback().await
}

async fn shadow(pool: &MySqlPool, tables: &[&str]) -> sqlx::Result<()> {
    for table in tables {
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "CREATE TEMPORARY TABLE test_{table} SELECT * FROM {table} LIMIT 0;
             ALTER TABLE test_{table} RENAME TO {table};"
        )))
        .execute(pool)
        .await?;
    }
    Ok(())
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn checkout_products_use_the_branch_menu_and_business_stock() -> sqlx::Result<()> {
    let pool = pool().await;
    shadow(
        &pool,
        &["erp_products", "stock_levels", "hub_menu_branch_items"],
    )
    .await?;
    sqlx::raw_sql(
        "INSERT INTO erp_products(id,owner_id,business_id,name,sale_price,tax_rate,stock_quantity,track_inventory,allow_backorder,is_active,is_supply) VALUES
         (1,8201,8201,'Tea',4,10,99,TRUE,FALSE,TRUE,FALSE),(2,8201,8201,'Cake',6,0,3,TRUE,FALSE,TRUE,FALSE),
         (3,8201,8201,'Hidden here',1,0,0,FALSE,FALSE,TRUE,FALSE),(4,8202,8202,'Foreign',1,0,0,FALSE,FALSE,TRUE,FALSE),
         (5,8201,8201,'Broken',-1,0,0,FALSE,FALSE,TRUE,FALSE);
         INSERT INTO stock_levels(owner_id,business_id,location_id,product_id,on_hand) VALUES
         (8201,8201,1,1,2),(8201,8201,2,1,5),(8202,8202,3,2,70);
         INSERT INTO hub_menu_branch_items(business_id,location_id,menu_item_id,is_visible,price_override,dietary_tags,allergens,media_urls,upsell_item_ids) VALUES
         (8201,0,1,TRUE,3,'[]','[]','[]','[]'),(8201,7,1,TRUE,2.5,'[]','[]','[]','[]'),(8202,7,2,FALSE,1,'[]','[]','[]','[]'),
         (8201,0,3,TRUE,NULL,'[]','[]','[]','[]'),(8201,7,3,FALSE,NULL,'[]','[]','[]','[]');",
    )
    .execute(&pool)
    .await?;
    let found = checkout::products(&pool, BUSINESS, 7, &[2, 1])
        .await?
        .unwrap();
    assert_eq!(found.len(), 2);
    assert_eq!(
        (found[&1].price, found[&1].tax, found[&1].available),
        (2.5, 10.0, Some(7.0))
    );
    assert_eq!((found[&2].price, found[&2].available), (6.0, Some(3.0)));
    let shared = checkout::products(&pool, BUSINESS, 0, &[1, 3])
        .await?
        .unwrap();
    assert_eq!(shared[&1].price, 3.0);
    assert_eq!(shared[&3].available, None);
    // Refusals follow the order of the basket.
    for refused in [&[1, 3][..], &[4], &[99, 5]] {
        assert!(checkout::products(&pool, BUSINESS, 7, refused)
            .await?
            .is_none());
    }
    assert!(checkout::products(&pool, BUSINESS, 7, &[5, 99])
        .await
        .is_err());
    assert!(checkout::products(&pool, OTHER, 7, &[2]).await?.is_none());
    Ok(())
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn order_pages_are_newest_first_with_their_items() -> sqlx::Result<()> {
    let pool = pool().await;
    shadow(&pool, &["pos_orders", "pos_order_items"]).await?;
    sqlx::raw_sql(
        "INSERT INTO pos_orders(id,owner_id,business_id,order_number,status,created_at) VALUES
         (1,8201,8201,'A','pending','2026-01-01 10:00:00'),(2,8201,8201,'B','pending','2026-01-03 10:00:00'),
         (3,8201,8201,'C','held','2026-01-03 10:00:00'),(4,8202,8202,'D','pending','2026-01-04 10:00:00');
         INSERT INTO pos_order_items(id,order_id,name,unit_price,total,created_at) VALUES
         (1,2,'second',1,1,'2026-01-03 10:01:00'),(2,2,'first',1,1,'2026-01-03 10:00:00'),(3,4,'foreign',1,1,NULL);",
    )
    .execute(&pool)
    .await?;
    let page = |page, status: &str| crate::domain::ListOrdersRequest {
        page,
        page_size: 2,
        status: status.into(),
        ..Default::default()
    };
    let first = reads::list(&pool, BUSINESS, &page(1, "")).await?;
    assert_eq!((first.total, first.has_more), (3, true));
    let ids = |orders: &[crate::domain::Order]| orders.iter().map(|o| o.id).collect::<Vec<_>>();
    assert_eq!(ids(&first.orders), [3, 2]);
    let names: Vec<_> = first.orders[1].items.iter().map(|i| &i.name).collect();
    assert_eq!(names, ["first", "second"]);
    let last = reads::list(&pool, BUSINESS, &page(2, "")).await?;
    assert_eq!((ids(&last.orders), last.has_more), (vec![1], false));
    let held = reads::list(&pool, BUSINESS, &page(1, "held")).await?;
    assert_eq!((ids(&held.orders), held.total), (vec![3], 1));
    assert!(matches!(
        reads::detail(&pool, BUSINESS, 4).await,
        Err(crate::domain::OrderError::Missing)
    ));
    assert_eq!(
        reads::detail(&pool, BUSINESS, 2)
            .await
            .ok()
            .unwrap()
            .items
            .len(),
        2
    );
    Ok(())
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn public_sale_lines_keep_basket_order() -> sqlx::Result<()> {
    use crate::domain::{PricedLine, PublicSale};
    let pool = pool().await;
    shadow(&pool, &["pos_order_items"]).await?;
    sqlx::raw_sql(
        "ALTER TABLE pos_order_items MODIFY id BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY",
    )
    .execute(&pool)
    .await?;
    let request = voxie_contracts::contracts::pos::orders::v1::types::CreatePublicOrderRequest {
        owner_id: BUSINESS,
        ..Default::default()
    };
    let line = |name: &str, notes: &str| PricedLine {
        menu_item_id: 7,
        name: name.into(),
        price: 1.255,
        tax_rate: 0.0,
        quantity: 3.0,
        notes: notes.into(),
    };
    let sale = PublicSale {
        request: &request,
        lines: vec![line("B", "no ice"), line("A", "")],
    };
    let (id, _) = create::insert_public(&pool, &sale).await?;
    let rows = sqlx::query_as::<_, (String, String, String, Option<String>, String)>(
        "SELECT name,CAST(unit_price AS CHAR),CAST(total AS CHAR),notes,status FROM pos_order_items WHERE order_id=? ORDER BY id",
    )
    .bind(id)
    .fetch_all(&pool)
    .await?;
    sqlx::query("DELETE FROM pos_orders WHERE business_id=? AND id=?")
        .bind(BUSINESS)
        .bind(id)
        .execute(&pool)
        .await?;
    let expected = |name: &str, notes: Option<&str>| {
        (
            name.to_owned(),
            format!("{:.2}", 1.255),
            format!("{:.2}", 1.255 * 3.0),
            notes.map(String::from),
            "pending".to_owned(),
        )
    };
    assert_eq!(rows, [expected("B", Some("no ice")), expected("A", None)]);
    Ok(())
}

struct NoTickets;
#[async_trait::async_trait]
impl crate::application::OrderObserver for NoTickets {
    async fn menu_ticket(&self, _: i64, _: i64, _: &str) -> Option<String> {
        None
    }
    async fn changed(&self, _: i64, _: i64) {}
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn a_payment_does_not_wait_for_stock_but_still_takes_it() -> sqlx::Result<()> {
    use std::time::Duration;
    let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap()).await?;
    let clean = "DELETE FROM pos_order_items WHERE order_id IN (82051001,82051002);
        DELETE FROM pos_orders WHERE business_id=8205; DELETE FROM pos_sessions WHERE business_id=8205;
        DELETE FROM pos_outbox WHERE business_id=8205; DELETE FROM platform_events WHERE business_id=8205;
        DELETE FROM stock_pos_sales WHERE business_id=8205; DELETE FROM stock_ledger WHERE business_id=8205;
        DELETE FROM stock_levels WHERE business_id=8205; DELETE FROM stock_locations WHERE business_id=8205;
        DELETE FROM erp_products WHERE business_id=8205; DELETE FROM pos_locations WHERE business_id=8205;";
    sqlx::raw_sql(clean).execute(&pool).await?;
    sqlx::raw_sql("INSERT INTO pos_locations(id,owner_id,business_id,name) VALUES (82050001,8205,8205,'Branch');
        INSERT INTO stock_locations(id,owner_id,business_id,name,source_table,source_id) VALUES (82050002,8205,8205,'Branch','pos_locations',82050001);
        INSERT INTO erp_products(id,owner_id,business_id,name,sale_price,is_active,track_inventory,stock_quantity) VALUES (82050003,8205,8205,'Tea',5,TRUE,TRUE,10);
        INSERT INTO stock_levels(owner_id,business_id,location_id,product_id,on_hand) VALUES (8205,8205,82050002,82050003,10);
        INSERT INTO pos_sessions(id,owner_id,business_id,staff_id,location_id,status) VALUES (82050004,8205,8205,1,82050001,'open');
        INSERT INTO pos_orders(id,owner_id,business_id,session_id,location_id,order_number,status,payment_status,total) VALUES (82051001,8205,8205,82050004,82050001,'A','pending','unpaid',10);
        INSERT INTO pos_order_items(order_id,menu_item_id,name,quantity,unit_price,total) VALUES (82051001,82050003,'Tea',2,5,10);")
        .execute(&pool).await?;
    let orders = crate::application::Orders {
        repository: std::sync::Arc::new(super::SqlOrders(pool.clone())),
        backplane: std::sync::Arc::new(onion_platform::backplane::Backplane::from_env().unwrap()),
    };
    let payment = crate::domain::cash::Payment {
        order_id: 82_051_001,
        payment_method: "cash".into(),
        amount_paid: Some(10.0),
        ..Default::default()
    };

    let scope = onion_platform::auth::PosLocationScope::Restricted(vec![82_050_001]);
    let request = crate::domain::settlement::PaymentRequest::Standard(&payment, &scope);

    // Someone is changing the product, so its stock cannot be taken yet.
    let mut busy = pool.begin().await?;
    sqlx::query("SELECT id FROM erp_products WHERE id=82050003 FOR UPDATE")
        .fetch_one(&mut *busy)
        .await?;
    let paid = tokio::time::timeout(
        Duration::from_secs(5),
        orders.pay(8205, 1, request, &NoTickets),
    )
    .await;
    assert!(matches!(paid, Ok(Ok(()))), "the payment waited for stock");
    let register: (String, i64) = sqlx::query_as(
        "SELECT CAST(total_sales AS CHAR),CAST(total_orders AS SIGNED) FROM pos_sessions WHERE id=82050004",
    )
    .fetch_one(&pool)
    .await?;
    assert!(
        register.0.starts_with("10") && register.1 == 1,
        "{register:?}"
    );
    let stock = || async {
        sqlx::query_scalar::<_, i64>(
            "SELECT CAST(on_hand AS SIGNED) FROM stock_levels WHERE business_id=8205",
        )
        .fetch_one(&pool)
        .await
    };
    assert_eq!(stock().await?, 10);

    busy.commit().await?;
    for _ in 0..100 {
        if stock().await? != 10 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(stock().await?, 8);
    assert!(orders.pay(8205, 1, request, &NoTickets).await.is_err());
    // Doing the work again, as the worker may, takes nothing more.
    super::delivery::deliver(&pool, 8205, 82_051_001).await?;
    assert_eq!(stock().await?, 8);
    sqlx::raw_sql(clean).execute(&pool).await?;
    Ok(())
}
