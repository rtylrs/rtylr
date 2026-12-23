use super::*;
use onion_platform::authorization::{EffectiveAccess, EffectiveAppAccess};

const CASHIER: &[&str] = &["pos:orders:view", "pos:orders:create"];
const POS_ADMIN: &[&str] = &[
    "pos:orders:view",
    "pos:orders:create",
    "pos:employees:manage",
];

fn person(user_id: i64, business_id: i64, owner: bool, admin: bool, grants: &[&str]) -> AuthUser {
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

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn opening_a_drawer_needs_the_members_location_assignment() -> sqlx::Result<()> {
    let pool = session_pool().await;
    let service = Arc::new(SessionsService::new(
        Arc::new(SqlxSessionRepository::new(pool.clone())),
        Arc::new(Tenant),
    ));
    // Business 1 has Mar Mikhael (4), Hamra (5) and Dekwaneh (6); business 2 has 9 and 11.
    sqlx::raw_sql(
        "INSERT INTO pos_locations(id,owner_id,business_id,name) VALUES
           (4,1,1,'Mar Mikhael'),(5,1,1,'Hamra'),(6,1,1,'Dekwaneh'),(9,30,2,'Elsewhere'),(11,30,2,'Elsewhere too');
         INSERT INTO pos_member_locations(business_id,user_id,location_id) VALUES
           (1,7,4),(1,8,4),(1,8,5),(2,12,9),(1,14,9),(2,14,11),(2,15,9)",
    )
    .execute(&pool)
    .await?;
    let open = |user: AuthUser, location: i64| {
        let body = serde_json::json!({
            "location_id": location.to_string(),
            "staff_id": user.user_id.to_string(),
            "opening_float": 0,
        });
        open_session(
            State(service.clone()),
            Extension(user),
            Request::new(axum::body::Body::from(body.to_string())),
        )
    };
    let owner = person(1, 1, true, false, &[]);
    let admin = person(2, 1, false, true, &[]);
    let pos_admin = person(10, 1, false, false, POS_ADMIN);
    let mar_mikhael_cashier = person(7, 1, false, false, CASHIER);
    let two_branch_cashier = person(8, 1, false, false, CASHIER);
    let no_pos = person(9, 1, false, false, &["pos:products:view"]);
    let other_business_cashier = person(12, 2, false, false, CASHIER);
    let stale_assignment = person(14, 2, false, false, CASHIER);
    // No assignment in business 1 yet: runs every till there until assignments are backfilled.
    let unassigned = person(15, 1, false, false, CASHIER);
    for (user, location, status) in [
        (owner, 5, StatusCode::OK),
        (admin, 6, StatusCode::OK),
        (pos_admin, 6, StatusCode::OK),
        (mar_mikhael_cashier.clone(), 5, StatusCode::FORBIDDEN),
        (mar_mikhael_cashier.clone(), 6, StatusCode::FORBIDDEN),
        (mar_mikhael_cashier.clone(), 9, StatusCode::NOT_FOUND),
        (mar_mikhael_cashier, 4, StatusCode::OK),
        (two_branch_cashier.clone(), 6, StatusCode::FORBIDDEN),
        (two_branch_cashier, 5, StatusCode::OK),
        (no_pos, 4, StatusCode::FORBIDDEN),
        (other_business_cashier.clone(), 4, StatusCode::NOT_FOUND),
        (other_business_cashier, 9, StatusCode::OK),
        (stale_assignment, 9, StatusCode::FORBIDDEN),
        (unassigned, 6, StatusCode::OK),
    ] {
        let user_id = user.user_id;
        assert_eq!(
            open(user, location).await.status(),
            status,
            "user {user_id} at location {location}"
        );
    }
    let opened = sqlx::query_as::<_, (i64, i64, i64)>(
        "SELECT business_id, staff_id, location_id FROM pos_sessions ORDER BY business_id, staff_id",
    )
    .fetch_all(&pool)
    .await?;
    assert_eq!(
        opened,
        [
            (1, 1, 5),
            (1, 2, 6),
            (1, 7, 4),
            (1, 8, 5),
            (1, 10, 6),
            (1, 15, 6),
            (2, 12, 9)
        ]
    );
    Ok(())
}
