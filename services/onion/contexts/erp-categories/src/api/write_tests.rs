use super::*;
use crate::infrastructure::SqlxCategoryRepository;
use axum::body::Body;
use onion_platform::authorization::{EffectiveAccess, EffectiveAppAccess, APP_MENU};
use onion_platform::tenant::TenantResolver;
use serde_json::{json, Value};
use sqlx::mysql::{MySqlPool, MySqlPoolOptions};

struct TestTenant;

#[async_trait::async_trait]
impl TenantResolver for TestTenant {
    async fn resolve_business_id(&self, business_id: i64, _: i64) -> Result<i64, String> {
        Ok(business_id)
    }
}

#[derive(Clone, Copy)]
enum Who {
    Owner,
    Admin,
    Member(&'static str, &'static [&'static str]),
}

fn user(business_id: i64, who: Who) -> AuthUser {
    let (is_owner, is_admin, app, permissions) = match who {
        // Owners and admins of a business with the Menu app but no ERP licence.
        Who::Owner => (true, false, APP_MENU, &[][..]),
        Who::Admin => (false, true, APP_MENU, &[][..]),
        Who::Member(app, permissions) => (false, false, app, permissions),
    };
    AuthUser {
        user_id: 9,
        business_id,
        effective_access: Some(EffectiveAccess {
            business_id,
            is_owner,
            is_admin,
            apps: vec![EffectiveAppAccess {
                app_id: app.into(),
                licensed: true,
                has_access: true,
                permissions: permissions.iter().map(|p| p.to_string()).collect(),
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    }
}

const MENU_EDITOR: Who = Who::Member(APP_MENU, &["menu:menus:view", "menu:menus:edit"]);
const MENU_VIEWER: Who = Who::Member(APP_MENU, &["menu:menus:view"]);
const ERP_CATALOGUE: Who = Who::Member(
    APP_ERP,
    &[
        "erp:products:view",
        "erp:products:create",
        "erp:products:edit",
        "erp:products:delete",
    ],
);
const NO_PERMISSION: Who = Who::Member(APP_MENU, &[]);

async fn fixture() -> (MySqlPool, Arc<CategoryService>) {
    let pool = MySqlPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    sqlx::raw_sql(
        "CREATE TEMPORARY TABLE test_erp_categories LIKE erp_categories;
         ALTER TABLE test_erp_categories RENAME TO erp_categories;
         CREATE TEMPORARY TABLE test_erp_products SELECT * FROM erp_products LIMIT 0;
         ALTER TABLE test_erp_products RENAME TO erp_products;
         INSERT INTO erp_categories (id,owner_id,business_id,name,description) VALUES
            (1,71,71,'Coffee',NULL),(2,71,71,'Pastry','Baked daily'),(3,72,72,'Foreign',NULL);
         INSERT INTO erp_products (id,owner_id,business_id,category_id,name,is_active) VALUES
            (1,71,71,1,'Latte',TRUE),(2,72,72,2,'Not this business',TRUE);",
    )
    .execute(&pool)
    .await
    .unwrap();
    let service = Arc::new(CategoryService::new(
        Arc::new(SqlxCategoryRepository::new(pool.clone())),
        Arc::new(TestTenant),
    ));
    (pool, service)
}

async fn read(response: Response) -> (StatusCode, Value) {
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), 65536)
        .await
        .unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

fn body(value: Value) -> Request {
    Request::builder()
        .body(Body::from(value.to_string()))
        .unwrap()
}

async fn list(service: &Arc<CategoryService>, who: AuthUser) -> (StatusCode, Vec<String>) {
    let (status, value) = read(
        list_categories(
            State(service.clone()),
            Extension(who),
            RawQuery(Some("limit=50".into())),
        )
        .await,
    )
    .await;
    let names = value["categories"]
        .as_array()
        .map(|rows| {
            rows.iter()
                .map(|row| row["name"].as_str().unwrap_or_default().to_string())
                .collect()
        })
        .unwrap_or_default();
    (status, names)
}

async fn create(service: &Arc<CategoryService>, who: AuthUser, name: &str) -> (StatusCode, Value) {
    read(
        create_category(
            State(service.clone()),
            Extension(who),
            body(json!({ "name": name, "description": "" })),
        )
        .await,
    )
    .await
}

async fn rename(
    service: &Arc<CategoryService>,
    who: AuthUser,
    id: i64,
    name: &str,
) -> (StatusCode, Value) {
    read(
        update_category(
            State(service.clone()),
            Extension(who),
            Path(id.to_string()),
            body(json!({ "name": name, "description": "" })),
        )
        .await,
    )
    .await
}

async fn delete(service: &Arc<CategoryService>, who: AuthUser, id: i64) -> (StatusCode, Value) {
    read(delete_category(State(service.clone()), Extension(who), Path(id.to_string())).await).await
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn menu_owners_admins_and_editors_manage_categories_and_others_are_refused() {
    let (_pool, service) = fixture().await;

    for who in [
        Who::Owner,
        Who::Admin,
        MENU_VIEWER,
        MENU_EDITOR,
        ERP_CATALOGUE,
    ] {
        let (status, names) = list(&service, user(71, who)).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(names, ["Coffee", "Pastry"]);
    }
    assert_eq!(
        list(&service, user(71, NO_PERMISSION)).await.0,
        StatusCode::FORBIDDEN
    );

    for (who, name) in [
        (Who::Owner, "[test] Owner"),
        (Who::Admin, "[test] Admin"),
        (MENU_EDITOR, "[test] Editor"),
        (Who::Member(APP_MENU, &["menu:categories:edit"]), "[test] Categories"),
        (ERP_CATALOGUE, "[test] Catalogue"),
    ] {
        let (status, value) = create(&service, user(71, who), name).await;
        assert_eq!(status, StatusCode::OK, "{name}: {value}");
        let id: i64 = value["category_id"].as_str().unwrap().parse().unwrap();
        let (status, _) = rename(&service, user(71, who), id, &format!("{name} renamed")).await;
        assert_eq!(status, StatusCode::OK, "{name}");
        let (status, _) = delete(&service, user(71, who), id).await;
        assert_eq!(status, StatusCode::OK, "{name}");
    }

    for who in [
        MENU_VIEWER,
        Who::Member(APP_MENU, &["menu:items:edit", "menu:media:edit"]),
        NO_PERMISSION,
    ] {
        assert_eq!(
            create(&service, user(71, who), "[test] Refused").await.0,
            StatusCode::FORBIDDEN
        );
        assert_eq!(
            rename(&service, user(71, who), 2, "[test] Refused").await.0,
            StatusCode::FORBIDDEN
        );
        assert_eq!(
            delete(&service, user(71, who), 2).await.0,
            StatusCode::FORBIDDEN
        );
    }
    assert_eq!(
        list(&service, user(71, Who::Owner)).await.1,
        ["Coffee", "Pastry"]
    );
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn another_business_never_sees_or_changes_a_category() {
    let (pool, service) = fixture().await;

    assert_eq!(list(&service, user(72, Who::Owner)).await.1, ["Foreign"]);
    let (status, value) = rename(&service, user(72, Who::Owner), 2, "[test] Taken").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(value["code"], "category_not_found");
    let (status, value) = delete(&service, user(72, Who::Owner), 2).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(value["code"], "category_not_found");
    assert_eq!(
        rename(&service, user(71, Who::Owner), 999, "[test] Missing")
            .await
            .0,
        StatusCode::NOT_FOUND
    );

    // A name used by another business is free in this one.
    assert_eq!(
        create(&service, user(71, Who::Owner), "Foreign").await.0,
        StatusCode::OK
    );
    assert_eq!(
        list(&service, user(71, Who::Owner)).await.1,
        ["Coffee", "Foreign", "Pastry"]
    );
    assert_eq!(list(&service, user(72, Who::Owner)).await.1, ["Foreign"]);
    let pastry: (String, Option<String>) =
        sqlx::query_as("SELECT name, description FROM erp_categories WHERE id = 2")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(pastry, ("Pastry".into(), Some("Baked daily".into())));
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn names_are_checked_and_deleting_leaves_products_uncategorised() {
    let (pool, service) = fixture().await;
    let owner = || user(71, Who::Owner);

    for name in ["", "   ", &"x".repeat(256)] {
        let (status, _) = create(&service, owner(), name).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{name:?}");
        let (status, _) = rename(&service, owner(), 2, name).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{name:?}");
    }
    let (status, value) = create(&service, owner(), " coffee ").await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(value["code"], "category_name_taken");
    let (status, value) = rename(&service, owner(), 2, "COFFEE").await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(value["code"], "category_name_taken");
    // Keeping its own name, or changing only its case, is not a clash.
    assert_eq!(
        rename(&service, owner(), 2, "pastry").await.0,
        StatusCode::OK
    );
    let (status, value) = create(&service, owner(), &format!(" {} ", "y".repeat(255))).await;
    assert_eq!(status, StatusCode::OK, "{value}");

    // Deleting a category keeps its products and leaves them uncategorised,
    // without touching another business's product that carries the same id.
    assert_eq!(delete(&service, owner(), 1).await.0, StatusCode::OK);
    assert_eq!(delete(&service, owner(), 2).await.0, StatusCode::OK);
    let products: Vec<(i64, Option<i64>)> =
        sqlx::query_as("SELECT id, category_id FROM erp_products ORDER BY id")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(products, [(1, None), (2, Some(2))]);
    let names = list(&service, owner()).await.1;
    assert_eq!(names, ["y".repeat(255)]);
    assert_eq!(list(&service, user(72, Who::Owner)).await.1, ["Foreign"]);
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn a_business_with_duplicate_names_can_still_edit_a_category_that_keeps_its_name() {
    let (pool, service) = fixture().await;
    let owner = || user(71, Who::Owner);
    // Older data can hold two categories with one name: saving either one
    // without changing its name must not be refused.
    sqlx::query(
        "INSERT INTO erp_categories (id,owner_id,business_id,name,description) VALUES \
            (10,71,71,'Tea','Old'),(11,71,71,'Tea',NULL)",
    )
    .execute(&pool)
    .await
    .unwrap();

    let (status, value) = rename(&service, owner(), 10, "Tea").await;
    assert_eq!(status, StatusCode::OK, "{value}");
    let tea: Option<String> =
        sqlx::query_scalar("SELECT description FROM erp_categories WHERE id = 10")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(tea, None);

    // A new name is still checked against the others.
    let (status, value) = rename(&service, owner(), 11, "Coffee").await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(value["code"], "category_name_taken");
    let (status, value) = rename(&service, owner(), 2, "tea").await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(value["code"], "category_name_taken");
}

/// The fixture's temporary tables live on one connection, so this test writes
/// the real tables of a business no other test uses and cleans up after itself.
#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn concurrent_creates_and_renames_never_leave_one_name_twice() {
    const BUSINESS: i64 = 9071;
    let pool = MySqlPoolOptions::new()
        .max_connections(8)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    let clean = || async {
        sqlx::query("DELETE FROM erp_categories WHERE business_id = ?")
            .bind(BUSINESS)
            .execute(&pool)
            .await
            .unwrap();
    };
    clean().await;
    let service = Arc::new(CategoryService::new(
        Arc::new(SqlxCategoryRepository::new(pool.clone())),
        Arc::new(TestTenant),
    ));
    let owner = || user(BUSINESS, Who::Owner);
    let statuses = |handles: Vec<tokio::task::JoinHandle<(StatusCode, Value)>>| async {
        let mut statuses = Vec::new();
        for handle in handles {
            statuses.push(handle.await.unwrap().0);
        }
        statuses.sort();
        statuses
    };
    let one_ok = [
        StatusCode::OK,
        StatusCode::CONFLICT,
        StatusCode::CONFLICT,
        StatusCode::CONFLICT,
    ];

    // A create waits while another create or rename of the business checks a name.
    let mut holder = pool.acquire().await.unwrap();
    let held: Option<i64> = sqlx::query_scalar("SELECT GET_LOCK(?, 1)")
        .bind(format!("erp_categories:names:{BUSINESS}"))
        .fetch_one(&mut *holder)
        .await
        .unwrap();
    assert_eq!(held, Some(1));
    let waiting = {
        let service = service.clone();
        tokio::spawn(async move { create(&service, owner(), "[race] waits").await })
    };
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    assert!(
        !waiting.is_finished(),
        "a create went ahead while the business's names were locked"
    );
    sqlx::query("SELECT RELEASE_LOCK(?)")
        .bind(format!("erp_categories:names:{BUSINESS}"))
        .execute(&mut *holder)
        .await
        .unwrap();
    assert_eq!(waiting.await.unwrap().0, StatusCode::OK);

    for round in 0..10 {
        let name = format!("[race] {round}");
        let handles = (0..4)
            .map(|_| {
                let (service, name) = (service.clone(), name.clone());
                tokio::spawn(async move { create(&service, owner(), &name).await })
            })
            .collect();
        assert_eq!(statuses(handles).await, one_ok, "creates of {name}");
    }

    for round in 0..10 {
        let mut ids = Vec::new();
        for copy in 0..4 {
            let (status, value) =
                create(&service, owner(), &format!("[race] from {round}.{copy}")).await;
            assert_eq!(status, StatusCode::OK, "{value}");
            ids.push(
                value["category_id"]
                    .as_str()
                    .unwrap()
                    .parse::<i64>()
                    .unwrap(),
            );
        }
        let name = format!("[race] renamed {round}");
        let handles = ids
            .into_iter()
            .map(|id| {
                let (service, name) = (service.clone(), name.clone());
                tokio::spawn(async move { rename(&service, owner(), id, &name).await })
            })
            .collect();
        assert_eq!(statuses(handles).await, one_ok, "renames to {name}");
    }

    let duplicates: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM (SELECT name FROM erp_categories WHERE business_id = ? \
         GROUP BY name HAVING COUNT(*) > 1) d",
    )
    .bind(BUSINESS)
    .fetch_one(&pool)
    .await
    .unwrap();
    clean().await;
    assert_eq!(duplicates, 0);
}

async fn reorder(service: &Arc<CategoryService>, who: AuthUser, ids: Value) -> (StatusCode, Value) {
    read(
        reorder_categories(
            State(service.clone()),
            Extension(who),
            body(json!({ "category_ids": ids })),
        )
        .await,
    )
    .await
}

fn created_id(value: &Value) -> String {
    value["category_id"].as_str().unwrap().to_string()
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn categories_follow_the_order_sent_and_new_ones_go_last() {
    let (_pool, service) = fixture().await;
    let editor = || user(71, MENU_EDITOR);

    // Never reordered: alphabetical, a new category included.
    let (_, tea) = create(&service, editor(), "Tea").await;
    let (_, bagels) = create(&service, editor(), "Bagels").await;
    let (tea, bagels) = (created_id(&tea), created_id(&bagels));
    assert_eq!(
        list(&service, editor()).await.1,
        ["Bagels", "Coffee", "Pastry", "Tea"]
    );

    let (status, value) = reorder(&service, editor(), json!([tea, "2", "1", bagels])).await;
    assert_eq!(status, StatusCode::OK, "{value}");
    assert_eq!(
        list(&service, editor()).await.1,
        ["Tea", "Pastry", "Coffee", "Bagels"]
    );

    // Once reordered, a new category goes last.
    let (_, juice) = create(&service, editor(), "Juice").await;
    let juice = created_id(&juice);
    assert_eq!(
        list(&service, editor()).await.1,
        ["Tea", "Pastry", "Coffee", "Bagels", "Juice"]
    );

    // Every category, once each, of this business only.
    for ids in [
        json!([tea, "2", "1", bagels]),
        json!([tea, "2", "1", bagels, juice, "3"]),
        json!([tea, "2", "3", bagels, juice]),
    ] {
        let (status, value) = reorder(&service, editor(), ids.clone()).await;
        assert_eq!(status, StatusCode::CONFLICT, "{ids}: {value}");
        assert_eq!(value["code"], "category_list_changed");
    }
    for ids in [
        json!([tea, tea, "2", "1", bagels, juice]),
        json!(["abc"]),
        json!(["-1"]),
        json!(["0"]),
    ] {
        let (status, _) = reorder(&service, editor(), ids.clone()).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{ids}");
    }
    let all = json!([juice, bagels, "1", "2", tea]);
    for who in [MENU_VIEWER, NO_PERMISSION] {
        assert_eq!(
            reorder(&service, user(71, who), all.clone()).await.0,
            StatusCode::FORBIDDEN
        );
    }
    assert_eq!(
        reorder(&service, user(72, MENU_EDITOR), all.clone())
            .await
            .0,
        StatusCode::CONFLICT
    );
    assert_eq!(
        list(&service, editor()).await.1,
        ["Tea", "Pastry", "Coffee", "Bagels", "Juice"]
    );
    for who in [Who::Owner, Who::Admin, ERP_CATALOGUE] {
        assert_eq!(
            reorder(&service, user(71, who), all.clone()).await.0,
            StatusCode::OK
        );
    }
    assert_eq!(
        list(&service, editor()).await.1,
        ["Juice", "Bagels", "Coffee", "Pastry", "Tea"]
    );
}

/// A delete takes the business's name lock, as create, rename and reorder do,
/// so a reorder never interleaves with it; a reorder sent with the old list
/// after the delete is refused.
#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn a_delete_waits_for_the_name_lock_and_an_old_order_is_refused_after_it() {
    const BUSINESS: i64 = 9072;
    let pool = MySqlPoolOptions::new()
        .max_connections(4)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    let clean = || async {
        sqlx::query("DELETE FROM erp_categories WHERE business_id = ?")
            .bind(BUSINESS)
            .execute(&pool)
            .await
            .unwrap();
    };
    clean().await;
    let service = Arc::new(CategoryService::new(
        Arc::new(SqlxCategoryRepository::new(pool.clone())),
        Arc::new(TestTenant),
    ));
    let owner = || user(BUSINESS, Who::Owner);
    let mut ids = Vec::new();
    for name in ["[order] a", "[order] b", "[order] c"] {
        ids.push(created_id(&create(&service, owner(), name).await.1));
    }

    let mut holder = pool.acquire().await.unwrap();
    let held: Option<i64> = sqlx::query_scalar("SELECT GET_LOCK(?, 1)")
        .bind(format!("erp_categories:names:{BUSINESS}"))
        .fetch_one(&mut *holder)
        .await
        .unwrap();
    assert_eq!(held, Some(1));
    let deleting = {
        let (service, id) = (service.clone(), ids[0].parse::<i64>().unwrap());
        tokio::spawn(async move { delete(&service, owner(), id).await })
    };
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    assert!(
        !deleting.is_finished(),
        "a delete went ahead while the business's names were locked"
    );
    sqlx::query("SELECT RELEASE_LOCK(?)")
        .bind(format!("erp_categories:names:{BUSINESS}"))
        .execute(&mut *holder)
        .await
        .unwrap();
    assert_eq!(deleting.await.unwrap().0, StatusCode::OK);

    let (status, value) = reorder(&service, owner(), json!([ids[2], ids[1], ids[0]])).await;
    assert_eq!(status, StatusCode::CONFLICT, "{value}");
    let (status, _) = reorder(&service, owner(), json!([ids[2], ids[1]])).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(list(&service, owner()).await.1, ["[order] c", "[order] b"]);
    clean().await;
}
