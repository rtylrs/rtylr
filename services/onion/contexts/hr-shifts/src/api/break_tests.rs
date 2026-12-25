use super::*;
use crate::infrastructure::SqlxShiftRepository;
use axum::body::Body;
use onion_platform::authorization::{EffectiveAccess, EffectiveAppAccess};
use onion_platform::tenant::TenantResolver;
use serde_json::{json, Value};
use sqlx::mysql::MySqlPoolOptions;

struct Tenant;

#[async_trait::async_trait]
impl TenantResolver for Tenant {
    async fn resolve_business_id(&self, business_id: i64, _: i64) -> Result<i64, String> {
        Ok(business_id)
    }
}

#[derive(Clone, Copy, Debug)]
enum Role {
    Owner,
    Admin,
    Manager,
    Employee,
    WithoutHr,
}

fn caller(business_id: i64, user_id: i64, role: Role) -> AuthUser {
    AuthUser {
        user_id,
        business_id,
        effective_access: Some(EffectiveAccess {
            business_id,
            is_owner: matches!(role, Role::Owner),
            is_admin: matches!(role, Role::Admin),
            apps: vec![EffectiveAppAccess {
                app_id: APP_HR.into(),
                licensed: true,
                has_access: !matches!(role, Role::WithoutHr),
                permissions: if matches!(role, Role::Manager) {
                    vec!["hr:schedules:manage".into()]
                } else {
                    vec![]
                },
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// The user id of person `n` of a business.
fn person(business: i64, n: i64) -> i64 {
    business * 10 + n
}

struct Fixture {
    service: Arc<ShiftService>,
    pool: sqlx::MySqlPool,
    /// Business 1. Business 2 is the next id.
    business: i64,
}

impl Fixture {
    fn other(&self) -> i64 {
        self.business + 1
    }

    async fn employee(&self, business: i64, n: i64) -> i64 {
        sqlx::query_scalar("SELECT id FROM hr_employees WHERE business_id = ? AND user_id = ?")
            .bind(business)
            .bind(person(business, n))
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    async fn staff(&self, n: i64) -> i64 {
        sqlx::query_scalar("SELECT id FROM hr_staff WHERE business_id = ? AND user_id = ?")
            .bind(self.business)
            .bind(person(self.business, n))
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }
}

/// Each test passes its own pair of business ids, so tests sharing the
/// migrated database never see each other's rows, and a rerun starts clean.
///
/// Users 1 to 4 of the first business are its owner, an admin, an HR manager
/// and a plain employee, all clocked in. User 6 has clocked out. User 7 has HR
/// but no employee profile. User 4 of the second business has only a finished
/// shift there. A person is an employee of one business at most.
async fn fixture(business: i64) -> Fixture {
    let pool = MySqlPoolOptions::new()
        .max_connections(2)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    let other = business + 1;
    for table in [
        "hr_breaks",
        "hr_employees",
        "hr_staff",
        "hr_attendance_records",
    ] {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "DELETE FROM {table} WHERE business_id IN (?, ?)"
        )))
        .bind(business)
        .bind(other)
        .execute(&pool)
        .await
        .unwrap();
    }
    for (owner, user, first, last) in [
        (business, 1, "Olive", "Owner"),
        (business, 2, "Ada", "Admin"),
        (business, 3, "Mia", "Manager"),
        (business, 4, "Eli", "Employee"),
        (business, 6, "Nico", "Gone"),
        (other, 4, "Eli", "Elsewhere"),
    ] {
        let user = person(owner, user);
        sqlx::query(
            "INSERT INTO hr_employees (owner_id, business_id, user_id, first_name, last_name, email, status)
             VALUES (?, ?, ?, ?, ?, 'person@example.test', 'active')",
        )
        .bind(owner)
        .bind(owner)
        .bind(user)
        .bind(first)
        .bind(last)
        .execute(&pool)
        .await
        .unwrap();
    }
    for user in [1, 4] {
        sqlx::query(
            "INSERT INTO hr_staff (owner_id, business_id, user_id, employee_id, first_name, last_name, email, role, start_date)
             SELECT business_id, business_id, user_id, id, first_name, last_name, email, 'Barista', '2026-01-01'
             FROM hr_employees WHERE business_id = ? AND user_id = ?",
        )
        .bind(business)
        .bind(person(business, user))
        .execute(&pool)
        .await
        .unwrap();
    }
    sqlx::query(
        "INSERT INTO hr_attendance_records (owner_id, business_id, employee_id, date, clock_in_at, clock_out_at)
         SELECT business_id, business_id, id, CURDATE(), NOW() - INTERVAL 3 HOUR,
                CASE WHEN user_id = ? OR business_id = ? THEN NOW() - INTERVAL 2 HOUR END
         FROM hr_employees WHERE business_id IN (?, ?)",
    )
    .bind(person(business, 6))
    .bind(other)
    .bind(business)
    .bind(other)
    .execute(&pool)
    .await
    .unwrap();
    Fixture {
        service: Arc::new(ShiftService::new(
            Arc::new(SqlxShiftRepository::new(pool.clone())),
            Arc::new(Tenant),
        )),
        pool,
        business,
    }
}

async fn read(response: Response) -> (StatusCode, Value) {
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), 1 << 16)
        .await
        .unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

fn body(value: Value) -> Request {
    Request::new(Body::from(value.to_string()))
}

async fn start(service: &Arc<ShiftService>, user: AuthUser, value: Value) -> (StatusCode, Value) {
    read(start_break(State(service.clone()), Extension(user), body(value)).await).await
}

async fn end(service: &Arc<ShiftService>, user: AuthUser, id: i64) -> (StatusCode, Value) {
    read(
        end_break(
            State(service.clone()),
            Extension(user),
            Path(id.to_string()),
            body(json!({})),
        )
        .await,
    )
    .await
}

async fn list(service: &Arc<ShiftService>, user: AuthUser) -> (StatusCode, Value) {
    read(list_breaks(State(service.clone()), Extension(user), RawQuery(None)).await).await
}

fn lunch() -> Value {
    json!({"type": "Lunch"})
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn each_hr_role_starts_and_ends_their_own_break() {
    let f = fixture(870_100).await;
    for (n, role) in [
        (1, Role::Owner),
        (2, Role::Admin),
        (3, Role::Manager),
        (4, Role::Employee),
    ] {
        let me = || caller(f.business, person(f.business, n), role);
        let (status, started) = start(&f.service, me(), lunch()).await;
        assert_eq!(status, StatusCode::OK, "{role:?}: {started}");
        assert_eq!(
            started["break"]["employee_id"],
            f.employee(f.business, n).await
        );
        assert!(started["break"]["end"].is_null());
        let id = started["break"]["id"].as_i64().unwrap();

        let (status, again) = start(&f.service, me(), lunch()).await;
        assert_eq!(status, StatusCode::CONFLICT, "{role:?}");
        assert_eq!(again["code"], "break_in_progress");

        let (status, ended) = end(&f.service, me(), id).await;
        assert_eq!(status, StatusCode::OK, "{role:?}: {ended}");
        assert_eq!(ended["break"]["duration_min"], 0);
        assert!(ended["break"]["end"].is_string());

        let (status, twice) = end(&f.service, me(), id).await;
        assert_eq!(status, StatusCode::CONFLICT, "{role:?}");
        assert_eq!(twice["code"], "break_already_ended");
    }
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn a_break_needs_an_open_clock_in_and_an_employee_profile() {
    let f = fixture(870_200).await;
    let b1 = f.business;
    let b2 = f.other();
    for (who, code, message) in [
        (
            caller(b1, person(b1, 6), Role::Employee),
            "not_clocked_in",
            "Clock in before starting a break",
        ),
        (
            caller(b2, person(b2, 4), Role::Employee),
            "not_clocked_in",
            "Clock in before starting a break",
        ),
        (
            caller(b1, person(b1, 7), Role::Employee),
            "no_employee_profile",
            "Starting a break needs an employee profile in HR",
        ),
        (
            caller(b2, person(b1, 4), Role::Employee),
            "no_employee_profile",
            "Starting a break needs an employee profile in HR",
        ),
        (
            caller(b1, person(b1, 7), Role::Owner),
            "no_employee_profile",
            "Starting a break needs an employee profile in HR",
        ),
    ] {
        let (status, refused) = start(&f.service, who, lunch()).await;
        assert_eq!(status, StatusCode::CONFLICT, "{refused}");
        assert_eq!(refused["code"], code);
        assert_eq!(refused["message"], message);
    }
    let (status, _) = start(
        &f.service,
        caller(b1, person(b1, 5), Role::WithoutHr),
        lunch(),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    for business in [b1, b2] {
        let (_, listed) = list(
            &f.service,
            caller(business, person(business, 1), Role::Owner),
        )
        .await;
        assert_eq!(listed["breaks"], json!([]), "business {business}");
    }
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn managers_start_a_break_for_a_clocked_in_employee_only() {
    let f = fixture(870_300).await;
    let b1 = f.business;
    let employee = f.employee(b1, 4).await;
    let gone = f.employee(b1, 6).await;
    let elsewhere = f.employee(f.other(), 4).await;

    // Someone else's staff row or employee id is refused to a plain employee.
    for body in [
        json!({"staff_id": f.staff(1).await, "type": "Lunch"}),
        json!({"employee_id": f.employee(b1, 1).await, "type": "Lunch"}),
    ] {
        let (status, _) = start(&f.service, caller(b1, person(b1, 4), Role::Employee), body).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
    }
    for body in [
        json!({"employee_id": gone, "type": "Short"}),
        json!({"employee_id": elsewhere, "type": "Short"}),
    ] {
        let (status, refused) =
            start(&f.service, caller(b1, person(b1, 3), Role::Manager), body).await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(refused["code"], "not_clocked_in");
    }

    // A staff row resolves to its employee, whom the break then belongs to.
    let (status, started) = start(
        &f.service,
        caller(b1, person(b1, 3), Role::Manager),
        json!({"staff_id": f.staff(4).await, "type": "Short"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{started}");
    assert_eq!(started["break"]["employee_id"], employee);
    assert_eq!(started["break"]["staff_name"], "Eli Employee");
    assert_eq!(started["break"]["type"], "Short");

    let (status, again) = start(
        &f.service,
        caller(b1, person(b1, 4), Role::Employee),
        lunch(),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(again["code"], "break_in_progress");
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn a_break_keeps_the_staff_row_of_its_employee() {
    let f = fixture(870_500).await;
    let b1 = f.business;
    let employee = f.employee(b1, 4).await;
    // The request names Eli as the employee but Olive's staff row.
    let (status, started) = start(
        &f.service,
        caller(b1, person(b1, 3), Role::Manager),
        json!({"employee_id": employee, "staff_id": f.staff(1).await, "type": "Lunch"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{started}");
    let saved: (i64, i64) = sqlx::query_as(
        "SELECT employee_id, staff_id FROM hr_breaks WHERE business_id = ? AND id = ?",
    )
    .bind(b1)
    .bind(started["break"]["id"].as_i64().unwrap())
    .fetch_one(&f.pool)
    .await
    .unwrap();
    assert_eq!(saved, (employee, f.staff(4).await));

    // Olive's second staff row is her own, so the break keeps it.
    let owner = f.employee(b1, 1).await;
    let second: u64 = sqlx::query(
        "INSERT INTO hr_staff (owner_id, business_id, employee_id, first_name, last_name, email, role, start_date)
         VALUES (?, ?, ?, 'Olive', 'Owner', 'person@example.test', 'Cook', '2026-01-01')",
    )
    .bind(b1)
    .bind(b1)
    .bind(owner)
    .execute(&f.pool)
    .await
    .unwrap()
    .last_insert_id();
    let (status, started) = start(
        &f.service,
        caller(b1, person(b1, 3), Role::Manager),
        json!({"employee_id": owner, "staff_id": second, "type": "Lunch"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{started}");
    let kept: i64 =
        sqlx::query_scalar("SELECT staff_id FROM hr_breaks WHERE business_id = ? AND id = ?")
            .bind(b1)
            .bind(started["break"]["id"].as_i64().unwrap())
            .fetch_one(&f.pool)
            .await
            .unwrap();
    assert_eq!(kept, second as i64);
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn breaks_stay_inside_their_business() {
    let f = fixture(870_400).await;
    let b1 = f.business;
    let b2 = f.other();
    let (_, started) = start(
        &f.service,
        caller(b1, person(b1, 4), Role::Employee),
        lunch(),
    )
    .await;
    let id = started["break"]["id"].as_i64().unwrap();
    let (_, owner) = start(&f.service, caller(b1, person(b1, 1), Role::Owner), lunch()).await;
    assert_eq!(owner["break"]["employee_id"], f.employee(b1, 1).await);

    let (_, listed) = list(&f.service, caller(b1, person(b1, 1), Role::Owner)).await;
    assert_eq!(listed["breaks"].as_array().unwrap().len(), 2);
    let (_, mine) = list(&f.service, caller(b1, person(b1, 4), Role::Employee)).await;
    assert_eq!(mine["breaks"].as_array().unwrap().len(), 1);
    assert_eq!(mine["breaks"][0]["id"], id);

    let outsider = || caller(b2, person(b2, 1), Role::Owner);
    let (_, theirs) = list(&f.service, outsider()).await;
    assert_eq!(theirs["breaks"], json!([]));
    let (status, missing) = end(&f.service, outsider(), id).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(missing["code"], "break_not_found");
    let (status, _) = end(&f.service, caller(b1, person(b1, 6), Role::Employee), id).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

/// Inserts an open break `started` (SQL) for employee `employee_id` with staff row
/// `staff_id`, as rows from before the fix were left.
async fn open_break(f: &Fixture, employee_id: i64, staff_id: i64, started: &str) -> i64 {
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "INSERT INTO hr_breaks (owner_id, business_id, employee_id, staff_id, staff_name, started_at)
         VALUES (?, ?, ?, ?, 'Old break', {started})"
    )))
    .bind(f.business)
    .bind(f.business)
    .bind(employee_id)
    .bind(staff_id)
    .execute(&f.pool)
    .await
    .unwrap()
    .last_insert_id() as i64
}

// T-1238: an old open break ended "now", so a break left open for days was
// recorded as days. It now ends no later than the shift it was taken in.
#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn a_break_ends_no_later_than_its_shift() {
    let f = fixture(870_600).await;
    let eli = f.employee(f.business, 4).await;
    let olive = f.employee(f.business, 1).await;
    // Eli worked a closed shift three days ago and is clocked in again today.
    sqlx::query(
        "INSERT INTO hr_attendance_records (owner_id, business_id, employee_id, date, clock_in_at, clock_out_at)
         VALUES (?, ?, ?, CURDATE() - INTERVAL 3 DAY, NOW() - INTERVAL 3 DAY,
                 NOW() - INTERVAL 3 DAY + INTERVAL 8 HOUR)",
    )
    .bind(f.business)
    .bind(f.business)
    .bind(eli)
    .execute(&f.pool)
    .await
    .unwrap();
    // Times count back from that clock out, so whole minutes come out exact.
    let old_clock_out = format!(
        "(SELECT clock_out_at FROM hr_attendance_records WHERE business_id = {} \
          AND employee_id = {eli} AND clock_out_at < NOW() - INTERVAL 1 DAY)",
        f.business
    );
    let before_clock_out = |hours: i64| format!("{old_clock_out} - INTERVAL {hours} HOUR");
    let in_old_shift = open_break(&f, eli, 0, &before_clock_out(6)).await;
    let staff_row_only = open_break(&f, 0, f.staff(4).await, &before_clock_out(5)).await;
    let in_no_shift = open_break(&f, eli, 0, "NOW() - INTERVAL 10 DAY").await;
    let no_one = open_break(&f, 0, 0, &before_clock_out(6)).await;
    // Olive had no shift three days ago: Eli's shift is not hers.
    let not_her_shift = open_break(&f, olive, 0, &before_clock_out(6)).await;
    let today = open_break(&f, eli, 0, "NOW() - INTERVAL 1 HOUR").await;

    // Mia's shift from five days ago was never clocked out (T-1322), and she
    // took a break in a closed shift three days ago: the stale open shift must
    // not pull that break up to now.
    let mia = f.employee(f.business, 3).await;
    sqlx::query(
        "UPDATE hr_attendance_records SET clock_in_at = NOW() - INTERVAL 5 DAY
         WHERE business_id = ? AND employee_id = ? AND clock_out_at IS NULL",
    )
    .bind(f.business)
    .bind(mia)
    .execute(&f.pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO hr_attendance_records (owner_id, business_id, employee_id, date, clock_in_at, clock_out_at)
         VALUES (?, ?, ?, CURDATE() - INTERVAL 3 DAY, NOW() - INTERVAL 3 DAY,
                 NOW() - INTERVAL 3 DAY + INTERVAL 8 HOUR)",
    )
    .bind(f.business)
    .bind(f.business)
    .bind(mia)
    .execute(&f.pool)
    .await
    .unwrap();
    let mia_clock_out = format!(
        "(SELECT clock_out_at FROM hr_attendance_records WHERE business_id = {} \
          AND employee_id = {mia} AND clock_out_at IS NOT NULL)",
        f.business
    );
    let behind_stale_shift =
        open_break(&f, mia, 0, &format!("{mia_clock_out} - INTERVAL 2 HOUR")).await;

    let manager = || caller(f.business, person(f.business, 1), Role::Owner);
    for (id, minutes, at_clock_out) in [
        (in_old_shift, 360, true),
        (staff_row_only, 300, true),
        (in_no_shift, 0, false),
        (no_one, 0, false),
        (not_her_shift, 0, false),
        (today, 60, false),
        (behind_stale_shift, 120, true),
    ] {
        let (status, ended) = end(&f.service, manager(), id).await;
        assert_eq!(status, StatusCode::OK, "{id}: {ended}");
        assert_eq!(ended["break"]["duration_min"], minutes, "{id}: {ended}");
        let ended_at_clock_out: i64 = sqlx::query_scalar(
            "SELECT CAST(EXISTS(SELECT 1 FROM hr_breaks b JOIN hr_attendance_records r
                ON r.business_id = b.business_id AND r.clock_out_at = b.ended_at
              WHERE b.id = ?) AS SIGNED)",
        )
        .bind(id)
        .fetch_one(&f.pool)
        .await
        .unwrap();
        assert_eq!(ended_at_clock_out == 1, at_clock_out, "{id}");

        let (status, twice) = end(&f.service, manager(), id).await;
        assert_eq!(status, StatusCode::CONFLICT, "{id}");
        assert_eq!(twice["code"], "break_already_ended");
    }

    // Eli ends his own old break too, and can then start a new one today.
    let mine = open_break(&f, eli, 0, &before_clock_out(4)).await;
    let eli_caller = || caller(f.business, person(f.business, 4), Role::Employee);
    let (status, blocked) = start(&f.service, eli_caller(), lunch()).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(blocked["code"], "break_in_progress");
    let (status, ended) = end(&f.service, eli_caller(), mine).await;
    assert_eq!(status, StatusCode::OK, "{ended}");
    assert_eq!(ended["break"]["duration_min"], 240);
    let (status, started) = start(&f.service, eli_caller(), lunch()).await;
    assert_eq!(status, StatusCode::OK, "{started}");
}
