use super::*;
use onion_platform::authorization::{EffectiveAccess, EffectiveAppAccess};
use onion_platform::tenant::TenantResolver;
use onion_pos_access::infrastructure::SqlxMemberLocationRepository;
use onion_pos_orders::application::resume::{EmployeeAccess, Gate};
use std::future::Future;
use std::pin::Pin;

pub(crate) struct SameBusiness;

impl TenantResolver for SameBusiness {
    fn resolve_business_id<'a, 'b>(
        &'a self,
        business_id: i64,
        _: i64,
    ) -> Pin<Box<dyn Future<Output = Result<i64, String>> + Send + 'b>>
    where
        'a: 'b,
    {
        Box::pin(async move { Ok(business_id) })
    }
}

pub(crate) struct Employees;

impl EmployeeAccess for Employees {
    fn load_employee<'a, 'b>(
        &'a self,
        business: i64,
        user: i64,
    ) -> Pin<Box<dyn Future<Output = Option<AuthUser>> + Send + 'b>>
    where
        'a: 'b,
    {
        // User 2 is an admin of business 1; everyone else a cashier.
        let admin = business == 1 && user == 2;
        Box::pin(async move { Some(device(user, business, false, admin, CASHIER)) })
    }
}

pub(crate) const CASHIER: &[&str] = &["pos:orders:view", "pos:orders:create"];

pub(crate) fn device(
    user_id: i64,
    business_id: i64,
    owner: bool,
    admin: bool,
    grants: &[&str],
) -> AuthUser {
    AuthUser {
        user_id,
        business_id,
        effective_access: Some(EffectiveAccess {
            is_owner: owner,
            is_admin: admin,
            apps: vec![EffectiveAppAccess {
                app_id: APP_POS.into(),
                licensed: true,
                has_access: true,
                permissions: grants.iter().map(|grant| grant.to_string()).collect(),
                permission_scopes: grants
                    .iter()
                    .map(|grant| (grant.to_string(), vec![]))
                    .collect(),
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    }
}

pub(crate) async fn roster() -> sqlx::Result<(Roster, sqlx::MySqlPool)> {
    let pool = sqlx::mysql::MySqlPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await?;
    for table in [
        "businesses",
        "authorization_business_members",
        "pos_member_locations",
        "pos_users",
        "pos_user_pin_attempts",
        "pos_terminals",
        "pos_audit_log",
    ] {
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "CREATE TEMPORARY TABLE fixture LIKE {table}; ALTER TABLE fixture RENAME TO {table};"
        )))
        .execute(&pool)
        .await?;
    }
    let access = MemberLocationsService::new(
        Arc::new(SqlxMemberLocationRepository::new(pool.clone())),
        Arc::new(SameBusiness),
    );
    let roster = Roster {
        access: Arc::new(access),
        repository: Users(pool.clone()),
        backplane: Arc::new(onion_platform::backplane::Backplane::from_env().unwrap()),
    };
    Ok((roster, pool))
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn pin_sign_in_needs_the_tills_and_the_employees_location_assignment() -> sqlx::Result<()> {
    let (roster, pool) = roster().await?;
    let gate = Gate::new("location-tests", Arc::new(Employees));
    let hash = onion_pos_manager::domain::hash_pin("123456").unwrap();
    // Business 1 has Mar Mikhael (4), Hamra (5) and Dekwaneh (6); business 2 has 9.
    // Employee 20 still has an active roster row at Dekwaneh after losing that
    // assignment. Employee 22 and till 16 have no assignment in business 1 yet.
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "INSERT INTO businesses(id,owner_id,name,is_active) VALUES (1,1,'Two Shots',TRUE),(2,30,'Other',TRUE);
         INSERT INTO authorization_business_members(business_id,user_id,status) VALUES
           (1,2,'active'),(1,20,'active'),(1,22,'active'),(2,21,'active');
         INSERT INTO pos_member_locations(business_id,user_id,location_id) VALUES
           (1,1,4),(1,2,4),(1,7,4),(1,8,4),(1,8,5),(1,20,4),(1,20,5),(1,12,5),(2,12,9),(2,21,9),(2,16,9);
         INSERT INTO pos_users(owner_id,business_id,user_id,location_id,name,pin_hash) VALUES
           (1,1,20,4,'Rami','{hash}'),(1,1,20,5,'Rami','{hash}'),(1,1,20,6,'Rami','{hash}'),
           (1,1,22,6,'Nour','{hash}'),(1,1,1,6,'Owner','{hash}'),(1,1,2,6,'Admin','{hash}'),
           (30,2,21,9,'Lea','{hash}')"
    )))
    .execute(&pool)
    .await?;
    let owner = device(1, 1, true, false, &[]);
    let admin = device(2, 1, false, true, &[]);
    let pos_admin = device(
        10,
        1,
        false,
        false,
        &[CASHIER, &["pos:employees:manage"]].concat(),
    );
    let mar_mikhael_till = device(7, 1, false, false, CASHIER);
    let two_branch_till = device(8, 1, false, false, CASHIER);
    let no_pos = device(9, 1, false, false, &["pos:products:view"]);
    let other_business_till = device(12, 2, false, false, CASHIER);
    let unassigned_till = device(16, 1, false, false, CASHIER);

    let key = |business, location, user| Operator {
        business,
        location,
        user,
    };
    for (till, location, allowed) in [
        (&owner, 5, true),
        (&admin, 6, true),
        (&pos_admin, 6, true),
        (&mar_mikhael_till, 4, true),
        (&mar_mikhael_till, 5, false),
        (&mar_mikhael_till, 6, false),
        (&two_branch_till, 5, true),
        (&two_branch_till, 6, false),
        (&no_pos, 4, false),
        (&other_business_till, 9, true),
        (&other_business_till, 5, false),
        (&unassigned_till, 6, true),
    ] {
        let business = till.business_id;
        assert_eq!(
            roster
                .till_may_sign_in(till, key(business, location, 20))
                .await
                .ok(),
            Some(allowed),
            "till {} at location {location}",
            till.user_id
        );
    }

    let till = crate::domain::history::Till {
        account: 7,
        terminal: None,
    };
    let sign_in = |business, location, user, pin: &str| {
        roster.verify_pin(key(business, location, user), pin.into(), till, &gate)
    };
    let failures = || async {
        sqlx::query_scalar::<_, i64>(
            "SELECT CAST(COALESCE(SUM(failures),0) AS SIGNED) FROM pos_user_pin_attempts",
        )
        .fetch_one(&pool)
        .await
        .unwrap()
    };
    let signed_in_at = |result: Result<VerifyPOSUserPINResponse, Failure>| {
        result.ok().map(|v| (v.user_id, v.location_id))
    };
    assert_eq!(
        signed_in_at(sign_in(1, 4, 20, "123456").await),
        Some((20, 4))
    );
    assert_eq!(
        signed_in_at(sign_in(1, 5, 20, "123456").await),
        Some((20, 5))
    );
    // The right PIN where the employee is no longer assigned is refused, and
    // costs no attempt toward the lockout. A wrong PIN still counts.
    assert!(matches!(
        sign_in(1, 6, 20, "123456").await,
        Err(Failure::NotAssignedHere)
    ));
    assert_eq!(failures().await, 0);
    assert!(matches!(
        sign_in(1, 6, 20, "999999").await,
        Err(Failure::WrongPin)
    ));
    assert_eq!(failures().await, 1);
    assert_eq!(
        signed_in_at(sign_in(1, 6, 22, "123456").await),
        Some((22, 6))
    );
    assert_eq!(signed_in_at(sign_in(1, 6, 1, "123456").await), Some((1, 6)));
    assert_eq!(signed_in_at(sign_in(1, 6, 2, "123456").await), Some((2, 6)));
    assert!(matches!(
        sign_in(2, 4, 20, "123456").await,
        Err(Failure::WrongPin)
    ));
    assert_eq!(
        signed_in_at(sign_in(2, 9, 21, "123456").await),
        Some((21, 9))
    );
    // Of all these, one was a wrong PIN for someone on that location's staff list.
    // The till's rights come from Team, not from the roster row: all of them were
    // added as cashiers without rights, and Rami's row now claims every one.
    sqlx::raw_sql("UPDATE pos_users SET role='manager',can_void=1,can_refund=1 WHERE user_id=20")
        .execute(&pool)
        .await?;
    for (user, location, role, allowed) in [(2, 6, "manager", true), (20, 4, "cashier", false)] {
        let person = sign_in(1, location, user, "123456").await.ok().unwrap();
        assert_eq!(
            (person.role.as_str(), person.can_void, person.can_refund),
            (role, allowed, allowed),
            "user {user}"
        );
    }
    let lines: Vec<(String, i64, i64, i64)> =
        sqlx::query_as("SELECT action,business_id,branch_id,employee_id FROM pos_audit_log")
            .fetch_all(&pool)
            .await?;
    assert_eq!(lines, [("people.pin_wrong".to_string(), 1, 6, 20)]);
    Ok(())
}
