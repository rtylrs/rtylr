use super::refund_grant_tests::signed_in;
use super::IdentityRepository;
use onion_platform::authorization::APP_POS;
use sqlx::{AssertSqlSafe, MySqlConnection, MySqlPool};

const MIGRATION: &str = include_str!(
    "../../../../internal/modules/organization/sql/schema/shared/zz_authorization_pos_rates.sql"
);

async fn run(connection: &mut MySqlConnection, sql: String) -> i64 {
    let done = sqlx::raw_sql(AssertSqlSafe(sql.clone()))
        .execute(connection)
        .await;
    done.unwrap_or_else(|error| panic!("{sql}: {error}"))
        .last_insert_id() as i64
}

/// The migration inside the caller's transaction, so the test can undo it.
async fn migrate(connection: &mut MySqlConnection) {
    let sql = MIGRATION
        .replace("START TRANSACTION;", "")
        .replace("COMMIT;", "");
    assert_ne!(sql.len(), MIGRATION.len());
    run(connection, sql).await;
}

async fn holds_rates(connection: &mut MySqlConnection, role: i64) -> bool {
    sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM authorization_role_permissions \
         WHERE role_id=? AND permission_key='pos:rates:manage'",
    )
    .bind(role)
    .fetch_one(connection)
    .await
    .unwrap()
        > 0
}

async fn system_role(connection: &mut MySqlConnection, key: &str) -> i64 {
    sqlx::query_scalar(
        "SELECT id FROM authorization_roles WHERE business_id=0 AND is_system=TRUE AND role_key=?",
    )
    .bind(key)
    .fetch_one(connection)
    .await
    .unwrap()
}

async fn custom_role(
    connection: &mut MySqlConnection,
    business: i64,
    parent: Option<i64>,
    permissions: &[&str],
) -> i64 {
    let key = uuid::Uuid::new_v4();
    let parent = parent.map_or("NULL".into(), |id| id.to_string());
    let role = run(connection, format!("INSERT INTO authorization_roles (business_id, app_id, role_key, display_name, parent_role_id) VALUES ({business}, 'pos', '{key}', 'Custom', {parent})")).await;
    for permission in permissions {
        run(connection, format!("INSERT INTO authorization_role_permissions (role_id, permission_key) VALUES ({role}, '{permission}')")).await;
    }
    role
}

#[tokio::test]
#[ignore = "requires a migrated MySQL database"]
async fn whoever_changed_rates_keeps_it_and_cash_approval_alone_no_longer_does() {
    let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();

    // The upgrade, from a database that does not know the permission yet.
    let mut tx = pool.begin().await.unwrap();
    run(
        &mut tx,
        "DELETE FROM authorization_role_permissions WHERE permission_key='pos:rates:manage'".into(),
    )
    .await;
    run(
        &mut tx,
        "DELETE FROM authorization_permission_catalog WHERE permission_key='pos:rates:manage'"
            .into(),
    )
    .await;
    let admin = system_role(&mut tx, "pos.admin").await;
    let location_manager = system_role(&mut tx, "pos.location_manager").await;
    let approver = custom_role(&mut tx, 7, None, &["pos:cash:approve"]).await;
    let archived = custom_role(&mut tx, 8, None, &["pos:cash:approve"]).await;
    run(
        &mut tx,
        format!("UPDATE authorization_roles SET is_archived=TRUE WHERE id={archived}"),
    )
    .await;
    let seller = custom_role(&mut tx, 7, None, &["pos:cash:view"]).await;
    migrate(&mut tx).await;
    for (role, expected) in [
        (admin, true),
        (approver, true),
        (archived, true),
        (seller, false),
        (location_manager, false),
    ] {
        assert_eq!(holds_rates(&mut tx, role).await, expected, "role {role}");
    }

    // A second run gives nothing to roles that got cash approval alone since,
    // and does not give back what an owner took away.
    let later = custom_role(&mut tx, 7, None, &["pos:cash:approve"]).await;
    run(&mut tx, format!("INSERT INTO authorization_role_permissions (role_id, permission_key) VALUES ({location_manager}, 'pos:cash:approve') ON DUPLICATE KEY UPDATE permission_key = VALUES(permission_key)")).await;
    run(&mut tx, format!("DELETE FROM authorization_role_permissions WHERE role_id={approver} AND permission_key='pos:rates:manage'")).await;
    migrate(&mut tx).await;
    for (role, expected) in [
        (admin, true),
        (archived, true),
        (approver, false),
        (later, false),
        (location_manager, false),
    ] {
        assert_eq!(holds_rates(&mut tx, role).await, expected, "rerun, {role}");
    }
    tx.rollback().await.unwrap();

    // What the API reads for a signed-in person, in the database as migrated.
    let mut db = pool.acquire().await.unwrap();
    let account = format!(
        "INSERT INTO users (email, password_hash) VALUES ('{}@example.invalid', '')",
        uuid::Uuid::new_v4()
    );
    let owner = run(&mut db, account).await;
    let name = uuid::Uuid::new_v4();
    let business = run(
        &mut db,
        format!(
            "INSERT INTO businesses (owner_id, name, slug) VALUES ({owner}, '{name}', '{name}')"
        ),
    )
    .await;
    let keeps = ["pos:cash:approve", "pos:rates:manage"];
    let custom = custom_role(&mut db, business, None, &keeps).await;
    let child = custom_role(&mut db, business, Some(custom), &[]).await;
    let cash_only = custom_role(&mut db, business, None, &["pos:cash:approve"]).await;
    let mut users = vec![owner];
    let mut seen = Vec::new();
    let repository = IdentityRepository::new(pool.clone());
    for (role, location) in [
        (admin, None),
        (custom, None),
        (child, None),
        (custom, Some(1)),
        (cash_only, None),
        (location_manager, None),
    ] {
        let account = format!(
            "INSERT INTO users (email, password_hash) VALUES ('{}@example.invalid', '')",
            uuid::Uuid::new_v4()
        );
        let user = run(&mut db, account).await;
        users.push(user);
        run(&mut db, format!("INSERT INTO authorization_business_members (business_id, user_id) VALUES ({business}, {user})")).await;
        run(&mut db, format!("INSERT INTO user_provisioning_states (user_id, business_id, mode, state) VALUES ({user}, {business}, 'direct_credentials', 'active')")).await;
        run(&mut db, format!("INSERT INTO authorization_license_assignments (business_id, user_id, app_id, source, status) VALUES ({business}, {user}, 'pos', 'explicit', 'active')")).await;
        let assignment = run(&mut db, format!("INSERT INTO authorization_role_assignments (business_id, user_id, app_id, role_id, source, status) VALUES ({business}, {user}, 'pos', {role}, 'explicit', 'active')")).await;
        if let Some(location) = location {
            run(&mut db, format!("INSERT INTO authorization_role_assignment_scopes (assignment_id, scope_type, scope_id) VALUES ({assignment}, 'pos_location', '{location}')")).await;
        }
        let person = signed_in(&repository, business, user).await;
        seen.push(person.has_business_wide_app_permission(APP_POS, "pos:rates:manage"));
    }

    run(&mut db, format!("DELETE s FROM authorization_role_assignment_scopes s JOIN authorization_role_assignments a ON a.id = s.assignment_id WHERE a.business_id = {business}")).await;
    for table in [
        "authorization_role_assignments",
        "authorization_license_assignments",
        "authorization_business_members",
        "user_provisioning_states",
    ] {
        run(
            &mut db,
            format!("DELETE FROM {table} WHERE business_id = {business}"),
        )
        .await;
    }
    run(&mut db, format!("DELETE FROM authorization_role_permissions WHERE role_id IN ({custom}, {child}, {cash_only})")).await;
    for role in [child, custom, cash_only] {
        run(
            &mut db,
            format!("DELETE FROM authorization_roles WHERE id = {role}"),
        )
        .await;
    }
    run(
        &mut db,
        format!("DELETE FROM businesses WHERE id = {business}"),
    )
    .await;
    for user in &users {
        run(&mut db, format!("DELETE FROM users WHERE id = {user}")).await;
    }

    assert_eq!(seen, [true, true, true, false, false, false]);
}
