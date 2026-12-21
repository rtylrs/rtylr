use std::collections::HashMap;

use onion_platform::authorization::{resolve, EffectiveAccess, Scope};
use sqlx::MySqlPool;

use crate::authorization::{get_role_grants, load_snapshot, load_snapshots};
use crate::permission::domain::{CreateRoleInput, PermissionError};
use crate::permission::repo::PermissionRepository;
use crate::team::domain::AppRoleAssignmentInput;
use crate::team::repo::TeamRepository;

async fn pool() -> MySqlPool {
    let url = std::env::var("ONION_TEST_DATABASE_URL").expect("ONION_TEST_DATABASE_URL");
    MySqlPool::connect(&url).await.unwrap()
}

async fn insert(pool: &MySqlPool, sql: &str) -> i64 {
    sqlx::query(sql)
        .execute(pool)
        .await
        .unwrap()
        .last_insert_id() as i64
}

async fn user(pool: &MySqlPool, name: &str) -> i64 {
    let email = format!("{name}-{}@example.test", uuid::Uuid::new_v4());
    insert(
        pool,
        &format!(
            "INSERT INTO users (email, password_hash, full_name) VALUES ('{email}', '', '{name}')"
        ),
    )
    .await
}

/// Saving access locks index gaps next to the newest rows, so tests that run
/// together would deadlock.
static ONE_AT_A_TIME: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

struct Team {
    pool: MySqlPool,
    repo: TeamRepository,
    business: i64,
    owner: i64,
    people: HashMap<&'static str, i64>,
}

async fn team(members: &[(&'static str, &str, &str)]) -> Team {
    let pool = pool().await;
    let owner = user(&pool, "owner").await;
    let business = insert(
        &pool,
        &format!("INSERT INTO businesses (name, owner_id) VALUES ('Team {owner}', {owner})"),
    )
    .await;
    let mut people = HashMap::from([
        ("owner", owner),
        ("outsider", user(&pool, "outsider").await),
    ]);
    for (name, member_type, status) in members {
        let id = user(&pool, name).await;
        insert(
            &pool,
            &format!(
                "INSERT INTO authorization_business_members (business_id, user_id, member_type, status) \
                 VALUES ({business}, {id}, '{member_type}', '{status}')"
            ),
        )
        .await;
        people.insert(name, id);
    }
    Team {
        repo: TeamRepository::new(pool.clone()),
        pool,
        business,
        owner,
        people,
    }
}

impl Team {
    async fn role(&self, app: &str, key: &str, parent: Option<i64>, permissions: &[&str]) -> i64 {
        PermissionRepository::new(self.pool.clone())
            .create_normalized(
                self.business,
                self.owner,
                CreateRoleInput {
                    name: key.into(),
                    app_id: app.into(),
                    role_key: key.into(),
                    parent_role_id: parent,
                    permissions: permissions.iter().map(ToString::to_string).collect(),
                    ..Default::default()
                },
            )
            .await
            .unwrap()
            .id
    }

    async fn catalog(&self, app: &str, count: i64) -> Vec<String> {
        sqlx::query_scalar(
            "SELECT permission_key FROM authorization_permission_catalog WHERE app_id = ? \
             ORDER BY permission_key LIMIT ?",
        )
        .bind(app)
        .bind(count)
        .fetch_all(&self.pool)
        .await
        .unwrap()
    }

    async fn location(&self, business: i64) -> i64 {
        insert(
            &self.pool,
            &format!(
                "INSERT INTO pos_locations (owner_id, business_id, name) VALUES ({business}, {business}, 'Shop')"
            ),
        )
        .await
    }

    async fn save(
        &self,
        person: &str,
        apps: &[&str],
        assignments: &[AppRoleAssignmentInput],
        groups: &[i64],
    ) -> Result<(), String> {
        let apps: Vec<String> = apps.iter().map(ToString::to_string).collect();
        self.repo
            .upsert_normalized_authorization(
                self.business,
                self.owner,
                self.people[person],
                &apps,
                "member",
                "active",
                assignments,
                groups,
            )
            .await
            .map_err(|error| error.to_string())
    }
}

fn grant(app: &str, roles: &[i64], scopes: &[(&str, String)]) -> AppRoleAssignmentInput {
    AppRoleAssignmentInput {
        app_id: app.into(),
        role_ids: roles.to_vec(),
        source: "explicit".into(),
        status: "active".into(),
        scopes: scopes
            .iter()
            .map(|(scope_type, id)| Scope {
                scope_type: scope_type.to_string(),
                id: id.clone(),
            })
            .collect(),
        ..Default::default()
    }
}

fn permissions(access: &EffectiveAccess, app: &str) -> Vec<String> {
    access
        .apps
        .iter()
        .find(|found| found.app_id == app && found.has_access)
        .map(|found| found.permissions.clone())
        .unwrap_or_default()
}

#[tokio::test]
#[ignore = "requires MySQL"]
async fn each_person_in_a_batch_keeps_their_own_access() {
    let _turn = ONE_AT_A_TIME.lock().await;
    let team = team(&[
        ("admin", "admin", "active"),
        ("direct", "member", "active"),
        ("grouped", "member", "active"),
        ("both", "member", "active"),
        ("invited", "member", "pending"),
        ("nothing", "member", "active"),
    ])
    .await;
    let flow = team.catalog("flow", 3).await;
    let pos = team.catalog("pos", 2).await;
    let parent = team.role("flow", "parent", None, &[&flow[0]]).await;
    let child = team.role("flow", "child", Some(parent), &[&flow[1]]).await;
    let till = team.role("pos", "till", None, &[&pos[0]]).await;
    let shop = team.location(team.business).await.to_string();

    let group = team
        .repo
        .create_group(
            team.owner,
            team.business,
            "Tills",
            "",
            "",
            &["pos".to_string()],
            &[grant("pos", &[till], &[])],
        )
        .await
        .unwrap();
    let scoped = grant("pos", &[till], &[("pos_location", shop.clone())]);
    team.save("direct", &["flow"], &[grant("flow", &[child], &[])], &[])
        .await
        .unwrap();
    team.save("grouped", &[], &[], &[group]).await.unwrap();
    team.save(
        "both",
        &["pos", "flow"],
        &[scoped, grant("flow", &[parent], &[])],
        &[group],
    )
    .await
    .unwrap();
    // Replacing access revokes what was there before.
    team.save(
        "nothing",
        &["flow"],
        &[grant("flow", &[child], &[])],
        &[group],
    )
    .await
    .unwrap();
    team.save("nothing", &[], &[], &[]).await.unwrap();

    let ids: Vec<i64> = team.people.values().copied().collect();
    let apps = vec!["flow".to_string(), "pos".to_string()];
    let mut batch = load_snapshots(&team.pool, team.business, &ids, &apps)
        .await
        .unwrap();
    assert!(!batch.contains_key(&team.people["outsider"]));
    assert_eq!(batch.len(), ids.len() - 1);
    let mut access = HashMap::new();
    for (name, id) in &team.people {
        let one = load_snapshot(&team.pool, team.business, *id, &apps)
            .await
            .unwrap();
        let Some(together) = batch.remove(id) else {
            assert!(one.is_none());
            continue;
        };
        assert_eq!(
            format!("{:?}", one.unwrap().assignments),
            format!("{:?}", together.assignments),
            "{name}"
        );
        access.insert(*name, resolve(together));
    }

    assert!(access["owner"].is_owner && access["admin"].is_admin);
    assert!(permissions(&access["admin"], "flow").len() >= flow.len());
    assert_eq!(permissions(&access["direct"], "flow"), flow[..2]);
    assert!(permissions(&access["direct"], "pos").is_empty());
    assert_eq!(permissions(&access["grouped"], "pos"), pos[..1]);
    assert!(permissions(&access["grouped"], "flow").is_empty());
    assert_eq!(permissions(&access["both"], "flow"), flow[..1]);
    assert_eq!(permissions(&access["both"], "pos"), pos[..1]);
    assert!(access["invited"].apps.is_empty() && access["nothing"].apps.is_empty());

    let members = team
        .repo
        .list_staff_users_by_business(team.business, 50, 0)
        .await
        .unwrap();
    let both = members
        .iter()
        .find(|member| member.id == team.people["both"])
        .unwrap();
    assert_eq!(both.licensed_app_ids, ["flow", "pos"]);
    assert_eq!(both.groups.len(), 1);
    assert_eq!(both.permission_profile_assignments.len(), 2);
    assert_eq!(both.permission_profile_assignments[0].scopes[0].id, shop);
}

#[tokio::test]
#[ignore = "requires MySQL"]
async fn refused_access_changes_leave_nothing_behind() {
    let _turn = ONE_AT_A_TIME.lock().await;
    let team = team(&[("member", "member", "active")]).await;
    let other = self::team(&[]).await;
    let pos = team.catalog("pos", 1).await;
    let till = team.role("pos", "till", None, &[&pos[0]]).await;
    let foreign = other.role("pos", "till", None, &[&pos[0]]).await;
    let shop = team.location(team.business).await.to_string();
    let foreign_shop = other.location(other.business).await.to_string();

    team.save(
        "member",
        &["pos"],
        &[grant("pos", &[till], &[("pos_location", shop.clone())])],
        &[],
    )
    .await
    .unwrap();
    for (assignment, reason) in [
        (grant("pos", &[foreign], &[]), "permission profile"),
        (grant("flow", &[till], &[]), "permission profile"),
        (
            grant("pos", &[till], &[("pos_location", foreign_shop)]),
            "invalid scope",
        ),
        (
            grant("pos", &[till], &[("pos_location", "x".into())]),
            "invalid scope",
        ),
        (
            grant("pos", &[till], &[("warehouse", shop.clone())]),
            "invalid scope",
        ),
    ] {
        let error = team
            .save("member", &["pos"], &[assignment], &[])
            .await
            .unwrap_err();
        assert!(error.contains(reason), "{error}");
    }
    let error = team
        .save("member", &[], &[], &[i64::MAX])
        .await
        .unwrap_err();
    assert!(
        error.contains("does not belong to this business"),
        "{error}"
    );

    let member = team
        .repo
        .get_staff_user(team.business, team.people["member"])
        .await
        .unwrap();
    assert_eq!(member.licensed_app_ids, ["pos"]);
    assert_eq!(member.permission_profile_assignments[0].role_ids, [till]);
    assert_eq!(member.permission_profile_assignments[0].scopes[0].id, shop);

    let grants = get_role_grants(&team.pool, team.business, &[till, foreign])
        .await
        .unwrap();
    assert_eq!(grants.len(), 1);
    assert_eq!(grants[&till], ("pos".to_string(), pos));
}

#[tokio::test]
#[ignore = "requires MySQL"]
async fn groups_list_their_own_access_and_only_take_active_members() {
    let _turn = ONE_AT_A_TIME.lock().await;
    let team = team(&[
        ("active", "member", "active"),
        ("invited", "member", "pending"),
    ])
    .await;
    let pos = team.catalog("pos", 1).await;
    let till = team.role("pos", "till", None, &[&pos[0]]).await;
    let shops = [
        team.location(team.business).await.to_string(),
        team.location(team.business).await.to_string(),
    ];
    let scopes: Vec<(&str, String)> = shops
        .iter()
        .map(|id| ("pos_location", id.clone()))
        .collect();
    let mut ids = Vec::new();
    for (name, apps, assignments) in [
        (
            "A",
            vec!["pos", "flow"],
            vec![grant("pos", &[till], &scopes)],
        ),
        ("B", vec![], vec![]),
    ] {
        let apps: Vec<String> = apps.into_iter().map(String::from).collect();
        ids.push(
            team.repo
                .create_group(team.owner, team.business, name, "", "", &apps, &assignments)
                .await
                .unwrap(),
        );
    }
    let everyone: Vec<i64> = team.people.values().copied().collect();
    team.repo
        .add_group_members(ids[0], team.business, team.owner, &everyone)
        .await
        .unwrap();
    team.repo
        .add_group_members(ids[0], team.business, team.owner, &everyone)
        .await
        .unwrap();
    assert_eq!(
        team.repo
            .group_member_ids(team.business, ids[0])
            .await
            .unwrap(),
        [team.people["active"]]
    );
    assert_eq!(
        team.repo
            .existing_member_ids(team.business, &everyone)
            .await
            .unwrap()
            .len(),
        2
    );

    let groups = team.repo.list_groups(team.business).await.unwrap();
    assert_eq!(groups.len(), 2);
    for group in groups {
        let one = team.repo.get_group(team.business, group.id).await.unwrap();
        assert_eq!(group.licensed_app_ids, one.licensed_app_ids);
        assert_eq!(
            format!("{:?}", group.permission_profile_assignments),
            format!("{:?}", one.permission_profile_assignments)
        );
        if group.id == ids[0] {
            assert_eq!(group.licensed_app_ids, ["flow", "pos"]);
            assert_eq!(group.permission_profile_assignments.len(), 2);
            assert_eq!(group.member_count, 1);
        } else {
            assert!(group.licensed_app_ids.is_empty());
            assert!(group.permission_profile_assignments.is_empty());
        }
    }
}

#[tokio::test]
#[ignore = "requires MySQL"]
async fn role_permissions_must_belong_to_the_role_app() {
    let _turn = ONE_AT_A_TIME.lock().await;
    let team = team(&[]).await;
    let roles = PermissionRepository::new(team.pool.clone());
    let pos = team.catalog("pos", 2).await;
    let flow = team.catalog("flow", 1).await;
    for (permissions, valid) in [
        (vec![pos[1].clone(), pos[0].clone()], true),
        (vec![], true),
        (vec![pos[0].clone(), flow[0].clone()], false),
        (vec!["pos:not:real".to_string()], false),
    ] {
        let result = roles
            .create_normalized(
                team.business,
                team.owner,
                CreateRoleInput {
                    name: "Role".into(),
                    app_id: "pos".into(),
                    permissions: permissions.clone(),
                    ..Default::default()
                },
            )
            .await;
        if valid {
            let mut saved = result.unwrap().permissions.unwrap();
            let mut expected = permissions;
            saved.sort();
            expected.sort();
            assert_eq!(saved, expected);
        } else {
            assert!(matches!(result, Err(PermissionError::InvalidPermission)));
        }
    }
}

#[tokio::test]
#[ignore = "requires MySQL"]
async fn only_terminated_employees_with_access_left_are_revoked() {
    let _turn = ONE_AT_A_TIME.lock().await;
    let team = team(&[
        ("working", "member", "active"),
        ("left", "member", "active"),
        ("already", "member", "revoked"),
    ])
    .await;
    for (name, status) in [
        ("working", "active"),
        ("left", "terminated"),
        ("already", "terminated"),
    ] {
        insert(
            &team.pool,
            &format!(
                "INSERT INTO hr_employees (owner_id, business_id, user_id, first_name, last_name, email, status) \
                 VALUES ({0}, {0}, {1}, '{name}', '', '', '{status}')",
                team.business, team.people[name]
            ),
        )
        .await;
    }
    let pending = || async {
        let mut rows = team.repo.list_terminated_employees().await.unwrap();
        rows.retain(|(business, _)| *business == team.business);
        rows
    };
    let left = team.people["left"];
    assert_eq!(pending().await, [(team.business, left)]);
    team.repo
        .revoke_business_user_permissions(team.business, left)
        .await
        .unwrap();
    assert!(pending().await.is_empty());
}
