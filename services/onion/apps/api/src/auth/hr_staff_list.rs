//! Who reads the HR staff list, through the real sign-in check, with roles
//! saved the way the Team screen saves them. HR plans shifts with this list,
//! so whoever manages employees reads it while the company directory is off.
//! Everybody else, and the directory itself, stays behind the switch.

use super::*;
use axum::body::Body;
use axum::middleware::from_fn_with_state;
use onion_hr_core::application::CoreService;
use onion_hr_core::infrastructure::SqlxCoreRepository;
use onion_hr_staff::application::StaffService;
use onion_hr_staff::infrastructure::SqlxStaffRepository;
use onion_hub_admin::team::domain::AppRoleAssignmentInput;
use onion_hub_admin::team::TeamRepository;
use onion_identity::infrastructure::IdentityRepository;
use onion_platform::tenant::TenantResolver;
use serde_json::{json, Value};
use sqlx::mysql::MySqlPool;
use std::time::Duration;
use tower::ServiceExt;

const STAFF_LIST: &str = "/hr/staff/v1/staff";
const DIRECTORY: &str = "/hr/staff/v1/staff/directory?page=1&page_size=1";
const OFF: &str = "directory_disabled";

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

async fn user(pool: &MySqlPool, business: i64, name: &str) -> i64 {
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
    user
}

/// A new business with one staff member with pay and a home address on file.
async fn business(pool: &MySqlPool, staff_name: &str) -> (i64, i64) {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let business = insert(
        pool,
        format!("INSERT INTO businesses (name, owner_id) VALUES ('HR staff list {stamp}', 0)"),
    )
    .await;
    let owner = user(pool, business, "owner").await;
    sqlx::query("UPDATE businesses SET owner_id = ? WHERE id = ?")
        .bind(owner)
        .bind(business)
        .execute(pool)
        .await
        .unwrap();
    insert(
        pool,
        format!(
            "INSERT INTO hr_staff (owner_id, business_id, first_name, last_name, email, role, \
               status, salary, address, start_date, apps) \
             VALUES ({business}, {business}, '{staff_name}', 'Staff', \
               '{staff_name}-{business}@example.invalid', 'Barista', 'active', 1234.00, \
               'Home street 1', '2026-01-01', '[]')"
        ),
    )
    .await;
    (business, owner)
}

async fn set_directory(pool: &MySqlPool, business: i64, on: bool) {
    sqlx::query(
        "INSERT INTO hr_company_config (owner_id, business_id, directory_enabled) VALUES (?, ?, ?) \
         ON DUPLICATE KEY UPDATE directory_enabled = VALUES(directory_enabled)",
    )
    .bind(business)
    .bind(business)
    .bind(on)
    .execute(pool)
    .await
    .unwrap();
}

async fn system_role(pool: &MySqlPool, key: &str) -> i64 {
    sqlx::query_scalar("SELECT id FROM authorization_roles WHERE business_id = 0 AND role_key = ?")
        .bind(key)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// A member of the business with one app and, when given, one system role in it.
async fn member(pool: &MySqlPool, business: i64, name: &str, app: &str, role: Option<&str>) -> i64 {
    let user = user(pool, business, name).await;
    let mut profiles = Vec::new();
    if let Some(role) = role {
        profiles.push(AppRoleAssignmentInput {
            app_id: app.into(),
            role_ids: vec![system_role(pool, role).await],
            source: "explicit".into(),
            status: "active".into(),
            ..Default::default()
        });
    }
    let owner: i64 = sqlx::query_scalar("SELECT owner_id FROM businesses WHERE id = ?")
        .bind(business)
        .fetch_one(pool)
        .await
        .unwrap();
    TeamRepository::new(pool.clone())
        .upsert_normalized_authorization(
            business,
            owner,
            user,
            &[app.to_string()],
            "member",
            "active",
            &profiles,
            &[],
        )
        .await
        .unwrap();
    user
}

/// A member whose only right to manage employees is a legacy HR role
/// (`hr_roles` and `hr_employee_roles`), next to the plain HR employee role.
async fn legacy_hr_admin(pool: &MySqlPool, business: i64, payroll: bool) -> i64 {
    let name = if payroll { "payroll" } else { "legacy" };
    let user = member(pool, business, name, "hr", Some("hr.employee")).await;
    let employee = insert(
        pool,
        format!(
            "INSERT INTO hr_employees (owner_id, business_id, user_id, first_name, last_name, email, status) \
             VALUES ({business}, {business}, {user}, 'Legacy', 'Admin', \
               '{name}-{business}@example.invalid', 'active')"
        ),
    )
    .await;
    let role = insert(
        pool,
        format!(
            "INSERT INTO hr_roles (owner_id, business_id, name, permissions) \
             VALUES ({business}, {business}, 'Legacy HR {name}', \
               '{{\"manage_employees\": true, \"manage_payroll\": {payroll}, \"view_directory\": true}}')"
        ),
    )
    .await;
    insert(
        pool,
        format!(
            "INSERT INTO hr_employee_roles (owner_id, business_id, employee_id, role_id) \
             VALUES ({business}, {business}, {employee}, {role})"
        ),
    )
    .await;
    user
}

fn shown(value: &Value) -> bool {
    match value {
        Value::Number(number) => number.as_f64().is_some_and(|amount| amount != 0.0),
        Value::String(text) => !text.is_empty() && text.parse::<f64>().map_or(true, |n| n != 0.0),
        _ => false,
    }
}

#[derive(Clone, Copy, Debug)]
struct Want {
    /// The refusal code of the staff list, or None when it answers.
    list: Option<&'static str>,
    /// The refusal code of the directory, or None when it answers.
    directory: Option<&'static str>,
    /// Pay and home address in the list.
    sensitive: bool,
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn staff_list_follows_the_role_and_the_directory_switch() {
    let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    let identity = Arc::new(IdentityService::new(
        IdentityRepository::new(pool.clone()),
        String::new(),
        Duration::ZERO,
    ));
    let tenant = Arc::new(BoundBusiness);
    let core = Arc::new(CoreService::new(
        Arc::new(SqlxCoreRepository::new(pool.clone())),
        tenant.clone(),
    ));
    let staff = onion_hr_staff::api::router(Arc::new(StaffService::new(
        Arc::new(SqlxStaffRepository::new(pool.clone())),
        tenant,
        Some(core),
    )))
    .layer(from_fn_with_state(identity.clone(), auth_middleware));

    let call = |user: i64, business: i64, uri: &'static str| {
        let (identity, staff) = (identity.clone(), staff.clone());
        async move {
            let token = identity.generate_token(user).await.unwrap();
            let response = staff
                .oneshot(
                    Request::builder()
                        .method(Method::GET)
                        .uri(uri)
                        .header(header::AUTHORIZATION, format!("Bearer {token}"))
                        .header("X-Business-Id", business.to_string())
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            let status = response.status();
            let bytes = axum::body::to_bytes(response.into_body(), 65536)
                .await
                .unwrap();
            (
                status,
                serde_json::from_slice::<Value>(&bytes).unwrap_or(Value::Null),
            )
        }
    };

    for (switch, saved) in [
        ("never set", None),
        ("off", Some(false)),
        ("on", Some(true)),
    ] {
        let on = saved == Some(true);
        let (first, owner) = business(&pool, "Alex").await;
        let (second, other_owner) = business(&pool, "Robin").await;
        if let Some(saved) = saved {
            set_directory(&pool, first, saved).await;
        }

        let off = if on { None } else { Some(OFF) };
        let manages = Want {
            list: None,
            directory: off,
            sensitive: false,
        };
        let reads = Want {
            list: off,
            directory: off,
            sensitive: false,
        };
        let legacy_payroll = Want {
            sensitive: true,
            ..reads
        };
        let pay = Want {
            sensitive: true,
            ..manages
        };

        let people = [
            ("owner", owner, pay),
            (
                "HR admin",
                member(&pool, first, "admin", "hr", Some("hr.admin")).await,
                pay,
            ),
            (
                "HR manager",
                member(&pool, first, "manager", "hr", Some("hr.manager")).await,
                manages,
            ),
            (
                "HR employee",
                member(&pool, first, "employee", "hr", Some("hr.employee")).await,
                reads,
            ),
            (
                "HR viewer",
                member(&pool, first, "viewer", "hr", Some("hr.viewer")).await,
                reads,
            ),
            // Legacy grants are left out of the exception on purpose: the
            // switch still applies to them.
            (
                "legacy HR admin",
                legacy_hr_admin(&pool, first, false).await,
                reads,
            ),
            (
                "legacy payroll admin",
                legacy_hr_admin(&pool, first, true).await,
                legacy_payroll,
            ),
        ];

        for (name, user, want) in people {
            let (status, body) = call(user, first, STAFF_LIST).await;
            match want.list {
                Some(code) => {
                    assert_eq!(status, StatusCode::FORBIDDEN, "{switch} {name}: {body}");
                    assert_eq!(body["code"], code, "{switch} {name}: {body}");
                    assert!(body.get("staff").is_none(), "{switch} {name}: {body}");
                }
                None => {
                    assert_eq!(status, StatusCode::OK, "{switch} {name}: {body}");
                    let rows = body["staff"].as_array().unwrap();
                    assert_eq!(rows.len(), 1, "{switch} {name}: only Alex: {body}");
                    let row = &rows[0];
                    assert_eq!(row["first_name"], "Alex", "{switch} {name}: {row}");
                    assert_eq!(
                        shown(&row["salary"]),
                        want.sensitive,
                        "{switch} {name}: pay: {row}"
                    );
                    assert_eq!(
                        shown(&row["address"]),
                        want.sensitive,
                        "{switch} {name}: home address: {row}"
                    );
                }
            }

            let (status, body) = call(user, first, DIRECTORY).await;
            match want.directory {
                Some(code) => {
                    assert_eq!(
                        status,
                        StatusCode::FORBIDDEN,
                        "{switch} {name} directory: {body}"
                    );
                    assert_eq!(body["code"], code, "{switch} {name} directory: {body}");
                }
                None => assert_eq!(status, StatusCode::OK, "{switch} {name} directory: {body}"),
            }
        }

        // A member of another app, such as sales, never reads the list: behind the
        // switch, and with the switch on because it holds no HR permission.
        let sales = member(&pool, first, "sales", "crm", Some("crm.manager")).await;
        let (status, body) = call(sales, first, STAFF_LIST).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{switch} sales: {body}");
        assert!(body.get("staff").is_none(), "{switch} sales: {body}");

        // Each business sees only its own people, and an owner cannot read another business.
        let (status, body) = call(other_owner, second, STAFF_LIST).await;
        assert_eq!(status, StatusCode::OK, "{switch} other owner: {body}");
        let rows = body["staff"].as_array().unwrap();
        assert_eq!(rows.len(), 1, "{switch} other owner: {body}");
        assert_eq!(
            rows[0]["first_name"], "Robin",
            "{switch} other owner: {body}"
        );
        let (status, body) = call(other_owner, first, STAFF_LIST).await;
        assert_ne!(status, StatusCode::OK, "{switch} crossed: {body}");
        assert!(body.get("staff").is_none(), "{switch} crossed: {body}");
    }
}

/// The staff edit form hides pay, home address, emergency contact and notes
/// from everyone without the app grant and sends them as zero or empty text.
#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn saving_staff_without_the_app_grant_keeps_the_confidential_fields() {
    let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    let identity = Arc::new(IdentityService::new(
        IdentityRepository::new(pool.clone()),
        String::new(),
        Duration::ZERO,
    ));
    let tenant = Arc::new(BoundBusiness);
    let core = Arc::new(CoreService::new(
        Arc::new(SqlxCoreRepository::new(pool.clone())),
        tenant.clone(),
    ));
    let router = onion_hr_staff::api::router(Arc::new(StaffService::new(
        Arc::new(SqlxStaffRepository::new(pool.clone())),
        tenant,
        Some(core),
    )))
    .layer(from_fn_with_state(identity.clone(), auth_middleware));

    let (business, owner) = business(&pool, "Alex").await;
    let staff: i64 = sqlx::query_scalar("SELECT id FROM hr_staff WHERE business_id = ?")
        .bind(business)
        .fetch_one(&pool)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE hr_staff SET phone = '111', salary = 1234.50, hourly_rate = 12.50, \
           overtime_rate = 18.75, \
           emergency_contact_name = 'Sam', emergency_contact_phone = '222', notes = 'Private' \
         WHERE id = ?",
    )
    .bind(staff)
    .execute(&pool)
    .await
    .unwrap();

    let call = |user: i64, method: Method, body: Body| {
        let (identity, router) = (identity.clone(), router.clone());
        async move {
            let token = identity.generate_token(user).await.unwrap();
            let response = router
                .oneshot(
                    Request::builder()
                        .method(method)
                        .uri(format!("/hr/staff/v1/staff/{staff}"))
                        .header(header::AUTHORIZATION, format!("Bearer {token}"))
                        .header("X-Business-Id", business.to_string())
                        .header(header::CONTENT_TYPE, "application/json")
                        .body(body)
                        .unwrap(),
                )
                .await
                .unwrap();
            let status = response.status();
            let bytes = axum::body::to_bytes(response.into_body(), 65536)
                .await
                .unwrap();
            let body = serde_json::from_slice::<Value>(&bytes).unwrap_or(Value::Null);
            assert_eq!(status, StatusCode::OK, "{body}");
            body
        }
    };
    let form = |phone: &str, confidential: &Value| {
        let mut form = json!({
            "department_id": "0", "manager_staff_id": "0", "first_name": "Alex",
            "last_name": "Staff", "email": "alex@example.invalid", "phone": phone,
            "role": "Barista", "employment_type": "full_time", "status": "active",
            "end_date": "", "apps": "[]", "photo_url": "", "bio": "",
        });
        let fields = confidential.as_object().unwrap().clone();
        form.as_object_mut().unwrap().extend(fields);
        Body::from(form.to_string())
    };
    let assert_stored = |shown: Value, phone: &str, confidential: &Value| {
        let row = &shown["staff"];
        assert_eq!(row["phone"], phone, "{row}");
        for (field, want) in confidential.as_object().unwrap() {
            assert_eq!(&row[field], want, "{field}: {row}");
        }
    };

    let stored = json!({
        "salary": 1234.5, "hourly_rate": 12.5, "overtime_rate": 18.75,
        "address": "Home street 1", "emergency_contact_name": "Sam",
        "emergency_contact_phone": "222", "notes": "Private",
    });
    let hidden = json!({
        "salary": 0.0, "hourly_rate": 0.0, "overtime_rate": 0.0, "address": "",
        "emergency_contact_name": "", "emergency_contact_phone": "", "notes": "",
    });
    let changed = json!({
        "salary": 2000.5, "hourly_rate": 20.5, "overtime_rate": 30.75,
        "address": "Home street 2", "emergency_contact_name": "Kim",
        "emergency_contact_phone": "444", "notes": "Changed",
    });

    // An HR manager with a legacy payroll role reads the fields, but the form
    // hides them, so an ordinary save leaves them alone.
    let payroll = legacy_hr_admin(&pool, business, true).await;
    let manager = AppRoleAssignmentInput {
        app_id: "hr".into(),
        role_ids: vec![system_role(&pool, "hr.manager").await],
        source: "explicit".into(),
        status: "active".into(),
        ..Default::default()
    };
    TeamRepository::new(pool.clone())
        .upsert_normalized_authorization(
            business,
            owner,
            payroll,
            &["hr".to_string()],
            "member",
            "active",
            &[manager],
            &[],
        )
        .await
        .unwrap();
    call(payroll, Method::PUT, form("333", &hidden)).await;
    let shown = call(payroll, Method::GET, Body::empty()).await;
    assert_stored(shown, "333", &stored);

    let admin = member(&pool, business, "admin", "hr", Some("hr.admin")).await;
    call(admin, Method::PUT, form("555", &changed)).await;
    let shown = call(admin, Method::GET, Body::empty()).await;
    assert_stored(shown, "555", &changed);
}
