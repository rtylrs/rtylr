//! Where POS sales at a location take stock from (T-1212).

use super::*;
use onion_erp_stock_transfers::infrastructure::pos::{
    apply_payload, lookup_location, lookup_locations,
};
use onion_erp_warehouses::application::WarehouseRepository;
use onion_erp_warehouses::infrastructure::SqlxWarehouseRepository;
use sqlx::MySqlPool;

const CAFE: i64 = 7_410_003;
const NEIGHBOUR: i64 = 7_410_004;
const CROISSANT: i64 = 7_410_901;
const NEIGHBOUR_CROISSANT: i64 = 7_410_902;
const HAMRA_CAFE: i64 = 7_410_911;
const ROASTERY: i64 = 7_410_912;
const MAR_MIKHAEL: i64 = 7_410_913;
const CLOSED: i64 = 7_410_914;
const NEIGHBOUR_HAMRA: i64 = 7_410_915;

/// Every table a POS sale writes, children first.
const TABLES: [&str; 8] = [
    "stock_ledger",
    "stock_levels",
    "inventory_cost_layers",
    "erp_inventory_transactions",
    "stock_pos_sales",
    "stock_locations",
    "erp_warehouses",
    "erp_products",
];

async fn clean(pool: &MySqlPool) {
    for table in TABLES {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "DELETE FROM {table} WHERE business_id IN (?, ?)"
        )))
        .bind(CAFE)
        .bind(NEIGHBOUR)
        .execute(pool)
        .await
        .unwrap();
    }
}

async fn sell(pool: &MySqlPool, business: i64, order: i64, branch: i64, refund: bool) {
    let product = if business == CAFE {
        CROISSANT
    } else {
        NEIGHBOUR_CROISSANT
    };
    let payload =
        json!({"branch_id": branch, "items": [{"product_id": product, "quantity": 1}]}).to_string();
    let mut tx = pool.begin().await.unwrap();
    apply_payload(&mut tx, business, order, &payload, refund)
        .await
        .unwrap();
    tx.commit().await.unwrap();
}

/// Each ledger row of an order as (source table, source id, change).
async fn landed(pool: &MySqlPool, business: i64, order: i64) -> Vec<(String, i64, i64)> {
    sqlx::query_as(
        "SELECT l.source_table, CAST(l.source_id AS SIGNED), CAST(g.quantity_change AS SIGNED)
         FROM stock_ledger g JOIN stock_locations l ON l.id = g.location_id
         WHERE g.business_id = ? AND g.reference_type = 'pos_order' AND g.reference_id = ?
         ORDER BY g.id",
    )
    .bind(business)
    .bind(order)
    .fetch_all(pool)
    .await
    .unwrap()
}

fn at_branch(branch: i64, change: i64) -> (String, i64, i64) {
    ("pos_locations".into(), branch, change)
}

fn at_warehouse(warehouse: i64, change: i64) -> (String, i64, i64) {
    ("erp_warehouses".into(), warehouse, change)
}

async fn warehouse_stock(pool: &MySqlPool, warehouse: i64) -> i64 {
    sqlx::query_scalar(
        "SELECT CAST(COALESCE(SUM(sl.on_hand), 0) AS SIGNED) FROM stock_levels sl
         JOIN stock_locations l ON l.id = sl.location_id
         WHERE l.business_id = ? AND l.source_table = 'erp_warehouses' AND l.source_id = ?",
    )
    .bind(CAFE)
    .bind(warehouse)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// The location's (chosen warehouse, warehouse sales use now) as listed.
async fn stock_source(service: &Arc<LocationsService>, business: i64, id: i64) -> (i64, i64) {
    let seen = locations(list(service, &owner(business)).await).await;
    let location = seen.iter().find(|location| location.id == id).unwrap();
    (location.warehouse_id, location.stock_warehouse_id)
}

fn link(warehouse: i64) -> Value {
    json!({"name": "[test] Hamra", "warehouse_id": warehouse.to_string()})
}

/// A business-wide POS manager who also manages the ERP warehouses.
fn warehouse_manager(business_id: i64) -> AuthUser {
    let mut user = pos_manager(business_id, 8, &[]);
    let access = user.effective_access.as_mut().unwrap();
    access.subscribed_apps.push("erp".into());
    access.apps.push(EffectiveAppAccess {
        app_id: "erp".into(),
        licensed: true,
        has_access: true,
        permissions: vec!["erp:warehouses:manage".into()],
        ..Default::default()
    });
    user
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn a_location_linked_to_its_warehouse_sells_from_that_warehouse() {
    let (service, pool) = service_and_pool().await;
    clean(&pool).await;
    sqlx::query(
        "INSERT INTO erp_warehouses (id, owner_id, business_id, name, is_active) VALUES
            (?, ?, ?, '[test] Hamra Cafe', 1), (?, ?, ?, '[test] Dekwaneh Roastery', 1),
            (?, ?, ?, '[test] Mar Mikhael Cafe', 1), (?, ?, ?, '[test] Closed', 0),
            (?, ?, ?, '[test] Hamra Cafe', 1)",
    )
    .bind(HAMRA_CAFE)
    .bind(CAFE)
    .bind(CAFE)
    .bind(ROASTERY)
    .bind(CAFE)
    .bind(CAFE)
    .bind(MAR_MIKHAEL)
    .bind(CAFE)
    .bind(CAFE)
    .bind(CLOSED)
    .bind(CAFE)
    .bind(CAFE)
    .bind(NEIGHBOUR_HAMRA)
    .bind(NEIGHBOUR)
    .bind(NEIGHBOUR)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO erp_products (id, owner_id, business_id, name, track_inventory)
         VALUES (?, ?, ?, '[test] Croissant', 1), (?, ?, ?, '[test] Croissant', 1)",
    )
    .bind(CROISSANT)
    .bind(CAFE)
    .bind(CAFE)
    .bind(NEIGHBOUR_CROISSANT)
    .bind(NEIGHBOUR)
    .bind(NEIGHBOUR)
    .execute(&pool)
    .await
    .unwrap();

    // Three warehouses, no ERP default, and a till whose name is not its warehouse's.
    let hamra =
        created(create(&service, &owner(CAFE), json!({"name": "[test] Hamra"})).await).await;
    let neighbour = created(
        create(
            &service,
            &owner(NEIGHBOUR),
            json!({"name": "[test] Hamra Cafe"}),
        )
        .await,
    )
    .await;
    assert_eq!(stock_source(&service, CAFE, hamra).await, (0, 0));
    sell(&pool, CAFE, 1, hamra, false).await;
    assert_eq!(landed(&pool, CAFE, 1).await, [at_branch(hamra, -1)]);
    assert_eq!(warehouse_stock(&pool, HAMRA_CAFE).await, 0);

    // Only owners, admins and warehouse managers choose the warehouse.
    let wide = pos_manager(CAFE, 7, &[]);
    for user in [wide.clone(), pos_manager(CAFE, 6, &[hamra]), member(CAFE)] {
        assert_eq!(
            update(&service, &user, hamra, link(HAMRA_CAFE))
                .await
                .status(),
            StatusCode::FORBIDDEN
        );
    }
    assert_eq!(
        create(
            &service,
            &wide,
            json!({"name": "[test] Kiosk", "warehouse_id": HAMRA_CAFE.to_string()})
        )
        .await
        .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        update(&service, &wide, hamra, json!({"name": "[test] Hamra"}))
            .await
            .status(),
        StatusCode::OK
    );

    // Another business's warehouse, a closed one and a negative id are refused.
    for (warehouse, status) in [
        (NEIGHBOUR_HAMRA, StatusCode::NOT_FOUND),
        (CLOSED, StatusCode::BAD_REQUEST),
        (-1, StatusCode::BAD_REQUEST),
    ] {
        assert_eq!(
            update(&service, &owner(CAFE), hamra, link(warehouse))
                .await
                .status(),
            status
        );
    }
    assert_eq!(stock_source(&service, CAFE, hamra).await, (0, 0));

    assert_eq!(
        update(&service, &owner(CAFE), hamra, link(HAMRA_CAFE))
            .await
            .status(),
        StatusCode::OK
    );
    assert_eq!(
        stock_source(&service, CAFE, hamra).await,
        (HAMRA_CAFE, HAMRA_CAFE)
    );
    for _ in 0..2 {
        sell(&pool, CAFE, 2, hamra, false).await;
    }
    assert_eq!(landed(&pool, CAFE, 2).await, [at_warehouse(HAMRA_CAFE, -1)]);
    assert_eq!(warehouse_stock(&pool, HAMRA_CAFE).await, -1);
    let mut conn = pool.acquire().await.unwrap();
    let one = lookup_location(&mut conn, CAFE, hamra).await.unwrap();
    let many = lookup_locations(&mut conn, CAFE, &[hamra]).await.unwrap();
    drop(conn);
    let warehouse_location: i64 = sqlx::query_scalar(
        "SELECT CAST(id AS SIGNED) FROM stock_locations
         WHERE business_id = ? AND source_table = 'erp_warehouses' AND source_id = ?",
    )
    .bind(CAFE)
    .bind(HAMRA_CAFE)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        (one, many[&hamra]),
        (warehouse_location, warehouse_location)
    );

    // A refund goes back where its sale was taken from, even after the link changed.
    sell(&pool, CAFE, 1, hamra, true).await;
    assert_eq!(
        landed(&pool, CAFE, 1).await,
        [at_branch(hamra, -1), at_branch(hamra, 1)]
    );

    // An edit without the field keeps the link, resending it is no change, and 0 clears it.
    for user in [owner(CAFE), wide.clone()] {
        assert_eq!(
            update(
                &service,
                &user,
                hamra,
                json!({"name": "[test] Hamra", "phone": "01"})
            )
            .await
            .status(),
            StatusCode::OK
        );
        assert_eq!(
            update(&service, &user, hamra, link(HAMRA_CAFE))
                .await
                .status(),
            StatusCode::OK
        );
    }
    assert_eq!(stock_source(&service, CAFE, hamra).await.0, HAMRA_CAFE);
    assert_eq!(
        update(&service, &admin(CAFE), hamra, link(0))
            .await
            .status(),
        StatusCode::OK
    );
    assert_eq!(stock_source(&service, CAFE, hamra).await, (0, 0));
    for warehouse in [MAR_MIKHAEL, HAMRA_CAFE] {
        assert_eq!(
            update(&service, &warehouse_manager(CAFE), hamra, link(warehouse))
                .await
                .status(),
            StatusCode::OK
        );
    }

    // A link to a closed or deleted warehouse falls back instead of failing every sale.
    sqlx::query("UPDATE erp_warehouses SET is_active = 0 WHERE id = ?")
        .bind(HAMRA_CAFE)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(stock_source(&service, CAFE, hamra).await, (HAMRA_CAFE, 0));
    sell(&pool, CAFE, 3, hamra, false).await;
    assert_eq!(landed(&pool, CAFE, 3).await, [at_branch(hamra, -1)]);
    // Deleting the warehouse clears its links in that business only.
    sqlx::query("UPDATE pos_locations SET warehouse_id = ? WHERE id = ?")
        .bind(HAMRA_CAFE)
        .bind(neighbour)
        .execute(&pool)
        .await
        .unwrap();
    SqlxWarehouseRepository::new(pool.clone())
        .delete_warehouse(CAFE, HAMRA_CAFE)
        .await
        .unwrap();
    assert_eq!(stock_source(&service, CAFE, hamra).await, (0, 0));
    assert_eq!(
        stock_source(&service, NEIGHBOUR, neighbour).await.0,
        HAMRA_CAFE
    );
    sqlx::query("UPDATE pos_locations SET warehouse_id = NULL WHERE id = ?")
        .bind(neighbour)
        .execute(&pool)
        .await
        .unwrap();
    sell(&pool, CAFE, 4, hamra, false).await;
    assert_eq!(landed(&pool, CAFE, 4).await, [at_branch(hamra, -1)]);

    // The other business's till still matches its own warehouse by name.
    sell(&pool, NEIGHBOUR, 1, neighbour, false).await;
    assert_eq!(
        landed(&pool, NEIGHBOUR, 1).await,
        [at_warehouse(NEIGHBOUR_HAMRA, -1)]
    );
    assert_eq!(
        stock_source(&service, NEIGHBOUR, neighbour).await,
        (0, NEIGHBOUR_HAMRA)
    );
    clean(&pool).await;
}
