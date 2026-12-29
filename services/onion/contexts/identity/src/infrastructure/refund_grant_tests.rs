use super::IdentityRepository;
use onion_platform::{
    auth::AuthUser,
    authorization::{resolve, APP_POS},
};
use sqlx::MySqlPool;

/// The access the API builds for a request, read from the migrated roles.
pub(super) async fn signed_in(
    repository: &IdentityRepository,
    business: i64,
    user: i64,
) -> AuthUser {
    let member = repository
        .get_authorization_snapshot(business, user)
        .await
        .unwrap();
    let Some(member) = member else {
        return AuthUser {
            business_id: business,
            user_id: user,
            ..Default::default()
        };
    };
    AuthUser {
        business_id: business,
        user_id: user,
        effective_access: Some(resolve(member.snapshot)),
        provisioning_status: Some(member.provisioning),
        business: Some(member.business),
        ..Default::default()
    }
}

/// The gate the POS refund route applies to the signed-in account.
fn refunds(user: &AuthUser, permission: &str) -> bool {
    user.has_app_permission(APP_POS, permission) && user.has_any_app_scope(APP_POS)
}

#[tokio::test]
#[ignore = "requires a migrated MySQL database"]
async fn location_managers_refund_and_cashiers_do_not_in_every_business() {
    let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    let run = |sql: String| {
        let pool = pool.clone();
        async move {
            let done = sqlx::query(sqlx::AssertSqlSafe(sql.as_str()))
                .execute(&pool)
                .await;
            done.unwrap_or_else(|error| panic!("{sql}: {error}"))
                .last_insert_id() as i64
        }
    };
    let role = |key: &'static str| {
        sqlx::query_scalar::<_, i64>(
            "SELECT id FROM authorization_roles WHERE business_id=0 AND is_system=TRUE AND role_key=?",
        )
        .bind(key)
        .fetch_one(&pool)
    };
    let (manager_role, cashier_role) = (
        role("pos.location_manager").await.unwrap(),
        role("pos.cashier").await.unwrap(),
    );

    let mut users = Vec::new();
    let mut businesses = Vec::new();
    let mut people = Vec::new();
    for _ in 0..2 {
        let mut account = || {
            let email = uuid::Uuid::new_v4();
            run(format!(
                "INSERT INTO users (email, password_hash) VALUES ('{email}@example.invalid', '')"
            ))
        };
        let (owner, manager, cashier) = (account().await, account().await, account().await);
        users.extend([owner, manager, cashier]);
        let name = uuid::Uuid::new_v4();
        let business = run(format!(
            "INSERT INTO businesses (owner_id, name, slug) VALUES ({owner}, '{name}', '{name}')"
        ))
        .await;
        businesses.push(business);
        for (user, role_id) in [(manager, manager_role), (cashier, cashier_role)] {
            run(format!("INSERT INTO authorization_business_members (business_id, user_id) VALUES ({business}, {user})")).await;
            run(format!("INSERT INTO user_provisioning_states (user_id, business_id, mode, state) VALUES ({user}, {business}, 'direct_credentials', 'active')")).await;
            run(format!("INSERT INTO authorization_license_assignments (business_id, user_id, app_id, source, status) VALUES ({business}, {user}, 'pos', 'explicit', 'active')")).await;
            let assignment = run(format!("INSERT INTO authorization_role_assignments (business_id, user_id, app_id, role_id, source, status) VALUES ({business}, {user}, 'pos', {role_id}, 'explicit', 'active')")).await;
            run(format!("INSERT INTO authorization_role_assignment_scopes (assignment_id, scope_type, scope_id) VALUES ({assignment}, 'pos_location', '1')")).await;
        }
        people.push((business, manager, cashier));
    }

    let repository = IdentityRepository::new(pool.clone());
    let mut seen = Vec::new();
    for (business, manager, cashier) in &people {
        let manager = signed_in(&repository, *business, *manager).await;
        let cashier = signed_in(&repository, *business, *cashier).await;
        seen.push((
            refunds(&manager, "pos:orders:refund"),
            refunds(&manager, "pos:orders:refund:approve"),
            refunds(&manager, "pos:orders:refund:override"),
            refunds(&cashier, "pos:orders:refund"),
        ));
    }
    // A manager in one business holds nothing in the other.
    let (first, first_manager, _) = people[0];
    let (second, ..) = people[1];
    let outsider = signed_in(&repository, second, first_manager).await;
    let foreign = refunds(&outsider, "pos:orders:refund");
    let home = signed_in(&repository, first, first_manager).await;

    for business in &businesses {
        run(format!("DELETE s FROM authorization_role_assignment_scopes s JOIN authorization_role_assignments a ON a.id = s.assignment_id WHERE a.business_id = {business}")).await;
        for table in [
            "authorization_role_assignments",
            "authorization_license_assignments",
            "authorization_business_members",
            "user_provisioning_states",
        ] {
            run(format!(
                "DELETE FROM {table} WHERE business_id = {business}"
            ))
            .await;
        }
        run(format!("DELETE FROM businesses WHERE id = {business}")).await;
    }
    for user in &users {
        run(format!("DELETE FROM users WHERE id = {user}")).await;
    }

    assert_eq!(seen, [(true, false, false, false); 2]);
    assert!(!foreign);
    assert!(refunds(&home, "pos:orders:refund"));
}
