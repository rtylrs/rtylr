use super::{Catalog, MenuWriteError};
use sqlx::mysql::{MySqlPool, MySqlPoolOptions};
use voxie_contracts::contracts::pos::menu_item::v1::types::{
    CreateMenuItemRequest, UpdateMenuItemBody,
};

const A: i64 = 9741;
const B: i64 = 9742;
const COFFEE: i64 = 97411;
const PASTRY: i64 = 97412;
const FOREIGN: i64 = 97421;
/// Both tests reset the same two businesses.
static SERIAL: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

async fn fixture() -> MySqlPool {
    let pool = MySqlPoolOptions::new()
        .max_connections(4)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    clean(&pool).await;
    sqlx::query(
        "INSERT INTO erp_categories (id,owner_id,business_id,name) VALUES \
         (?,?,?,'Coffee'),(?,?,?,'Pastry'),(?,?,?,'Foreign')",
    )
    .bind(COFFEE)
    .bind(A)
    .bind(A)
    .bind(PASTRY)
    .bind(A)
    .bind(A)
    .bind(FOREIGN)
    .bind(B)
    .bind(B)
    .execute(&pool)
    .await
    .unwrap();
    pool
}

async fn clean(pool: &MySqlPool) {
    for table in [
        "stock_ledger",
        "stock_levels",
        "stock_locations",
        "erp_product_images",
        "erp_products",
        "erp_categories",
    ] {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "DELETE FROM {table} WHERE business_id IN (?,?)"
        )))
        .bind(A)
        .bind(B)
        .execute(pool)
        .await
        .unwrap();
    }
}

async fn category(pool: &MySqlPool, id: i64) -> Option<i64> {
    sqlx::query_scalar("SELECT CAST(category_id AS SIGNED) FROM erp_products WHERE id=?")
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// Waits until an edit of business `b` is inside its category `FOR SHARE`
/// read. The test holds that row, so the edit is blocked there until the test
/// commits. The process list is used because `innodb_trx` can leave a waiting
/// transaction out while other tests hold many locks.
async fn wait_for_category_lock_wait(pool: &MySqlPool, b: i64) {
    let statement =
        format!("SELECT id FROM erp_categories WHERE business_id={b} AND id=% FOR SHARE");
    for _ in 0..200 {
        let waiting: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM information_schema.processlist WHERE INFO LIKE ?",
        )
        .bind(&statement)
        .fetch_one(pool)
        .await
        .unwrap();
        if waiting > 0 {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    panic!("no menu item edit waited on a category lock");
}

fn item(name: &str, category_id: Option<i64>) -> CreateMenuItemRequest {
    CreateMenuItemRequest {
        name: name.into(),
        sku: format!("[test] {name}"),
        sale_price: 3.0,
        category_id,
        ..Default::default()
    }
}

fn edit(name: &str, category_id: Option<i64>) -> UpdateMenuItemBody {
    UpdateMenuItemBody {
        name: Some(name.into()),
        sale_price: Some(3.0),
        is_active: Some(true),
        category_id,
        ..Default::default()
    }
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn menu_items_take_only_the_business_categories() {
    let _serial = SERIAL.lock().await;
    let pool = fixture().await;
    let catalog = Catalog(pool.clone());

    let latte = catalog
        .create_menu(A, item("Latte", Some(COFFEE)))
        .await
        .unwrap();
    assert_eq!(category(&pool, latte).await, Some(COFFEE));
    let water = catalog.create_menu(A, item("Water", None)).await.unwrap();
    assert_eq!(category(&pool, water).await, None);
    assert!(matches!(
        catalog.create_menu(A, item("Stolen", Some(FOREIGN))).await,
        Err(MenuWriteError::Category)
    ));
    assert!(matches!(
        catalog
            .create_menu(A, item("Negative", Some(-COFFEE)))
            .await,
        Err(MenuWriteError::Category)
    ));

    // Omitted keeps the category, another of the business moves it, 0 clears it.
    catalog
        .update_menu(A, latte, edit("Latte", None))
        .await
        .unwrap();
    assert_eq!(category(&pool, latte).await, Some(COFFEE));
    catalog
        .update_menu(A, latte, edit("Latte", Some(PASTRY)))
        .await
        .unwrap();
    assert_eq!(category(&pool, latte).await, Some(PASTRY));
    assert!(matches!(
        catalog
            .update_menu(A, latte, edit("Latte", Some(FOREIGN)))
            .await,
        Err(MenuWriteError::Category)
    ));
    assert_eq!(category(&pool, latte).await, Some(PASTRY));
    catalog
        .update_menu(A, latte, edit("Latte", Some(0)))
        .await
        .unwrap();
    assert_eq!(category(&pool, latte).await, None);
    clean(&pool).await;
}

async fn stock(pool: &MySqlPool, id: i64) -> f64 {
    sqlx::query_scalar(
        "SELECT CAST(COALESCE(SUM(on_hand),0) AS DOUBLE) FROM stock_levels WHERE product_id=?",
    )
    .bind(id)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// A price edit carries no count, so what a sale took stays taken. A count that
/// is sent replaces the stock, zero included.
#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn a_menu_item_edit_without_a_count_leaves_the_stock() {
    let _serial = SERIAL.lock().await;
    let pool = fixture().await;
    let catalog = Catalog(pool.clone());
    let latte = catalog.create_menu(A, item("Latte", None)).await.unwrap();
    let counted = |count: f64| UpdateMenuItemBody {
        stock: Some(count),
        ..edit("Latte", None)
    };

    catalog.update_menu(A, latte, counted(10.0)).await.unwrap();
    assert_eq!(stock(&pool, latte).await, 10.0);
    // A sale moves the stock while the edit screen still shows 10.
    sqlx::query("UPDATE stock_levels SET on_hand=on_hand-3 WHERE business_id=? AND product_id=?")
        .bind(A)
        .bind(latte)
        .execute(&pool)
        .await
        .unwrap();
    let priced = UpdateMenuItemBody {
        sale_price: Some(5.0),
        ..edit("Latte", None)
    };
    catalog.update_menu(A, latte, priced).await.unwrap();
    assert_eq!(stock(&pool, latte).await, 7.0);
    let price: f64 =
        sqlx::query_scalar("SELECT CAST(sale_price AS DOUBLE) FROM erp_products WHERE id=?")
            .bind(latte)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(price, 5.0);

    // Another business cannot edit the item, with a count or without one.
    let with_image = UpdateMenuItemBody {
        image_url: Some("https://example.com/latte.png".into()),
        ..edit("Taken", None)
    };
    for body in [with_image, counted(1.0)] {
        assert!(matches!(
            catalog.update_menu(B, latte, body).await,
            Err(MenuWriteError::Storage(sqlx::Error::RowNotFound))
        ));
    }
    let images: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM erp_product_images WHERE product_id=?")
            .bind(latte)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!((stock(&pool, latte).await, images), (7.0, 0));

    catalog.update_menu(A, latte, counted(0.0)).await.unwrap();
    assert_eq!(stock(&pool, latte).await, 0.0);
    clean(&pool).await;
}

/// The price is read as text, so a rounding error would show.
async fn fields(pool: &MySqlPool, id: i64) -> (String, String, bool) {
    sqlx::query_as("SELECT name, CAST(sale_price AS CHAR), is_active FROM erp_products WHERE id=?")
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// Each field is written only when it is sent, so a screen with an old copy
/// cannot undo what somebody else changed.
#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn a_menu_item_edit_writes_only_the_fields_it_carries() {
    let _serial = SERIAL.lock().await;
    let pool = fixture().await;
    let catalog = Catalog(pool.clone());
    let latte = catalog.create_menu(A, item("Latte", None)).await.unwrap();
    let is = |name: &str, price: &str, on: bool| (name.to_owned(), price.to_owned(), on);
    let empty = UpdateMenuItemBody::default;

    let steps = [
        (empty(), is("Latte", "3.00", true)),
        (
            UpdateMenuItemBody {
                sale_price: Some(99999999.99),
                ..empty()
            },
            is("Latte", "99999999.99", true),
        ),
        (
            UpdateMenuItemBody {
                is_active: Some(false),
                ..empty()
            },
            is("Latte", "99999999.99", false),
        ),
        (
            UpdateMenuItemBody {
                name: Some("Oat latte".into()),
                stock: Some(4.0),
                ..empty()
            },
            is("Oat latte", "99999999.99", false),
        ),
        (
            UpdateMenuItemBody {
                sale_price: Some(0.0),
                is_active: Some(true),
                image_url: Some("https://example.com/latte.png".into()),
                ..empty()
            },
            is("Oat latte", "0.00", true),
        ),
    ];
    for (body, expected) in steps {
        catalog.update_menu(A, latte, body).await.unwrap();
        assert_eq!(fields(&pool, latte).await, expected);
    }
    assert_eq!(stock(&pool, latte).await, 4.0);
    // The picture is still described by the name, though the name was not sent.
    let alt: Option<String> =
        sqlx::query_scalar("SELECT alt FROM erp_product_images WHERE product_id=?")
            .bind(latte)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(alt.as_deref(), Some("Oat latte"));
    clean(&pool).await;
}

/// A category delete locks the category, uncategorises its products, then
/// deletes it. A menu item edit waits on the category before the product, so
/// the delete still uncategorises it and the two never lock the other way round.
#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn a_menu_item_edit_waits_for_its_category_being_deleted() {
    let _serial = SERIAL.lock().await;
    let pool = fixture().await;
    let catalog = Catalog(pool.clone());
    let latte = catalog
        .create_menu(A, item("Latte", Some(COFFEE)))
        .await
        .unwrap();

    let mut deleting = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM erp_categories WHERE business_id=? AND id=? FOR UPDATE")
        .bind(A)
        .bind(COFFEE)
        .fetch_one(&mut *deleting)
        .await
        .unwrap();
    let editing = {
        let pool = pool.clone();
        tokio::spawn(async move {
            Catalog(pool)
                .update_menu(A, latte, edit("Oat latte", None))
                .await
        })
    };
    wait_for_category_lock_wait(&pool, A).await;
    assert!(
        !editing.is_finished(),
        "a menu item was edited while its category was being deleted"
    );
    sqlx::query("UPDATE erp_products SET category_id=NULL WHERE business_id=? AND category_id=?")
        .bind(A)
        .bind(COFFEE)
        .execute(&mut *deleting)
        .await
        .unwrap();
    sqlx::query("DELETE FROM erp_categories WHERE business_id=? AND id=?")
        .bind(A)
        .bind(COFFEE)
        .execute(&mut *deleting)
        .await
        .unwrap();
    deleting.commit().await.unwrap();
    editing.await.unwrap().unwrap();
    let (name, category): (String, Option<i64>) =
        sqlx::query_as("SELECT name, CAST(category_id AS SIGNED) FROM erp_products WHERE id=?")
            .bind(latte)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!((name.as_str(), category), ("Oat latte", None));

    // An edit that picks a category being deleted waits, then is refused.
    let mut deleting = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM erp_categories WHERE business_id=? AND id=? FOR UPDATE")
        .bind(A)
        .bind(PASTRY)
        .fetch_one(&mut *deleting)
        .await
        .unwrap();
    let picking = {
        let pool = pool.clone();
        tokio::spawn(async move {
            Catalog(pool)
                .update_menu(A, latte, edit("Oat latte", Some(PASTRY)))
                .await
        })
    };
    wait_for_category_lock_wait(&pool, A).await;
    assert!(
        !picking.is_finished(),
        "an edit picked a category being deleted"
    );
    sqlx::query("DELETE FROM erp_categories WHERE business_id=? AND id=?")
        .bind(A)
        .bind(PASTRY)
        .execute(&mut *deleting)
        .await
        .unwrap();
    deleting.commit().await.unwrap();
    assert!(matches!(
        picking.await.unwrap(),
        Err(MenuWriteError::Category)
    ));
    clean(&pool).await;
}
