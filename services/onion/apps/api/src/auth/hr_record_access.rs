//! Who reads one-on-ones and staff documents, through the real sign-in check,
//! with roles saved the way the Team screen saves them.

use super::*;
use axum::body::Body;
use axum::extract::Extension;
use axum::middleware::from_fn_with_state;
use axum::Router;
use onion_hr_documents::application::DocumentsService;
use onion_hr_documents::infrastructure::SqlxDocumentRepository;
use onion_hr_one_on_ones::application::OneOnOnesService;
use onion_hr_one_on_ones::infrastructure::SqlxOneOnOneRepository;
use onion_hub_admin::team::domain::AppRoleAssignmentInput;
use onion_hub_admin::team::TeamRepository;
use onion_identity::infrastructure::IdentityRepository;
use onion_platform::authorization::EffectiveAppAccess;
use onion_platform::tenant::TenantResolver;
use serde_json::{json, Value};
use sqlx::mysql::MySqlPool;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use tower::ServiceExt;

const ONE_ON_ONES: &str = "/hr/one-on-one/v1/one-on-ones";
const DOCUMENTS: &str = "/hr/document/v1/documents";
const EVERYONE: [&str; 5] = ["owner", "admin", "hr_admin", "hr_manager", "sensitive"];

struct BoundBusiness;

#[async_trait::async_trait]
impl TenantResolver for BoundBusiness {
    async fn resolve_business_id(&self, business_id: i64, _: i64) -> Result<i64, String> {
        Ok(business_id)
    }
}

async fn insert(pool: &MySqlPool, sql: String) -> i64 {
    sqlx::query(sqlx::AssertSqlSafe(sql.as_str()))
        .execute(pool)
        .await
        .unwrap()
        .last_insert_id() as i64
}

/// Ids cross the wire as numbers or as int64 strings.
fn id(value: &Value) -> i64 {
    value
        .as_i64()
        .or_else(|| value.as_str().and_then(|text| text.parse().ok()))
        .unwrap_or_else(|| panic!("not an id: {value}"))
}

/// The ids in order. A contract answer leaves an empty list out.
fn ids(list: &Value) -> Vec<i64> {
    if list.is_null() {
        return Vec::new();
    }
    let mut found: Vec<i64> = list
        .as_array()
        .unwrap_or_else(|| panic!("not a list: {list}"))
        .iter()
        .map(|row| id(&row["id"]))
        .collect();
    found.sort_unstable();
    found
}

#[derive(Clone, Copy)]
struct Person {
    business: i64,
    user: i64,
    employee: i64,
    staff: i64,
}

static WORLDS: AtomicU64 = AtomicU64::new(0);

struct World {
    pool: MySqlPool,
    identity: Arc<IdentityService>,
    router: Router,
    first: i64,
    second: i64,
    people: HashMap<&'static str, Person>,
}

async fn person(pool: &MySqlPool, business: i64, name: &str) -> Person {
    let email = format!("{name}-{business}@example.invalid");
    let user = insert(
        pool,
        format!(
            "INSERT INTO users (email, password_hash, full_name, business_id) \
             VALUES ('{email}', '', '{name}', {business})"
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
    let employee = insert(
        pool,
        format!(
            "INSERT INTO hr_employees (owner_id, business_id, user_id, first_name, last_name, email, status) \
             VALUES ({business}, {business}, {user}, '{name}', 'Test', '{email}', 'active')"
        ),
    )
    .await;
    let staff = insert(
        pool,
        format!(
            "INSERT INTO hr_staff (owner_id, business_id, user_id, employee_id, first_name, last_name, \
               email, role, status, start_date, apps) \
             VALUES ({business}, {business}, {user}, {employee}, '{name}', 'Test', '{email}', \
               'Barista', 'active', '2026-01-01', '[]')"
        ),
    )
    .await;
    Person {
        business,
        user,
        employee,
        staff,
    }
}

async fn system_role(pool: &MySqlPool, key: &str) -> i64 {
    sqlx::query_scalar("SELECT id FROM authorization_roles WHERE business_id = 0 AND role_key = ?")
        .bind(key)
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn join(pool: &MySqlPool, who: Person, member_type: &str, app: &str, role: Option<i64>) {
    let owner: i64 = sqlx::query_scalar("SELECT owner_id FROM businesses WHERE id = ?")
        .bind(who.business)
        .fetch_one(pool)
        .await
        .unwrap();
    let apps: Vec<String> = (!app.is_empty())
        .then(|| app.to_string())
        .into_iter()
        .collect();
    let profiles: Vec<AppRoleAssignmentInput> = role
        .into_iter()
        .map(|role| AppRoleAssignmentInput {
            app_id: app.into(),
            role_ids: vec![role],
            source: "explicit".into(),
            status: "active".into(),
            ..Default::default()
        })
        .collect();
    TeamRepository::new(pool.clone())
        .upsert_normalized_authorization(
            who.business,
            owner,
            who.user,
            &apps,
            member_type,
            "active",
            &profiles,
            &[],
        )
        .await
        .unwrap();
}

impl World {
    async fn new() -> Self {
        let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
            .await
            .unwrap();
        let mut businesses = Vec::new();
        let mut people = HashMap::new();
        for owner_name in ["owner", "other_owner"] {
            let unique = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let world = WORLDS.fetch_add(1, Ordering::Relaxed);
            let business = insert(
                &pool,
                format!(
                    "INSERT INTO businesses (name, owner_id) \
                     VALUES ('HR records {unique} {world}', 0)"
                ),
            )
            .await;
            // Staff and employee rows have numbers of their own. Keep them far
            // apart, so a mix-up of the two cannot pass by luck.
            let highest: i64 = sqlx::query_scalar(
                "SELECT GREATEST((SELECT COALESCE(MAX(id), 0) FROM hr_employees), \
                   (SELECT COALESCE(MAX(id), 0) FROM hr_staff))",
            )
            .fetch_one(&pool)
            .await
            .unwrap();
            let apart = highest + 1000 + (unique % 100_000) as i64 + 100_000 * world as i64;
            insert(
                &pool,
                format!(
                    "INSERT INTO hr_staff (id, owner_id, business_id, first_name, last_name, email, \
                       role, start_date, apps) \
                     VALUES ({apart}, {business}, {business}, 'No', 'Account', '', 'Barista', \
                       '2026-01-01', '[]')"
                ),
            )
            .await;
            let owner = person(&pool, business, owner_name).await;
            sqlx::query("UPDATE businesses SET owner_id = ? WHERE id = ?")
                .bind(owner.user)
                .bind(business)
                .execute(&pool)
                .await
                .unwrap();
            people.insert(owner_name, owner);
            businesses.push(business);
        }
        let (first, second) = (businesses[0], businesses[1]);
        let sensitive = insert(
            &pool,
            format!(
                "INSERT INTO authorization_roles (business_id, app_id, role_key, display_name) \
                 VALUES ({first}, 'hr', 'records', 'Records')"
            ),
        )
        .await;
        insert(
            &pool,
            format!(
                "INSERT INTO authorization_role_permissions (role_id, permission_key) \
                 VALUES ({sensitive}, 'hr:employees:view'), ({sensitive}, 'hr:employees:sensitive_view')"
            ),
        )
        .await;
        let manager = system_role(&pool, "hr.manager").await;
        for (name, home, member_type, app, role) in [
            ("admin", first, "admin", "", None),
            (
                "hr_admin",
                first,
                "member",
                "hr",
                Some(system_role(&pool, "hr.admin").await),
            ),
            ("hr_manager", first, "member", "hr", Some(manager)),
            ("sensitive", first, "member", "hr", Some(sensitive)),
            ("employee", first, "member", "hr", None),
            ("colleague", first, "member", "hr", None),
            (
                "sales",
                first,
                "member",
                "crm",
                Some(system_role(&pool, "crm.manager").await),
            ),
            ("elsewhere", second, "member", "hr", Some(manager)),
        ] {
            let who = person(&pool, home, name).await;
            join(&pool, who, member_type, app, role).await;
            people.insert(name, who);
        }
        let identity = Arc::new(IdentityService::new(
            IdentityRepository::new(pool.clone()),
            String::new(),
            Duration::ZERO,
        ));
        let tenant = Arc::new(BoundBusiness);
        let router = onion_hr_one_on_ones::api::router(Arc::new(OneOnOnesService::new(
            Arc::new(SqlxOneOnOneRepository::new(pool.clone())),
            tenant.clone(),
        )))
        .merge(onion_hr_documents::api::router(Arc::new(
            DocumentsService::new(Arc::new(SqlxDocumentRepository::new(pool.clone())), tenant),
        )))
        .layer(from_fn_with_state(identity.clone(), auth_middleware));
        Self {
            pool,
            identity,
            router,
            first,
            second,
            people,
        }
    }

    async fn call(
        &self,
        name: &str,
        method: Method,
        uri: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        self.call_in(self.people[name].business, name, method, uri, body)
            .await
    }

    async fn call_in(
        &self,
        business: i64,
        name: &str,
        method: Method,
        uri: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let token = self
            .identity
            .generate_token(self.people[name].user)
            .await
            .unwrap();
        let response = self
            .router
            .clone()
            .oneshot(
                Request::builder()
                    .method(method)
                    .uri(uri)
                    .header(header::AUTHORIZATION, format!("Bearer {token}"))
                    .header("X-Business-Id", business.to_string())
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(body.map_or_else(Body::empty, |body| Body::from(body.to_string())))
                    .unwrap(),
            )
            .await
            .unwrap();
        let status = response.status();
        let bytes = axum::body::to_bytes(response.into_body(), 1 << 20)
            .await
            .unwrap();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    async fn get(&self, name: &str, uri: &str) -> Value {
        let (status, body) = self.call(name, Method::GET, uri, None).await;
        assert_eq!(status, StatusCode::OK, "{name} {uri}: {body}");
        body
    }
}

fn member_of_hr(permissions: &[&str]) -> AuthUser {
    AuthUser {
        user_id: 7,
        business_id: 1,
        effective_access: Some(EffectiveAccess {
            business_id: 1,
            apps: vec![EffectiveAppAccess {
                app_id: APP_HR.into(),
                licensed: true,
                has_access: true,
                permissions: permissions.iter().map(ToString::to_string).collect(),
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    }
}

#[tokio::test]
async fn one_on_ones_handlers_use_hr_manage() {
    // Never connects: the refusal comes before the first query.
    let pool = MySqlPool::connect_lazy("mysql://nobody@127.0.0.1:1/none").unwrap();
    let router = onion_hr_one_on_ones::api::router(Arc::new(OneOnOnesService::new(
        Arc::new(SqlxOneOnOneRepository::new(pool)),
        Arc::new(BoundBusiness),
    )))
    .layer(Extension(member_of_hr(&[
        "hr:employees:view",
        "hr:employees:sensitive_view",
    ])));
    for method in [Method::GET, Method::POST] {
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .method(method.clone())
                    .uri(ONE_ON_ONES)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::FORBIDDEN, "{method}");
    }
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn one_on_ones_belong_to_hr_managers() {
    let world = World::new().await;
    let (first, second) = (world.first, world.second);
    let people = &world.people;
    let meeting = insert(
        &world.pool,
        format!(
            "INSERT INTO hr_one_on_ones (owner_id, business_id, manager_id, staff_id, scheduled_at, notes) \
             VALUES ({first}, {first}, {}, {}, '2026-01-02 09:00:00', 'Notes')",
            people["colleague"].staff, people["employee"].staff
        ),
    )
    .await;
    let request = |manager: i64, staff: i64| {
        json!({
            "manager_id": manager.to_string(),
            "staff_id": staff.to_string(),
            "scheduled_at": "2026-01-03T09:00:00Z",
        })
    };
    let ours = request(people["colleague"].staff, people["employee"].staff);

    // The two people in the meeting have no say in it unless they manage HR.
    for name in ["sensitive", "employee", "colleague", "sales"] {
        for (method, body) in [(Method::GET, None), (Method::POST, Some(ours.clone()))] {
            let (status, body) = world.call(name, method.clone(), ONE_ON_ONES, body).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{name} {method}: {body}");
        }
    }
    let mut expected = vec![meeting];
    for name in ["owner", "admin", "hr_admin", "hr_manager"] {
        let list = world.get(name, ONE_ON_ONES).await;
        assert_eq!(ids(&list["one_on_ones"]), expected, "{name}");
        let (status, body) = world
            .call(name, Method::POST, ONE_ON_ONES, Some(ours.clone()))
            .await;
        assert_eq!(status, StatusCode::OK, "{name}: {body}");
        expected.push(id(&body["id"]));
    }

    let list = world.get("elsewhere", ONE_ON_ONES).await;
    assert_eq!(ids(&list["one_on_ones"]), Vec::<i64>::new());
    let (status, _) = world
        .call("elsewhere", Method::POST, ONE_ON_ONES, Some(ours))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = world
        .call_in(first, "elsewhere", Method::GET, ONE_ON_ONES, None)
        .await;
    assert_ne!(status, StatusCode::OK);
    let stored: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM hr_one_on_ones WHERE business_id IN (?, ?)")
            .bind(first)
            .bind(second)
            .fetch_one(&world.pool)
            .await
            .unwrap();
    assert_eq!(stored, expected.len() as i64);
}

async fn file(world: &World, business: i64, employee: i64, title: &str, days: i64) -> i64 {
    insert(
        &world.pool,
        format!(
            "INSERT INTO hr_employee_documents \
               (owner_id, business_id, employee_id, document_type, title, storage_mode, file_url, expiry_date) \
             VALUES ({business}, {business}, {employee}, 'contract', '{title}', 'stored', \
               'https://files.example.invalid/{title}', DATE_ADD(CURDATE(), INTERVAL {days} DAY))"
        ),
    )
    .await
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn staff_documents_open_to_hr_and_to_the_person_they_belong_to() {
    let world = World::new().await;
    let (first, second) = (world.first, world.second);
    let own = world.people["employee"];
    let colleague = world.people["colleague"];
    assert_ne!(own.staff, own.employee);

    // The employee's papers sit between a colleague's in every order.
    let mut mine = Vec::new();
    let mut theirs = Vec::new();
    for round in 1..=3 {
        theirs.push(file(&world, first, colleague.employee, "theirs", round).await);
        mine.push(file(&world, first, own.employee, "mine", round).await);
        theirs.push(file(&world, first, colleague.employee, "theirs", round).await);
    }
    let later = file(&world, first, own.employee, "later", 90).await;
    // A paper filed under the number of the employee's staff row is not theirs.
    theirs.push(file(&world, first, own.staff, "staff number", 1).await);
    let foreign = file(
        &world,
        second,
        world.people["elsewhere"].employee,
        "foreign",
        1,
    )
    .await;
    let mut all: Vec<i64> = mine.iter().chain(&theirs).copied().collect();
    all.push(later);
    all.sort_unstable();
    let expiring: Vec<i64> = all.iter().copied().filter(|row| *row != later).collect();
    let mut mine_all = mine.clone();
    mine_all.push(later);

    for name in EVERYONE {
        assert_eq!(
            ids(&world.get(name, "/hr/documents?limit=100").await),
            all,
            "{name}"
        );
        assert_eq!(
            ids(&world.get(name, "/hr/documents/expiring?limit=100").await),
            expiring,
            "{name}"
        );
        let page = world
            .get(
                name,
                &format!(
                    "/hr/documents?employee_id={}&limit=2&offset=0",
                    colleague.employee
                ),
            )
            .await;
        assert_eq!(page["total"], 6, "{name}");
        assert_eq!(page["documents"].as_array().unwrap().len(), 2, "{name}");
        let one = world
            .get(name, &format!("/hr/documents/{}", theirs[0]))
            .await;
        assert_eq!(id(&one["document"]["id"]), theirs[0], "{name}");
        let (status, _) = world
            .call(name, Method::GET, &format!("/hr/documents/{foreign}"), None)
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{name}");
    }

    // The employee: own papers only, in pages that count only their own.
    assert_eq!(ids(&world.get("employee", "/hr/documents").await), mine_all);
    assert_eq!(
        ids(&world.get("employee", "/hr/documents/expiring").await),
        mine
    );
    let mut seen = Vec::new();
    for (offset, length) in [(0, 3), (3, 1), (6, 0)] {
        let uri = format!("/hr/documents?limit=3&offset={offset}");
        let page = ids(&world.get("employee", &uri).await);
        assert_eq!(page.len(), length, "{uri}");
        let uri = format!("{uri}&employee_id={}", own.employee);
        let numbered = world.get("employee", &uri).await;
        assert_eq!(numbered["total"], 4, "{uri}");
        assert_eq!(ids(&numbered["documents"]), page, "{uri}");
        seen.extend(page);
    }
    seen.sort_unstable();
    assert_eq!(seen, mine_all);
    let uri = "/hr/documents/expiring?limit=2&offset=2";
    assert_eq!(ids(&world.get("employee", uri).await), [mine[2]]);

    // Another person's papers look exactly like papers that do not exist.
    let missing = world
        .get("employee", "/hr/documents?employee_id=999999999")
        .await;
    let other = world
        .get(
            "employee",
            &format!("/hr/documents?employee_id={}", colleague.employee),
        )
        .await;
    assert_eq!(other, missing);
    assert_eq!(other["total"], 0);
    let missing = world
        .call("employee", Method::GET, "/hr/documents/999999999", None)
        .await;
    assert_eq!(missing.0, StatusCode::NOT_FOUND);
    for row in [theirs[0], *theirs.last().unwrap(), foreign] {
        let answer = world
            .call(
                "employee",
                Method::GET,
                &format!("/hr/documents/{row}"),
                None,
            )
            .await;
        assert_eq!(answer, missing, "{row}");
    }
    let one = world
        .get("employee", &format!("/hr/documents/{}", mine[0]))
        .await;
    assert_eq!(id(&one["document"]["id"]), mine[0]);

    // No HR, or another business: nothing.
    for uri in [
        "/hr/documents".to_string(),
        "/hr/documents/expiring".into(),
        format!("/hr/documents/{}", theirs[0]),
        DOCUMENTS.into(),
    ] {
        let (status, _) = world.call("sales", Method::GET, &uri, None).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "sales {uri}");
        let (status, _) = world
            .call_in(first, "elsewhere", Method::GET, &uri, None)
            .await;
        assert_ne!(status, StatusCode::OK, "elsewhere {uri}");
    }
    assert_eq!(
        ids(&world.get("elsewhere", "/hr/documents").await),
        [foreign]
    );

    // Adding and removing stays with HR managers.
    let upload = json!({
        "employee_id": own.employee,
        "document_type": "contract",
        "title": "Added",
        "storage_mode": "linked",
        "external_url": "https://files.example.invalid/added",
    });
    for name in ["sensitive", "employee", "sales"] {
        for (method, uri, body) in [
            (
                Method::POST,
                "/hr/documents".to_string(),
                Some(upload.clone()),
            ),
            (Method::DELETE, format!("/hr/documents/{}", mine[0]), None),
            (
                Method::POST,
                DOCUMENTS.into(),
                Some(json!({"name": "Added"})),
            ),
        ] {
            let (status, _) = world.call(name, method, &uri, body).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{name} {uri}");
        }
    }
    let (status, body) = world
        .call("hr_manager", Method::POST, "/hr/documents", Some(upload))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let added = id(&body["document"]["id"]);
    world
        .get("employee", &format!("/hr/documents/{added}"))
        .await;
    let (status, _) = world
        .call(
            "hr_manager",
            Method::DELETE,
            &format!("/hr/documents/{added}"),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn documents_filed_by_staff_row_follow_the_same_rule() {
    let world = World::new().await;
    let (first, second) = (world.first, world.second);
    let own = world.people["employee"];
    let colleague = world.people["colleague"];
    // Someone linked through the employee record alone still owns their papers.
    let linked = world.people["sensitive"];
    sqlx::query("UPDATE hr_staff SET user_id = NULL WHERE id = ?")
        .bind(own.staff)
        .execute(&world.pool)
        .await
        .unwrap();
    let mut rows = Vec::new();
    for (business, staff) in [
        (first, own.staff.to_string()),
        (first, colleague.staff.to_string()),
        (first, linked.staff.to_string()),
        (first, own.employee.to_string()),
        (first, "NULL".into()),
        (second, "NULL".into()),
    ] {
        rows.push(
            insert(
                &world.pool,
                format!(
                    "INSERT INTO hr_documents (owner_id, business_id, staff_id, name) \
                     VALUES ({business}, {business}, {staff}, 'Paper')"
                ),
            )
            .await,
        );
    }
    let everyone = |body: Value| ids(&body["documents"]);
    for name in EVERYONE {
        assert_eq!(
            everyone(world.get(name, DOCUMENTS).await),
            rows[..5],
            "{name}"
        );
    }
    // Rows that name nobody are company papers: every HR reader keeps them.
    assert_eq!(
        everyone(world.get("employee", DOCUMENTS).await),
        [rows[0], rows[4]]
    );
    assert_eq!(
        everyone(world.get("colleague", DOCUMENTS).await),
        [rows[1], rows[4]]
    );
    assert_eq!(everyone(world.get("elsewhere", DOCUMENTS).await), [rows[5]]);
}
