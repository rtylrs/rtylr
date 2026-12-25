use super::IdentityRepository;
use sqlx::MySqlPool;

#[tokio::test]
#[ignore = "requires a migrated MySQL database"]
async fn access_comes_from_the_person_and_their_groups_in_this_business() {
    let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    let insert = |sql: String| {
        let pool = pool.clone();
        async move {
            let done = sqlx::query(sqlx::AssertSqlSafe(sql.as_str()))
                .execute(&pool)
                .await;
            done.unwrap_or_else(|error| panic!("{sql}: {error}"))
                .last_insert_id() as i64
        }
    };
    let mut users = Vec::new();
    for _ in 0..3 {
        let email = uuid::Uuid::new_v4();
        users.push(
            insert(format!(
                "INSERT INTO users (email, password_hash) VALUES ('{email}@example.invalid', '')"
            ))
            .await,
        );
    }
    let [me, colleague, nobody] = users[..] else {
        unreachable!()
    };
    let mut businesses = Vec::new();
    for _ in 0..2 {
        let name = uuid::Uuid::new_v4();
        businesses.push(insert(format!("INSERT INTO businesses (owner_id, name, slug) VALUES ({colleague}, '{name}', '{name}')")).await);
    }
    let [here, elsewhere] = businesses[..] else {
        unreachable!()
    };
    let mut groups = Vec::new();
    for (business, member) in [(here, me), (here, me), (here, colleague), (elsewhere, me)] {
        let name = uuid::Uuid::new_v4();
        let group = insert(format!(
            "INSERT INTO user_groups (business_id, name) VALUES ({business}, '{name}')"
        ))
        .await;
        insert(format!("INSERT INTO user_group_members (group_id, user_id, business_id) VALUES ({group}, {member}, {business})")).await;
        groups.push(group);
    }
    let [first, second, theirs, foreign] = groups[..] else {
        unreachable!()
    };
    let role: i64 = sqlx::query_scalar("SELECT MIN(id) FROM authorization_roles")
        .fetch_one(&pool)
        .await
        .unwrap();
    let mut roles = Vec::new();
    for (business, column, target, app, status) in [
        (here, "user_id", me, "pos", "active"),
        (here, "user_id", me, "crm", "active"),
        (here, "user_id", me, "flow", "revoked"),
        (here, "user_id", me, "hr", "pending"),
        (here, "group_id", first, "pos", "active"),
        (here, "group_id", second, "erp", "active"),
        (here, "group_id", second, "flow", "revoked"),
        (here, "group_id", theirs, "store", "active"),
        (here, "user_id", colleague, "store", "active"),
        (elsewhere, "user_id", me, "store", "active"),
        (elsewhere, "group_id", foreign, "store", "active"),
    ] {
        let source = if column == "user_id" {
            "explicit"
        } else {
            "group"
        };
        insert(format!("INSERT INTO authorization_license_assignments (business_id, {column}, app_id, source, status) VALUES ({business}, {target}, '{app}', '{source}', '{status}')")).await;
        roles.push(insert(format!("INSERT INTO authorization_role_assignments (business_id, {column}, app_id, role_id, source, status) VALUES ({business}, {target}, '{app}', {role}, '{source}', '{status}')")).await);
    }
    for (assignment, scope) in [(roles[0], 7), (roles[0], 5), (roles[5], 9), (roles[8], 3)] {
        insert(format!("INSERT INTO authorization_role_assignment_scopes (assignment_id, scope_type, scope_id) VALUES ({assignment}, 'pos_location', '{scope}')")).await;
    }

    let repository = IdentityRepository::new(pool.clone());
    let licenses = |user| {
        let repository = &repository;
        async move {
            let held = repository.load_licenses(here, user).await.unwrap();
            assert!(held
                .iter()
                .all(|l| l.active && l.revoked_at.is_none() && l.granted_at.starts_with("20")));
            held.into_iter()
                .map(|l| (l.app_id, l.group_id))
                .collect::<Vec<_>>()
        }
    };
    let assignments = |user| {
        let repository = &repository;
        async move {
            let held = repository.load_assignments(here, user).await.unwrap();
            assert!(held.iter().all(|a| a.active && a.role_ids == [role]));
            held.into_iter()
                .map(|a| {
                    let scopes: Vec<_> = a.scopes.into_iter().map(|s| s.id).collect();
                    (a.app_id, a.group_id, scopes.join(","))
                })
                .collect::<Vec<_>>()
        }
    };
    let found = (
        licenses(me).await,
        assignments(me).await,
        licenses(colleague).await,
        assignments(colleague).await,
        licenses(nobody).await.len() + assignments(nobody).await.len(),
    );

    for business in &businesses {
        insert(format!("DELETE s FROM authorization_role_assignment_scopes s JOIN authorization_role_assignments a ON a.id = s.assignment_id WHERE a.business_id = {business}")).await;
        for table in [
            "authorization_role_assignments",
            "authorization_license_assignments",
            "user_group_members",
            "user_groups",
        ] {
            insert(format!(
                "DELETE FROM {table} WHERE business_id = {business}"
            ))
            .await;
        }
        insert(format!("DELETE FROM businesses WHERE id = {business}")).await;
    }
    for user in &users {
        insert(format!("DELETE FROM users WHERE id = {user}")).await;
    }

    let license = |app: &str, group| (app.to_string(), group);
    let assignment = |app: &str, group, scopes: &str| (app.to_string(), group, scopes.to_string());
    assert_eq!(
        found.0,
        [
            license("erp", Some(second)),
            license("pos", Some(first)),
            license("crm", None),
            license("pos", None),
        ]
    );
    assert_eq!(
        found.1,
        [
            assignment("pos", None, "5,7"),
            assignment("crm", None, ""),
            assignment("pos", Some(first), ""),
            assignment("erp", Some(second), "9"),
        ]
    );
    assert_eq!(
        found.2,
        [license("store", Some(theirs)), license("store", None)]
    );
    assert_eq!(
        found.3,
        [
            assignment("store", Some(theirs), ""),
            assignment("store", None, "3"),
        ]
    );
    assert_eq!(found.4, 0);
}
