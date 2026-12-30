//! Receipts, tables, floors and kitchen items by role and by business: through
//! the real sign-in check, and at each handler on its own.

use super::*;
use axum::body::Body;
use axum::middleware::from_fn_with_state;
use axum::{Extension, Router};
use onion_hub_admin::team::domain::AppRoleAssignmentInput;
use onion_hub_admin::team::TeamRepository;
use onion_identity::infrastructure::IdentityRepository;
use onion_platform::backplane::Backplane;
use onion_pos_floors::{application::FloorsService, infrastructure::SqlxFloorRepository};
use onion_pos_kds::{application::KdsService, infrastructure::SqlxKdsRepository};
use onion_pos_orders::application::OrderObserver;
use onion_pos_receipts::application::{ReceiptEmail, ReceiptEmailSender, ReceiptsService};
use onion_pos_receipts::infrastructure::SqlxReceiptRepository;
use onion_pos_tables::{application::TablesService, infrastructure::SqlxTableRepository};
use serde_json::{json, Value};
use sqlx::mysql::MySqlPool;
use std::sync::Mutex;
use std::time::Duration;
use tower::ServiceExt;

const RECEIPTS: &str = "/pos/receipt/v1/receipts";
const TABLES: &str = "/pos/table/v1/tables";
const FLOORS: &str = "/pos/floor/v1/floors";
const KITCHEN: &str = "/pos/kds/v1";
const TILL_ROLES: [&str; 5] = [
    "pos.viewer",
    "pos.cashier",
    "pos.senior_cashier",
    "pos.location_manager",
    "pos.admin",
];

#[derive(Default)]
struct Outbox(Mutex<Vec<String>>);

#[async_trait::async_trait]
impl ReceiptEmailSender for Outbox {
    async fn send_receipt_email(&self, email: ReceiptEmail) -> Result<(), String> {
        self.0.lock().unwrap().push(email.to);
        Ok(())
    }
}

struct Quiet;

#[async_trait::async_trait]
impl OrderObserver for Quiet {
    async fn menu_ticket(&self, _: i64, _: i64, _: &str) -> Option<String> {
        None
    }
    async fn changed(&self, _: i64, _: i64) {}
}

struct Fixture {
    pool: MySqlPool,
    identity: Arc<IdentityService>,
    outbox: Arc<Outbox>,
    routes: Router,
}

/// A business with one receipt, table, floor and kitchen item.
struct Shop {
    id: i64,
    owner: i64,
    receipt: i64,
    item: i64,
    table: i64,
    floor: i64,
}

async fn insert(pool: &MySqlPool, sql: String) -> i64 {
    sqlx::query(sqlx::AssertSqlSafe(sql.as_str()))
        .execute(pool)
        .await
        .unwrap()
        .last_insert_id() as i64
}

async fn person(pool: &MySqlPool, business: i64, name: &str) -> i64 {
    let user = insert(
        pool,
        format!(
            "INSERT INTO users (email, password_hash, full_name, business_id) \
             VALUES ('till-{name}-{business}@example.invalid', '', '{name}', {business})"
        ),
    )
    .await;
    insert(
        pool,
        format!(
            "INSERT INTO user_provisioning_states (user_id, business_id, mode, state, email_verified) \
             VALUES ({user}, {business}, 'direct_credentials', 'active', TRUE)"
        ),
    )
    .await;
    user
}

impl Fixture {
    async fn new() -> Self {
        let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
            .await
            .unwrap();
        let identity = Arc::new(IdentityService::new(
            IdentityRepository::new(pool.clone()),
            String::new(),
            Duration::ZERO,
        ));
        let outbox = Arc::new(Outbox::default());
        let receipts = ReceiptsService::new(
            Arc::new(SqlxReceiptRepository::new(pool.clone())),
            identity.clone(),
            outbox.clone(),
        );
        let tables = TablesService::new(
            Arc::new(SqlxTableRepository::new(pool.clone())),
            identity.clone(),
        );
        let floors = FloorsService::new(
            Arc::new(SqlxFloorRepository::new(pool.clone())),
            identity.clone(),
        );
        let kitchen = KdsService::new(
            Arc::new(SqlxKdsRepository::new(pool.clone())),
            identity.clone(),
            Arc::new(Quiet),
            Arc::new(Backplane::from_env().unwrap()),
        );
        let routes = onion_pos_receipts::api::router(Arc::new(receipts))
            .merge(onion_pos_tables::api::router(Arc::new(tables)))
            .merge(onion_pos_floors::api::router(Arc::new(floors)))
            .merge(onion_pos_kds::api::router(Arc::new(kitchen)));
        Self {
            pool,
            identity,
            outbox,
            routes,
        }
    }

    async fn shop(&self) -> Shop {
        let pool = &self.pool;
        let id = insert(
            pool,
            "INSERT INTO businesses (name, owner_id) VALUES (CONCAT('Till ', UUID()), 0)".into(),
        )
        .await;
        let owner = person(pool, id, "owner").await;
        insert(
            pool,
            format!("UPDATE businesses SET owner_id = {owner} WHERE id = {id}"),
        )
        .await;
        // The Menu app is part of this plan.
        insert(
            pool,
            format!(
                "INSERT INTO subscriptions (business_id, plan_id, status) \
                 SELECT {id}, id, 'active' FROM plans WHERE slug = 'pro'"
            ),
        )
        .await;
        let receipt = insert(
            pool,
            format!(
                "INSERT INTO pos_orders (owner_id, business_id, order_number, type, status, payment_status, \
                     payment_method, total, paid_at) \
                 VALUES ({id}, {id}, 'T-1', 'online', 'preparing', 'paid', 'card', 12.50, NOW())"
            ),
        )
        .await;
        let item = insert(
            pool,
            format!(
                "INSERT INTO pos_order_items (order_id, name, quantity, unit_price, total, status) \
                 VALUES ({receipt}, 'Coffee', 1, 12.50, 12.50, 'pending')"
            ),
        )
        .await;
        let mut shop = Shop {
            id,
            owner,
            receipt,
            item,
            table: 0,
            floor: 0,
        };
        self.new_places(&mut shop).await;
        shop
    }

    /// Another table and floor, for the next person to change and remove.
    async fn new_places(&self, shop: &mut Shop) {
        let id = shop.id;
        shop.table = insert(
            &self.pool,
            format!(
                "INSERT INTO pos_tables (owner_id, business_id, name, capacity) VALUES ({id}, {id}, 'T1', 4)"
            ),
        )
        .await;
        shop.floor = insert(
            &self.pool,
            format!(
                "INSERT INTO pos_floors (business_id, branch_id, name, sort_order) VALUES ({id}, 1, 'Hall', 1)"
            ),
        )
        .await;
    }

    async fn member(
        &self,
        shop: &Shop,
        name: &str,
        member_type: &str,
        access: Option<(&str, i64)>,
    ) -> i64 {
        let user = person(&self.pool, shop.id, name).await;
        let apps: Vec<String> = access.iter().map(|(app, _)| app.to_string()).collect();
        let roles: Vec<AppRoleAssignmentInput> = access
            .iter()
            .map(|(app, role)| AppRoleAssignmentInput {
                app_id: app.to_string(),
                role_ids: vec![*role],
                source: "explicit".into(),
                status: "active".into(),
                ..Default::default()
            })
            .collect();
        TeamRepository::new(self.pool.clone())
            .upsert_normalized_authorization(
                shop.id,
                shop.owner,
                user,
                &apps,
                member_type,
                "active",
                &roles,
                &[],
            )
            .await
            .unwrap();
        user
    }

    async fn system_role(&self, key: &str) -> i64 {
        sqlx::query_scalar(
            "SELECT id FROM authorization_roles WHERE business_id = 0 AND role_key = ?",
        )
        .bind(key)
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }

    async fn call(
        &self,
        shop: &Shop,
        user: i64,
        signed_in: bool,
        method: &Method,
        path: &str,
        body: &Value,
    ) -> u16 {
        let app = if signed_in {
            self.routes
                .clone()
                .layer(from_fn_with_state(self.identity.clone(), auth_middleware))
        } else {
            let access = self.identity.effective_access(shop.id, user).await.unwrap();
            self.routes.clone().layer(Extension(AuthUser {
                user_id: user,
                business_id: shop.id,
                effective_access: Some(access),
                ..Default::default()
            }))
        };
        let token = self.identity.generate_token(user).await.unwrap();
        let request = Request::builder()
            .method(method)
            .uri(path)
            .header(header::AUTHORIZATION, format!("Bearer {token}"))
            .header("X-Business-Id", shop.id.to_string())
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))
            .unwrap();
        app.oneshot(request).await.unwrap().status().as_u16()
    }

    /// Every table, floor and kitchen item of the business, and the mail sent so far.
    async fn saved(&self, shop: &Shop) -> (Vec<String>, usize) {
        let rows = sqlx::query_scalar(
            "SELECT CONCAT_WS('|', 'table', id, name, capacity, status) FROM pos_tables WHERE business_id = ? \
             UNION ALL \
             SELECT CONCAT_WS('|', 'floor', id, name, sort_order, is_active) FROM pos_floors WHERE business_id = ? \
             UNION ALL \
             SELECT CONCAT_WS('|', 'item', i.id, i.status, o.status) FROM pos_order_items i \
             JOIN pos_orders o ON o.id = i.order_id WHERE o.business_id = ? ORDER BY 1",
        )
        .bind(shop.id)
        .bind(shop.id)
        .bind(shop.id)
        .fetch_all(&self.pool)
        .await
        .unwrap();
        (rows, self.outbox.0.lock().unwrap().len())
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Needs {
    Orders,
    /// Also open to the Menu app.
    TableList,
    LocationSetup,
}

fn routes(shop: &Shop) -> Vec<(Method, String, Value, Needs)> {
    use Needs::{LocationSetup, Orders, TableList};
    let table = json!({"label": "T2", "seats": 2, "status": "reserved"});
    let floor = json!({"branch_id": "1", "name": "Terrace", "sort_order": 2});
    let one_table = format!("{TABLES}/{}", shop.table);
    let one_floor = format!("{FLOORS}/{}", shop.floor);
    let email = format!("{RECEIPTS}/{}/email", shop.receipt);
    let item = format!("{KITCHEN}/{}/items/{}", shop.receipt, shop.item);
    vec![
        (Method::GET, RECEIPTS.into(), Value::Null, Orders),
        (
            Method::POST,
            email,
            json!({"email": "guest@example.invalid"}),
            Orders,
        ),
        (
            Method::GET,
            format!("{KITCHEN}/orders"),
            Value::Null,
            Orders,
        ),
        (Method::PUT, item, json!({"status": "ready"}), Orders),
        (Method::GET, TABLES.into(), Value::Null, TableList),
        (Method::POST, TABLES.into(), table.clone(), LocationSetup),
        (Method::PUT, one_table.clone(), table, LocationSetup),
        (Method::DELETE, one_table, Value::Null, LocationSetup),
        (Method::GET, FLOORS.into(), Value::Null, Orders),
        (Method::POST, FLOORS.into(), floor.clone(), LocationSetup),
        (Method::PUT, one_floor.clone(), floor, LocationSetup),
        (Method::DELETE, one_floor, Value::Null, LocationSetup),
    ]
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to a migrated MySQL fixture"]
async fn each_pos_route_answers_the_roles_that_hold_its_right() {
    let fixture = Fixture::new().await;
    let mut shop = fixture.shop().await;
    let business = shop.id;
    let drawer = insert(
        &fixture.pool,
        format!(
            "INSERT INTO authorization_roles (business_id, app_id, role_key, display_name) \
             VALUES ({business}, 'pos', 'drawer', 'Drawer')"
        ),
    )
    .await;
    insert(
        &fixture.pool,
        format!("INSERT INTO authorization_role_permissions (role_id, permission_key) VALUES ({drawer}, 'pos:cash:view')"),
    )
    .await;

    let mut people = vec![("owner", shop.owner)];
    people.push(("admin", fixture.member(&shop, "admin", "admin", None).await));
    for key in TILL_ROLES {
        let role = fixture.system_role(key).await;
        let user = fixture.member(&shop, key, "member", Some(("pos", role)));
        people.push((key, user.await));
    }
    let menu = fixture.system_role("menu.viewer").await;
    let menu = fixture.member(&shop, "menu", "member", Some(("menu", menu)));
    people.push(("menu", menu.await));
    let drawer = fixture.member(&shop, "drawer", "member", Some(("pos", drawer)));
    people.push(("drawer", drawer.await));

    for (name, user) in people {
        for signed_in in [true, false] {
            fixture.new_places(&mut shop).await;
            for (method, path, body, needs) in routes(&shop) {
                let allowed = match name {
                    "owner" | "admin" | "pos.admin" => true,
                    "menu" => needs == Needs::TableList,
                    "drawer" => false,
                    _ => needs != Needs::LocationSetup,
                };
                let before = fixture.saved(&shop).await;
                let status = fixture
                    .call(&shop, user, signed_in, &method, &path, &body)
                    .await;
                let what = format!("{name} {method} {path}, signed in: {signed_in}");
                assert_eq!(status, if allowed { 200 } else { 403 }, "{what}");
                if !allowed {
                    assert_eq!(fixture.saved(&shop).await, before, "{what}");
                }
            }
        }
    }
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to a migrated MySQL fixture"]
async fn pos_routes_stay_within_the_business() {
    let fixture = Fixture::new().await;
    let shop = fixture.shop().await;
    let other = fixture.shop().await;
    let before = fixture.saved(&other).await;
    for (method, path, body, _) in routes(&other) {
        if method == Method::GET || path == TABLES || path == FLOORS {
            continue;
        }
        let status = fixture
            .call(&shop, shop.owner, true, &method, &path, &body)
            .await;
        // Removing a table and changing a floor answer 200 without finding a row.
        let expected = if path.starts_with(FLOORS) || method == Method::DELETE {
            200
        } else {
            404
        };
        assert_eq!(status, expected, "{method} {path}");
    }
    assert_eq!(fixture.saved(&other).await, before);
}
