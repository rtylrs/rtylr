use std::collections::HashMap;

use onion_platform::authorization::{resolve, EffectiveAccess, Scope};
use sqlx::MySqlPool;

use crate::authorization::{get_role_grants, load_snapshot, load_snapshots};
use crate::permission::domain::{CreateRoleInput, PermissionError};
use crate::permission::repo::PermissionRepository;
use crate::team::domain::AppRoleAssignmentInput;
use crate::team::repo::TeamRepository;
use crate::team::service::TeamService;

mod role_rights;

async fn pool() -> MySqlPool {
    let url = std::env::var("ONION_TEST_DATABASE_URL").expect("ONION_TEST_DATABASE_URL");
    MySqlPool::connect(&url).await.unwrap()
}

async fn insert(pool: &MySqlPool, sql: &str) -> i64 {
    sqlx::query(sqlx::AssertSqlSafe(sql))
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

/// Fixtures and some access changes lock index gaps next to the newest rows, so tests
/// that run together could deadlock.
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
    fn service(&self) -> TeamService {
        TeamService {
            repo: self.repo.clone(),
            backplane: std::sync::Arc::new(
                onion_platform::backplane::Backplane::from_env().unwrap(),
            ),
            tenant: std::sync::Arc::new(SameBusiness),
            auth_app_url: String::new(),
        }
    }

    async fn email(&self, person: &str) -> String {
        sqlx::query_scalar("SELECT email FROM users WHERE id = ?")
            .bind(self.people[person])
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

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
async fn menu_roles_can_select_one_resource_without_full_menu_editing() {
    let _turn = ONE_AT_A_TIME.lock().await;
    let team = team(&[]).await;
    let roles = PermissionRepository::new(team.pool.clone());
    for resource in ["items", "categories", "media"] {
        let key = format!("menu:{resource}:edit");
        let saved = roles
            .create_normalized(
                team.business,
                team.owner,
                CreateRoleInput {
                    name: format!("Edit {resource}"),
                    app_id: "menu".into(),
                    permissions: vec![key.clone()],
                    ..Default::default()
                },
            )
            .await
            .unwrap();
        assert_eq!(saved.permissions.unwrap(), [key]);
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

struct SameBusiness;

impl onion_platform::tenant::TenantResolver for SameBusiness {
    fn resolve_business_id<'a, 'b>(
        &'a self,
        business_id: i64,
        _user_id: i64,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<i64, String>> + Send + 'b>>
    where
        'a: 'b,
        Self: 'b,
    {
        Box::pin(async move { Ok(business_id) })
    }
}

/// Every record an invite writes for one person, without ids, times and the token.
async fn invite_records(pool: &MySqlPool, user_id: i64) -> Vec<String> {
    let mut records = Vec::new();
    for (table, columns, filter) in [
        ("users", "business_id, username, password_hash, full_name, onboarded, is_banned, auth_provider", "id = ?"),
        ("authorization_business_members", "business_id, member_type, status, authorization_version", "user_id = ?"),
        ("user_group_members", "business_id, group_id, added_by", "user_id = ?"),
        ("authorization_license_assignments", "business_id, group_id, app_id, source, status, granted_by, revoked_by", "user_id = ?"),
        ("authorization_role_assignments", "business_id, group_id, app_id, role_id, source, status, is_primary, granted_by, revoked_by", "user_id = ?"),
        ("authorization_role_assignment_scopes", "scope_type, scope_id", "assignment_id IN (SELECT id FROM authorization_role_assignments WHERE user_id = ?)"),
        ("authorization_audit_events", "business_id, actor_user_id, action, before_json, after_json, reason, source_client", "target_user_id = ?"),
        ("user_provisioning_states", "business_id, mode, state, email_verified, password_change_required, mfa_required", "user_id = ?"),
        ("hr_employees", "owner_id, business_id, last_name, status, employment_type, email = (SELECT email FROM users WHERE id = user_id), first_name = SUBSTRING_INDEX(email, '@', 1)", "user_id = ?"),
        ("hr_employee_roles", "owner_id, business_id, role_id", "employee_id IN (SELECT id FROM hr_employees WHERE user_id = ?)"),
        ("hr_staff", "owner_id, business_id, employee_id = (SELECT id FROM hr_employees e WHERE e.user_id = hr_staff.user_id), last_name, role, employment_type, status, apps, start_date = CURDATE(), email = (SELECT email FROM users WHERE id = user_id)", "user_id = ?"),
        ("invite_tokens", "business_id, LENGTH(token), used_at, expires_at > NOW() + INTERVAL 6 DAY", "user_id = ?"),
        ("team_outbox", "business_id, event_type, subject_type, JSON_REMOVE(payload, '$.description'), JSON_UNQUOTE(JSON_EXTRACT(payload, '$.description')) = (SELECT CONCAT('Invited ', email, ' as member') FROM users WHERE id = subject_id)", "subject_type = 'member' AND subject_id = ?"),
    ] {
        let mut rows: Vec<String> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT CAST(JSON_ARRAY({columns}) AS CHAR) FROM {table} WHERE {filter}"
        )))
        .bind(user_id)
        .fetch_all(pool)
        .await
        .unwrap();
        rows.sort();
        records.extend(rows.into_iter().map(|row| format!("{table} {row}")));
    }
    records
}

#[tokio::test]
#[ignore = "requires MySQL"]
async fn a_bulk_invite_saves_the_same_as_inviting_one_by_one() {
    use crate::team::domain::{BulkInviteInput, BulkInviteResult, InviteUserInput, TeamError};

    let _guard = ONE_AT_A_TIME.lock().await;
    let team = team(&[("known", "member", "active")]).await;
    let business = team.business;
    let service = team.service();
    insert(
        &team.pool,
        &format!("INSERT INTO hr_roles (owner_id, business_id, name, is_system) VALUES ({business}, {business}, 'Employee', TRUE)"),
    )
    .await;
    let group = insert(
        &team.pool,
        &format!("INSERT INTO user_groups (business_id, name) VALUES ({business}, 'G')"),
    )
    .await;
    let till = team
        .role(
            "pos",
            "till",
            None,
            &team
                .catalog("pos", 2)
                .await
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>(),
        )
        .await;
    let sales = team
        .role(
            "crm",
            "sales",
            None,
            &team
                .catalog("crm", 1)
                .await
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>(),
        )
        .await;
    let shops = [team.location(business).await, team.location(business).await];
    let scopes = shops.map(|shop| ("pos_location", shop.to_string()));
    let assignments = vec![grant("pos", &[till], &scopes), grant("crm", &[sales], &[])];
    let apps: Vec<String> = ["pos", "crm", "pos"].map(String::from).to_vec();
    let bulk = |emails: Vec<String>, member_type: &str, groups: Vec<i64>| {
        let input = BulkInviteInput {
            emails,
            member_type: member_type.into(),
            licensed_app_ids: apps.clone(),
            permission_profile_assignments: assignments.clone(),
            group_ids: groups,
        };
        let service = service.clone();
        async move {
            service
                .bulk_invite(team.owner, business, input)
                .await
                .unwrap()
        }
    };
    let count = |like: String| {
        let pool = team.pool.clone();
        async move {
            sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM users WHERE email LIKE ?")
                .bind(like)
                .fetch_one(&pool)
                .await
                .unwrap()
        }
    };
    let invited = |results: &[BulkInviteResult]| {
        results
            .iter()
            .all(|result| result.status == "invited" && result.token.len() == 64)
    };

    fn statuses(results: &[BulkInviteResult]) -> Vec<&str> {
        results
            .iter()
            .map(|result| result.status.as_str())
            .collect()
    }

    let (alone, _) = service
        .invite_user(
            team.owner,
            business,
            InviteUserInput {
                email: format!("alone{business}@example.test"),
                licensed_app_ids: apps.clone(),
                permission_profile_assignments: assignments.clone(),
                group_ids: vec![group],
                ..Default::default()
            },
        )
        .await
        .unwrap();
    let expected = invite_records(&team.pool, alone).await;
    assert_eq!(expected.len(), 16, "{expected:#?}");

    // New people around someone with an account, a blank and a repeated address.
    let known: String = sqlx::query_scalar("SELECT email FROM users WHERE id = ?")
        .bind(team.people["outsider"])
        .fetch_one(&team.pool)
        .await
        .unwrap();
    let name = |name: &str| format!("{name}{business}@example.test");
    let results = bulk(
        vec![
            name("a"),
            known.clone(),
            " ".into(),
            name(" B"),
            name("A"),
            name("c"),
        ],
        "",
        vec![group],
    )
    .await;
    // An address listed twice is invited once.
    assert_eq!(
        statuses(&results),
        ["invited", "invited", "invited", "error", "invited"]
    );
    let emails: Vec<&str> = results.iter().map(|result| result.email.as_str()).collect();
    assert_eq!(
        emails,
        [&name("a"), &known, &name("b"), &name("a"), &name("c")]
    );
    assert_eq!(results[1].user_id, team.people["outsider"]);
    assert!(results[3].message.contains("more than once"));
    for position in [2, 4] {
        assert_eq!(
            invite_records(&team.pool, results[position].user_id).await,
            expected
        );
        let owner: i64 = sqlx::query_scalar("SELECT user_id FROM invite_tokens WHERE token = ?")
            .bind(&results[position].token)
            .fetch_one(&team.pool)
            .await
            .unwrap();
        assert_eq!(owner, results[position].user_id);
    }

    // MySQL treats these two as one address, which refuses the batch, so they go
    // one by one and only the second is refused.
    let results = bulk(
        vec![name("jose"), name("josé"), name("d")],
        "member",
        vec![group],
    )
    .await;
    assert_eq!(statuses(&results), ["invited", "error", "invited"]);
    assert_eq!((results[1].user_id, results[1].token.as_str()), (0, ""));
    for position in [0, 2] {
        assert_eq!(
            invite_records(&team.pool, results[position].user_id).await,
            expected
        );
    }

    // One address too long to save fails alone.
    let results = bulk(
        vec![name("e"), name(&"x".repeat(330)), name("f")],
        "member",
        vec![],
    )
    .await;
    assert_eq!(statuses(&results), ["invited", "error", "invited"]);

    // More than one batch.
    let results = bulk(
        (0..101).map(|i| name(&format!("many{i}-"))).collect(),
        "",
        vec![],
    )
    .await;
    assert!(invited(&results));
    assert_eq!(results.len(), 101);
    assert_eq!(count(format!("many%{business}@example.test")).await, 101);

    // Refused access saves nobody.
    for (member_type, groups) in [("boss", vec![]), ("member", vec![i64::MAX])] {
        let results = bulk(vec![name("g"), name("h")], member_type, groups).await;
        assert!(results
            .iter()
            .all(|result| result.status == "error" && result.user_id == 0));
        assert_eq!(count(format!("_{business}@example.test")).await, 6);
    }
    let input = BulkInviteInput {
        emails: vec![name("g"), name("h")],
        licensed_app_ids: apps.clone(),
        ..Default::default()
    };
    let results = service
        .bulk_invite(team.people["known"], business, input)
        .await
        .unwrap();
    assert!(
        results
            .iter()
            .all(|result| result.message == TeamError::Forbidden.to_string()),
        "{:?}",
        results[0].message
    );
    assert_eq!(count(format!("_{business}@example.test")).await, 6);
}

/// A member, an admin and an owner who each have groups, apps and profiles, and are
/// signed up. Returns the group.
async fn give_everyone_access(team: &Team) -> i64 {
    let business = team.business;
    let group = insert(
        &team.pool,
        &format!("INSERT INTO user_groups (business_id, name) VALUES ({business}, 'Floor')"),
    )
    .await;
    let till = team.role("pos", "till", None, &[]).await;
    let shop = team.location(business).await;
    for (person, member_type) in [("member", "member"), ("admin", "admin"), ("owner", "admin")] {
        team.repo
            .upsert_normalized_authorization(
                business,
                team.owner,
                team.people[person],
                &["pos".to_string(), "crm".to_string()],
                member_type,
                "active",
                &[grant("pos", &[till], &[("pos_location", shop.to_string())])],
                &[group],
            )
            .await
            .unwrap();
    }
    for id in team.people.values() {
        team.repo
            .upsert_provisioning_state(*id, business, "invitation", "active", true, false)
            .await
            .unwrap();
    }
    group
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to a migrated MySQL fixture"]
async fn inviting_an_active_member_again_changes_nothing() {
    use crate::team::domain::{InviteUserInput, TeamError};

    let _guard = ONE_AT_A_TIME.lock().await;
    let team = team(&[("member", "member", "active"), ("admin", "admin", "active")]).await;
    give_everyone_access(&team).await;
    let service = team.service();
    let mut changed = Vec::new();
    for person in ["member", "admin", "owner"] {
        let id = team.people[person];
        let before = invite_records(&team.pool, id).await;
        assert!(before.len() > 7, "{before:#?}");
        for password in ["", "Str0ng!Passw0rd"] {
            let result = service
                .invite_user(
                    team.owner,
                    team.business,
                    InviteUserInput {
                        email: format!(" {} ", team.email(person).await.to_uppercase()),
                        username: "someone".into(),
                        password: password.into(),
                        ..Default::default()
                    },
                )
                .await;
            let after = invite_records(&team.pool, id).await;
            let lost: Vec<_> = before.iter().filter(|row| !after.contains(row)).collect();
            if !matches!(result, Err(TeamError::AlreadyMember)) || after != before {
                changed.push(format!("{person}: {result:?}, lost {lost:#?}"));
            }
        }
    }
    assert!(changed.is_empty(), "{changed:#?}");
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to a migrated MySQL fixture"]
async fn an_owner_without_a_membership_record_is_not_invited() {
    use crate::team::domain::{InviteUserInput, TeamError};

    let _guard = ONE_AT_A_TIME.lock().await;
    let team = team(&[]).await;
    let before = invite_records(&team.pool, team.owner).await;
    let result = team
        .service()
        .invite_user(
            team.owner,
            team.business,
            InviteUserInput {
                email: team.email("owner").await,
                ..Default::default()
            },
        )
        .await;
    assert!(
        matches!(result, Err(TeamError::AlreadyMember)),
        "{result:?}"
    );
    assert_eq!(invite_records(&team.pool, team.owner).await, before);
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to a migrated MySQL fixture"]
async fn the_invite_endpoint_says_who_is_already_a_member() {
    use axum::body::{to_bytes, Body};
    use axum::http::{Request, StatusCode};
    use onion_platform::auth::AuthUser;
    use tower::ServiceExt;

    let _guard = ONE_AT_A_TIME.lock().await;
    let team = team(&[("member", "member", "active")]).await;
    let owner = AuthUser {
        user_id: team.owner,
        business_id: team.business,
        effective_access: Some(EffectiveAccess {
            is_owner: true,
            ..Default::default()
        }),
        ..Default::default()
    };
    let body = serde_json::json!({
        "email": team.email("member").await,
        "full_name": "Member",
        "member_type": "member",
        "licensed_app_ids": [],
        "permission_profile_assignments": [],
        "group_ids": [],
    });
    let response = crate::team::router(std::sync::Arc::new(team.service()))
        .layer(axum::Extension(owner))
        .oneshot(
            Request::post("/hub/team/invitations/v1/invitations")
                .header("content-type", "application/json")
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CONFLICT);
    let body = to_bytes(response.into_body(), 1 << 20).await.unwrap();
    let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(body["code"], "already_member");
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to a migrated MySQL fixture"]
async fn a_pending_invitation_can_be_sent_again() {
    use axum::body::{to_bytes, Body};
    use axum::http::Request;
    use onion_platform::auth::AuthUser;
    use tower::ServiceExt;

    use crate::team::domain::{InviteUserInput, TeamError};

    let _guard = ONE_AT_A_TIME.lock().await;
    let elsewhere = team(&[("stranger", "member", "pending")]).await;
    let mut team = team(&[
        ("active", "member", "active"),
        ("revoked", "member", "revoked"),
        ("no link yet", "member", "pending"),
        ("staff", "member", "active"),
    ])
    .await;
    team.people.insert("stranger", elsewhere.people["stranger"]);
    let service = team.service();
    let (invited, first) = service
        .invite_user(
            team.owner,
            team.business,
            InviteUserInput {
                email: team.email("outsider").await,
                licensed_app_ids: vec!["crm".into()],
                ..Default::default()
            },
        )
        .await
        .unwrap();
    let (direct, _) = service
        .invite_user(
            team.owner,
            team.business,
            InviteUserInput {
                email: format!("direct-{}@example.test", uuid::Uuid::new_v4()),
                username: format!("d{}", &uuid::Uuid::new_v4().simple().to_string()[..12]),
                password: "Fixture-Passw0rd!".into(),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    team.people.insert("direct", direct);

    let (members, _) = service
        .list_staff_users_by_business(team.business, 1, 50)
        .await
        .unwrap();
    let mut pending: Vec<i64> = members
        .iter()
        .filter(|member| member.invitation_pending)
        .map(|member| member.id)
        .collect();
    pending.sort_unstable();
    let mut expected = vec![invited, team.people["no link yet"]];
    expected.sort_unstable();
    assert_eq!(pending, expected);

    let resend = |actor: i64, permissions: &[&str], id: i64| {
        let user = AuthUser {
            user_id: actor,
            business_id: team.business,
            effective_access: Some(EffectiveAccess {
                is_owner: actor == team.owner,
                dash_permissions: permissions.iter().map(ToString::to_string).collect(),
                ..Default::default()
            }),
            ..Default::default()
        };
        let router = crate::team::router(std::sync::Arc::new(team.service()));
        async move {
            let response = router
                .layer(axum::Extension(user))
                .oneshot(
                    Request::post(format!("/hub/team/invitations/v1/invitations/{id}/resend"))
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            let status = response.status().as_u16();
            let body = to_bytes(response.into_body(), 1 << 20).await.unwrap();
            let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
            (
                status,
                body["code"].as_str().unwrap_or_default().to_string(),
            )
        }
    };
    let staff = team.people["staff"];
    assert_eq!(resend(staff, &[], invited).await.0, 403);
    assert_eq!(resend(staff, &["hub:team:invite"], invited).await.0, 403);
    for person in ["active", "revoked", "direct"] {
        assert_eq!(
            resend(team.owner, &[], team.people[person]).await,
            (409, "no_pending_invitation".into()),
            "{person}"
        );
    }
    assert_eq!(
        resend(team.owner, &[], team.people["stranger"]).await.0,
        404
    );
    assert!(service.verify_invite_token(&first).await.is_ok());

    let access = invite_access(&team.pool, invited).await;
    assert_eq!(resend(team.owner, &[], invited).await.0, 200);
    assert_eq!(
        resend(team.owner, &[], team.people["no link yet"]).await.0,
        200
    );
    let emails: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM email_jobs WHERE to_email IN (?, ?)")
            .bind(team.email("outsider").await)
            .bind(team.email("no link yet").await)
            .fetch_one(&team.pool)
            .await
            .unwrap();
    assert_eq!(emails, 2);
    assert_eq!(invite_access(&team.pool, invited).await, access);

    let (_, second) = service
        .resend_invitation(team.owner, team.business, invited)
        .await
        .unwrap();
    assert!(matches!(
        service.accept_invite(&first, "Fixture-Passw0rd!").await,
        Err(TeamError::TokenExpired)
    ));
    service
        .accept_invite(&second, "Fixture-Passw0rd!")
        .await
        .unwrap();
    assert_eq!(resend(team.owner, &[], invited).await.0, 409);

    // As if the link had been sent again in the middle of accepting.
    let expires_at = chrono::Utc::now().naive_utc() + chrono::Duration::days(7);
    let late = uuid::Uuid::new_v4().simple().to_string();
    assert!(!team
        .repo
        .replace_invite_token(invited, team.business, &late, expires_at)
        .await
        .unwrap());
    team.repo
        .create_invite_token(invited, team.business, &late, expires_at)
        .await
        .unwrap();
    assert!(matches!(
        service.accept_invite(&late, "Another-Passw0rd!").await,
        Err(TeamError::TokenAlreadyUsed)
    ));
}

/// What an invited person will be able to use, without the link and activity records.
async fn invite_access(pool: &MySqlPool, user: i64) -> Vec<String> {
    let mut records = invite_records(pool, user).await;
    records.retain(|record| {
        !record.starts_with("invite_tokens") && !record.starts_with("team_outbox")
    });
    records
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to a migrated MySQL fixture"]
async fn a_bulk_invite_reports_active_members_and_invites_the_others() {
    use crate::team::domain::BulkInviteInput;

    let _guard = ONE_AT_A_TIME.lock().await;
    let team = team(&[("member", "member", "active"), ("admin", "admin", "active")]).await;
    let group = give_everyone_access(&team).await;
    let mut before = Vec::new();
    for person in ["member", "admin", "owner"] {
        before.push(invite_records(&team.pool, team.people[person]).await);
    }
    let new = |name: &str| format!("{name}{}@example.test", team.business);
    let results = team
        .service()
        .bulk_invite(
            team.owner,
            team.business,
            BulkInviteInput {
                emails: vec![
                    team.email("member").await,
                    new("first"),
                    team.email("admin").await,
                    team.email("outsider").await,
                    team.email("owner").await,
                    new("second"),
                ],
                licensed_app_ids: vec!["hr".into()],
                group_ids: vec![group],
                ..Default::default()
            },
        )
        .await
        .unwrap();
    let statuses: Vec<&str> = results.iter().map(|r| r.status.as_str()).collect();
    assert_eq!(
        statuses,
        ["existing", "invited", "existing", "invited", "existing", "invited"]
    );
    for result in results.iter().filter(|r| r.status == "existing") {
        assert_eq!((result.user_id, result.token.as_str()), (0, ""));
        assert_eq!(result.message, "already a member of this business");
    }
    for (person, before) in ["member", "admin", "owner"].into_iter().zip(before) {
        assert_eq!(
            invite_records(&team.pool, team.people[person]).await,
            before,
            "{person}"
        );
    }
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to a migrated MySQL fixture"]
async fn people_who_are_not_active_here_can_still_be_invited() {
    use crate::team::domain::InviteUserInput;

    let _guard = ONE_AT_A_TIME.lock().await;
    let elsewhere = team(&[("abroad", "admin", "active")]).await;
    let mut team = team(&[
        ("pending", "member", "pending"),
        ("revoked", "member", "revoked"),
    ])
    .await;
    team.people.insert("abroad", elsewhere.people["abroad"]);
    for person in ["abroad", "pending", "revoked"] {
        let (id, token) = team
            .service()
            .invite_user(
                team.owner,
                team.business,
                InviteUserInput {
                    email: team.email(person).await,
                    licensed_app_ids: vec!["crm".into()],
                    ..Default::default()
                },
            )
            .await
            .unwrap();
        assert_eq!((id, token.len()), (team.people[person], 64), "{person}");
        let memberships: Vec<(i64, String, String)> = sqlx::query_as(
            "SELECT business_id, member_type, status FROM authorization_business_members \
             WHERE user_id = ? ORDER BY business_id",
        )
        .bind(id)
        .fetch_all(&team.pool)
        .await
        .unwrap();
        let mut expected = vec![(team.business, "member".to_string(), "pending".to_string())];
        if person == "abroad" {
            expected.insert(0, (elsewhere.business, "admin".into(), "active".into()));
        }
        assert_eq!(memberships, expected, "{person}");
    }
}

/// The account state is one record per person, shared by all their businesses.
async fn account_state(pool: &MySqlPool, user: i64) -> (i64, String, String, i64, i64) {
    sqlx::query_as(
        "SELECT business_id, mode, state, CAST(email_verified AS SIGNED), \
                CAST(password_change_required AS SIGNED) \
         FROM user_provisioning_states WHERE user_id = ?",
    )
    .bind(user)
    .fetch_one(pool)
    .await
    .unwrap()
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to a migrated MySQL fixture"]
async fn an_invite_keeps_the_persons_other_businesses_working() {
    use crate::authorization::get_effective_access_for_profile;
    use crate::team::domain::{BulkInviteInput, InviteUserInput};

    let _guard = ONE_AT_A_TIME.lock().await;
    let elsewhere = team(&[
        ("single", "admin", "active"),
        ("bulk", "admin", "active"),
        ("waiting", "member", "pending"),
    ])
    .await;
    let mut team = team(&[]).await;
    for (person, state) in [
        ("single", "active"),
        ("bulk", "active"),
        ("waiting", "pending_activation"),
    ] {
        let id = elsewhere.people[person];
        team.people.insert(person, id);
        insert(
            &team.pool,
            &format!(
                "INSERT INTO user_provisioning_states \
                   (user_id, business_id, mode, state, email_verified) \
                 VALUES ({id}, {}, 'direct_credentials', '{state}', TRUE)",
                elsewhere.business
            ),
        )
        .await;
    }
    let invite = |email: String| InviteUserInput {
        email,
        licensed_app_ids: vec!["crm".into()],
        ..Default::default()
    };
    let service = team.service();
    let (_, token) = service
        .invite_user(
            team.owner,
            team.business,
            invite(team.email("single").await),
        )
        .await
        .unwrap();
    service
        .invite_user(
            team.owner,
            team.business,
            invite(team.email("waiting").await),
        )
        .await
        .unwrap();
    let results = service
        .bulk_invite(
            team.owner,
            team.business,
            BulkInviteInput {
                emails: vec![team.email("bulk").await],
                licensed_app_ids: vec!["crm".into()],
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(results[0].status, "invited");

    for person in ["single", "bulk"] {
        let id = team.people[person];
        assert_eq!(
            account_state(&team.pool, id).await,
            (
                elsewhere.business,
                "direct_credentials".into(),
                "active".into(),
                1,
                0
            ),
            "{person}"
        );
        let there = get_effective_access_for_profile(&team.pool, elsewhere.business, id).await;
        assert!(there.unwrap().is_admin, "{person}");
        let here = get_effective_access_for_profile(&team.pool, team.business, id)
            .await
            .unwrap();
        assert!(
            !here.is_admin && here.dash_permissions.is_empty(),
            "{person}"
        );
        assert!(here.apps.iter().all(|app| !app.has_access), "{person}");
    }
    assert_eq!(
        account_state(&team.pool, team.people["waiting"]).await,
        (
            team.business,
            "invitation".into(),
            "pending_invitation".into(),
            0,
            0
        )
    );

    service
        .accept_invite(&token, "Fixture-Passw0rd!")
        .await
        .unwrap();
    for business in [elsewhere.business, team.business] {
        let status: String = sqlx::query_scalar(
            "SELECT status FROM authorization_business_members \
             WHERE business_id = ? AND user_id = ?",
        )
        .bind(business)
        .bind(team.people["single"])
        .fetch_one(&team.pool)
        .await
        .unwrap();
        assert_eq!(status, "active");
    }
    let state = account_state(&team.pool, team.people["single"]).await;
    assert_eq!((state.2.as_str(), state.3), ("active", 1));
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to a migrated MySQL fixture"]
async fn access_saved_at_the_same_moment_does_not_deadlock() {
    let _guard = ONE_AT_A_TIME.lock().await;
    const NAMES: [&str; 8] = ["a", "b", "c", "d", "e", "f", "g", "h"];
    let team = team(&NAMES.map(|name| (name, "member", "active"))).await;
    let till = team.role("pos", "till", None, &[]).await;
    let team = std::sync::Arc::new(team);
    let mut saves = tokio::task::JoinSet::new();
    for round in 0..5 {
        for name in NAMES {
            let team = team.clone();
            saves.spawn(async move {
                let access = [grant("pos", &[till], &[])];
                let group = team
                    .repo
                    .create_group(
                        team.owner,
                        team.business,
                        &format!("{name}{round}"),
                        "",
                        "",
                        &["pos".to_string()],
                        &access,
                    )
                    .await?;
                team.save(name, &["pos"], &access, &[group]).await
            });
        }
        while let Some(saved) = saves.join_next().await {
            assert_eq!(saved.unwrap(), Ok(()), "round {round}");
        }
    }
    let active: (i64, i64) = sqlx::query_as(
        "SELECT CAST(SUM(user_id IS NOT NULL) AS SIGNED), CAST(SUM(group_id IS NOT NULL) AS SIGNED) \
         FROM authorization_license_assignments WHERE business_id = ? AND status = 'active'",
    )
    .bind(team.business)
    .fetch_one(&team.pool)
    .await
    .unwrap();
    assert_eq!(active, (8, 40));
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to a migrated MySQL fixture"]
async fn people_invited_at_the_same_moment_all_get_their_hr_records() {
    let _guard = ONE_AT_A_TIME.lock().await;
    let team = team(&[]).await;
    insert(
        &team.pool,
        &format!(
            "INSERT INTO hr_roles (owner_id, business_id, name, permissions, is_system) \
             VALUES ({0}, {0}, 'Employee', '{{}}', TRUE)",
            team.business
        ),
    )
    .await;
    let business = team.business;
    for _ in 0..6 {
        let mut saves = tokio::task::JoinSet::new();
        for _ in 0..8 {
            let person = user(&team.pool, "invited").await;
            // Twice, as two requests for one person must not add two records.
            for _ in 0..2 {
                let repo = TeamRepository::new(team.pool.clone());
                saves.spawn(async move {
                    repo.ensure_employee_for_user(business, person, "", "", "i@example.test")
                        .await?;
                    repo.ensure_staff_for_user(business, person, "member").await
                });
            }
        }
        while let Some(saved) = saves.join_next().await {
            assert_eq!(saved.unwrap(), Ok(()));
        }
    }
    let stored: (i64, i64, i64, i64) = sqlx::query_as(
        "SELECT COUNT(DISTINCT e.id), COUNT(DISTINCT e.user_id), COUNT(r.id), \
                (SELECT COUNT(*) FROM hr_staff s WHERE s.business_id = e.business_id) FROM hr_employees e \
         LEFT JOIN hr_employee_roles r ON r.employee_id = e.id WHERE e.business_id = ? GROUP BY e.business_id",
    )
    .bind(business)
    .fetch_one(&team.pool)
    .await
    .unwrap();
    assert_eq!(stored, (48, 48, 48, 48));
}

async fn system_role(pool: &MySqlPool, key: &str) -> i64 {
    sqlx::query_scalar("SELECT id FROM authorization_roles WHERE business_id = 0 AND role_key = ?")
        .bind(key)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// The HR profiles held by one person or group, by status, oldest first.
async fn hr_profiles(pool: &MySqlPool, business: i64, target: &str, id: i64) -> Vec<(i64, String)> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT role_id, CAST(status AS CHAR) FROM authorization_role_assignments \
         WHERE business_id = ? AND {target} = ? AND app_id = 'hr' AND status <> 'revoked' ORDER BY id"
    )))
    .bind(business)
    .bind(id)
    .fetch_all(pool)
    .await
    .unwrap()
}

const HR_ADMIN_ONLY: [&str; 6] = [
    "hr:employees:manage",
    "hr:employees:sensitive_view",
    "hr:time_off:approve",
    "hr:schedules:manage",
    "hr:payroll:view",
    "hr:roles:manage",
];

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to a migrated MySQL fixture"]
async fn hr_given_without_a_profile_opens_employee_self_service() {
    let _turn = ONE_AT_A_TIME.lock().await;
    let team = team(&[
        ("plain", "member", "active"),
        ("invited", "member", "pending"),
        ("manager", "member", "active"),
        ("grouped", "member", "active"),
        ("sales", "member", "active"),
    ])
    .await;
    let other = self::team(&[("plain", "member", "active")]).await;
    let employee = system_role(&team.pool, "hr.employee").await;
    let manager = system_role(&team.pool, "hr.manager").await;

    team.save("plain", &["hr"], &[], &[]).await.unwrap();
    // Saving again keeps one Employee profile, not two.
    team.save("plain", &["hr"], &[], &[]).await.unwrap();
    team.repo
        .upsert_normalized_authorization(
            team.business,
            team.owner,
            team.people["invited"],
            &["hr".to_string()],
            "member",
            "pending",
            &[],
            &[],
        )
        .await
        .unwrap();
    team.save("manager", &["hr"], &[grant("hr", &[manager], &[])], &[])
        .await
        .unwrap();
    team.save("sales", &["crm"], &[], &[]).await.unwrap();
    let floor = team
        .repo
        .create_group(
            team.owner,
            team.business,
            "Floor",
            "",
            "",
            &["hr".to_string()],
            &[],
        )
        .await
        .unwrap();
    team.save("grouped", &[], &[], &[floor]).await.unwrap();
    other.save("plain", &["crm"], &[], &[]).await.unwrap();

    let business = team.business;
    let person = |name: &str| team.people[name];
    assert_eq!(
        hr_profiles(&team.pool, business, "user_id", person("plain")).await,
        [(employee, "active".to_string())]
    );
    assert_eq!(
        hr_profiles(&team.pool, business, "user_id", person("invited")).await,
        [(employee, "pending".to_string())]
    );
    assert_eq!(
        hr_profiles(&team.pool, business, "user_id", person("manager")).await,
        [(manager, "active".to_string())]
    );
    assert_eq!(
        hr_profiles(&team.pool, business, "group_id", floor).await,
        [(employee, "active".to_string())]
    );

    let apps = vec!["hr".to_string(), "crm".to_string()];
    let access = |business: i64, id: i64| {
        let (pool, apps) = (team.pool.clone(), apps.clone());
        async move {
            load_snapshot(&pool, business, id, &apps)
                .await
                .unwrap()
                .map(resolve)
        }
    };
    for name in ["plain", "grouped"] {
        let hr = permissions(&access(business, person(name)).await.unwrap(), "hr");
        assert!(
            hr.contains(&"hr:time_off:request".to_string()),
            "{name}: {hr:?}"
        );
        assert!(
            HR_ADMIN_ONLY
                .iter()
                .all(|admin| !hr.iter().any(|held| held == admin)),
            "{name}: {hr:?}"
        );
    }
    let managing = permissions(&access(business, person("manager")).await.unwrap(), "hr");
    assert!(managing.contains(&"hr:time_off:approve".to_string()));
    // An invite only opens HR once it is accepted.
    assert!(permissions(&access(business, person("invited")).await.unwrap(), "hr").is_empty());
    team.repo
        .activate_normalized_authorization(business, person("invited"))
        .await
        .unwrap();
    assert!(!permissions(&access(business, person("invited")).await.unwrap(), "hr").is_empty());
    // Other apps keep needing a profile.
    let sales = access(business, person("sales")).await.unwrap();
    assert!(permissions(&sales, "crm").is_empty() && permissions(&sales, "hr").is_empty());

    // The other business is untouched, and its people get nothing here.
    let elsewhere = access(other.business, other.people["plain"]).await.unwrap();
    assert!(permissions(&elsewhere, "hr").is_empty());
    assert!(access(other.business, person("plain")).await.is_none());
    let other_hr: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM authorization_role_assignments WHERE business_id = ? AND app_id = 'hr'",
    )
    .bind(other.business)
    .fetch_one(&team.pool)
    .await
    .unwrap();
    assert_eq!(other_hr, 0);

    // Taking HR away takes the Employee profile with it.
    team.save("plain", &[], &[], &[]).await.unwrap();
    assert!(
        hr_profiles(&team.pool, business, "user_id", person("plain"))
            .await
            .is_empty()
    );
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to a migrated MySQL fixture"]
async fn people_already_given_hr_without_a_profile_get_employee_self_service_once() {
    const BACKFILL: &str = include_str!(
        "../../../internal/modules/organization/sql/schema/shared/zz_authorization_hr_employee_access.sql"
    );
    let _turn = ONE_AT_A_TIME.lock().await;
    let team = team(&[
        ("plain", "member", "active"),
        ("invited", "member", "pending"),
        ("manager", "member", "active"),
        ("revoked", "member", "active"),
        ("sales", "member", "active"),
    ])
    .await;
    let other = self::team(&[("plain", "member", "active")]).await;
    let employee = system_role(&team.pool, "hr.employee").await;
    let manager = system_role(&team.pool, "hr.manager").await;
    let (business, people) = (team.business, &team.people);
    let group = |name: &str| {
        let pool = team.pool.clone();
        let sql =
            format!("INSERT INTO user_groups (business_id, name) VALUES ({business}, '{name}')");
        async move { insert(&pool, &sql).await }
    };
    let (floor, leads) = (group("Floor").await, group("Leads").await);
    // The licence key holds a NULL user, so a group can carry HR twice.
    let kitchen = group("Kitchen").await;
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "INSERT INTO authorization_license_assignments (business_id, user_id, group_id, app_id, source, status) VALUES
            ({business}, {plain}, NULL, 'hr', 'explicit', 'active'),
            ({business}, {invited}, NULL, 'hr', 'explicit', 'pending'),
            ({business}, {manager_id}, NULL, 'hr', 'explicit', 'active'),
            ({business}, {revoked}, NULL, 'hr', 'explicit', 'revoked'),
            ({business}, {sales}, NULL, 'crm', 'explicit', 'active'),
            ({business}, NULL, {floor}, 'hr', 'group', 'active'),
            ({business}, NULL, {leads}, 'hr', 'group', 'active'),
            ({business}, NULL, {kitchen}, 'hr', 'group', 'active'),
            ({business}, NULL, {kitchen}, 'hr', 'group', 'active'),
            ({elsewhere}, {other_plain}, NULL, 'hr', 'explicit', 'active');
         INSERT INTO authorization_role_assignments (business_id, user_id, group_id, app_id, role_id, source, status) VALUES
            ({business}, {manager_id}, NULL, 'hr', {manager}, 'explicit', 'active'),
            ({business}, NULL, {leads}, 'hr', {manager}, 'group', 'active');",
        plain = people["plain"],
        invited = people["invited"],
        manager_id = people["manager"],
        revoked = people["revoked"],
        sales = people["sales"],
        elsewhere = other.business,
        other_plain = other.people["plain"],
    )))
    .execute(&team.pool)
    .await
    .unwrap();

    let count = || {
        let pool = team.pool.clone();
        async move {
            sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM authorization_role_assignments")
                .fetch_one(&pool)
                .await
                .unwrap()
        }
    };
    sqlx::raw_sql(BACKFILL).execute(&team.pool).await.unwrap();
    let once = count().await;
    sqlx::raw_sql(BACKFILL).execute(&team.pool).await.unwrap();
    assert_eq!(count().await, once, "running it again adds nothing");

    let profiles = |target: &'static str, business: i64, id: i64| {
        let pool = team.pool.clone();
        async move { hr_profiles(&pool, business, target, id).await }
    };
    let active = |role: i64| vec![(role, "active".to_string())];
    assert_eq!(
        profiles("user_id", business, people["plain"]).await,
        active(employee)
    );
    assert_eq!(
        profiles("user_id", business, people["invited"]).await,
        [(employee, "pending".to_string())]
    );
    assert_eq!(
        profiles("user_id", business, people["manager"]).await,
        active(manager)
    );
    assert!(profiles("user_id", business, people["revoked"])
        .await
        .is_empty());
    assert!(profiles("user_id", business, people["sales"])
        .await
        .is_empty());
    assert_eq!(
        profiles("group_id", business, floor).await,
        active(employee)
    );
    assert_eq!(profiles("group_id", business, leads).await, active(manager));
    assert_eq!(
        profiles("group_id", business, kitchen).await,
        active(employee)
    );
    assert_eq!(
        profiles("user_id", other.business, other.people["plain"]).await,
        active(employee)
    );
    assert!(profiles("user_id", business, other.people["plain"])
        .await
        .is_empty());
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to a migrated MySQL fixture"]
async fn a_business_without_a_site_name_still_has_its_own_name() {
    let _guard = ONE_AT_A_TIME.lock().await;
    let pool = pool().await;
    let repo = crate::config::repo::ConfigRepository::new(pool.clone());
    let owner = user(&pool, "owner").await;
    for site_name in ["", "Corner Cafe"] {
        let name = format!("Workspace {}", uuid::Uuid::new_v4());
        let business = insert(
            &pool,
            &format!("INSERT INTO businesses (name, owner_id) VALUES ('{name}', {owner})"),
        )
        .await;
        insert(
            &pool,
            &format!(
                "INSERT INTO config (owner_id, business_id, site_name, contact_email, contact_number, about_content) \
                 VALUES ({owner}, {business}, NULLIF('{site_name}', ''), '', '', '')"
            ),
        )
        .await;
        let record = repo.get_config(business).await.unwrap().unwrap();
        assert_eq!(
            (record.site_name, record.business_name),
            (site_name.to_string(), name)
        );
    }
}

/// The apps and roles a person holds directly in a business, waiting or in use.
async fn direct_access(pool: &MySqlPool, business: i64, user: i64) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT CONCAT(app_id, ' app ', status) AS held FROM authorization_license_assignments \
         WHERE business_id = ? AND user_id = ? AND status IN ('pending', 'active') \
         UNION ALL \
         SELECT CONCAT(app_id, ' role ', role_id, ' ', status) FROM authorization_role_assignments \
         WHERE business_id = ? AND user_id = ? AND status IN ('pending', 'active') \
         ORDER BY held",
    )
    .bind(business)
    .bind(user)
    .bind(business)
    .bind(user)
    .fetch_all(pool)
    .await
    .unwrap()
}

/// What `direct_access` returns for these apps with one role each.
fn holding(access: &[(&str, i64)], status: &str) -> Vec<String> {
    let mut held: Vec<String> = access
        .iter()
        .flat_map(|(app, role)| {
            [
                format!("{app} app {status}"),
                format!("{app} role {role} {status}"),
            ]
        })
        .collect();
    held.sort();
    held
}

async fn invite_with(
    team: &Team,
    person: &str,
    access: &[(&str, i64)],
) -> Result<String, crate::team::domain::TeamError> {
    team.service()
        .invite_user(
            team.owner,
            team.business,
            crate::team::domain::InviteUserInput {
                email: team.email(person).await,
                licensed_app_ids: access.iter().map(|(app, _)| app.to_string()).collect(),
                permission_profile_assignments: access
                    .iter()
                    .map(|(app, role)| grant(app, &[*role], &[]))
                    .collect(),
                ..Default::default()
            },
        )
        .await
        .map(|(_, token)| token)
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to a migrated MySQL fixture"]
async fn an_accepted_invite_gives_only_the_access_it_was_sent_with() {
    let _guard = ONE_AT_A_TIME.lock().await;
    let mut elsewhere = team(&[("active", "member", "active")]).await;
    let mut team = team(&[]).await;
    let person = team.people["outsider"];
    elsewhere.people.insert("person", person);
    team.people.insert("other", elsewhere.people["active"]);
    let finance = ("finance", system_role(&team.pool, "finance.manager").await);
    let crm = ("crm", system_role(&team.pool, "crm.manager").await);
    let service = team.service();
    let remove = |id: i64| service.deactivate_user(team.owner, team.business, id);
    let accept = |token: String| {
        let service = team.service();
        async move { service.accept_invite(&token, "Fixture-Passw0rd!").await }
    };
    let held = |business: i64, id: i64| direct_access(&team.pool, business, id);

    // The same person waits in another business, and another one already works there.
    invite_with(&elsewhere, "person", &[finance]).await.unwrap();
    elsewhere
        .save(
            "active",
            &["finance"],
            &[grant("finance", &[finance.1], &[])],
            &[],
        )
        .await
        .unwrap();

    // Removed before accepting, then invited with something else.
    let first = invite_with(&team, "outsider", &[finance]).await.unwrap();
    assert_eq!(
        held(team.business, person).await,
        holding(&[finance], "pending")
    );
    remove(person).await.unwrap();
    assert!(held(team.business, person).await.is_empty());
    assert!(accept(first).await.is_err());
    let token = invite_with(&team, "outsider", &[crm]).await.unwrap();
    accept(token).await.unwrap();
    assert_eq!(held(team.business, person).await, holding(&[crm], "active"));

    // Invited again with the same app, while waiting and after being removed.
    let other = team.people["other"];
    invite_with(&team, "other", &[finance, crm]).await.unwrap();
    invite_with(&team, "other", &[crm]).await.unwrap();
    assert_eq!(held(team.business, other).await, holding(&[crm], "pending"));
    remove(other).await.unwrap();
    let token = invite_with(&team, "other", &[crm]).await.unwrap();
    accept(token).await.unwrap();
    assert_eq!(held(team.business, other).await, holding(&[crm], "active"));
    remove(other).await.unwrap();
    assert!(held(team.business, other).await.is_empty());
    assert_eq!(held(team.business, person).await, holding(&[crm], "active"));

    // The other business kept what it gave.
    assert_eq!(
        held(elsewhere.business, person).await,
        holding(&[finance], "pending")
    );
    assert_eq!(
        held(elsewhere.business, other).await,
        holding(&[finance], "active")
    );
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to a migrated MySQL fixture"]
async fn a_plain_invite_gives_exactly_the_chosen_access() {
    let _guard = ONE_AT_A_TIME.lock().await;
    let team = team(&[]).await;
    let person = team.people["outsider"];
    let chosen = [
        ("finance", system_role(&team.pool, "finance.manager").await),
        ("crm", system_role(&team.pool, "crm.manager").await),
    ];
    let token = invite_with(&team, "outsider", &chosen).await.unwrap();
    team.service()
        .accept_invite(&token, "Fixture-Passw0rd!")
        .await
        .unwrap();
    assert_eq!(
        direct_access(&team.pool, team.business, person).await,
        holding(&chosen, "active")
    );
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to a migrated MySQL fixture"]
async fn ending_employment_cancels_an_open_invitation_here_only() {
    let _guard = ONE_AT_A_TIME.lock().await;
    let mut elsewhere = team(&[]).await;
    let team = team(&[]).await;
    let person = team.people["outsider"];
    elsewhere.people.insert("person", person);
    let finance = ("finance", system_role(&team.pool, "finance.manager").await);
    for (team, name) in [(&team, "outsider"), (&elsewhere, "person")] {
        invite_with(team, name, &[finance]).await.unwrap();
    }
    team.repo
        .revoke_business_user_permissions(team.business, person)
        .await
        .unwrap();
    assert!(direct_access(&team.pool, team.business, person)
        .await
        .is_empty());
    assert_eq!(
        direct_access(&team.pool, elsewhere.business, person).await,
        holding(&[finance], "pending")
    );
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to a migrated MySQL fixture"]
async fn archiving_a_role_takes_it_out_of_open_invitations() {
    let _guard = ONE_AT_A_TIME.lock().await;
    let team = team(&[]).await;
    let person = team.people["outsider"];
    let archived = team.role("crm", "archived", None, &[]).await;
    let kept = system_role(&team.pool, "finance.manager").await;
    invite_with(&team, "outsider", &[("crm", archived), ("finance", kept)])
        .await
        .unwrap();
    PermissionRepository::new(team.pool.clone())
        .archive_normalized(team.business, team.owner, archived, "")
        .await
        .unwrap();
    let mut expected = holding(&[("finance", kept)], "pending");
    expected.insert(0, "crm app pending".into());
    assert_eq!(
        direct_access(&team.pool, team.business, person).await,
        expected
    );
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to a migrated MySQL fixture"]
async fn new_access_replaces_what_an_active_member_never_accepted() {
    let _guard = ONE_AT_A_TIME.lock().await;
    let team = team(&[
        ("edited", "member", "active"),
        ("asked", "member", "active"),
    ])
    .await;
    let business = team.business;
    let finance = system_role(&team.pool, "finance.manager").await;
    let crm = system_role(&team.pool, "crm.manager").await;
    // An active member can still have access waiting from an invitation.
    for name in ["edited", "asked"] {
        let person = team.people[name];
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "INSERT INTO authorization_license_assignments (business_id, user_id, app_id, status) VALUES
                ({business}, {person}, 'finance', 'pending'), ({business}, {person}, 'crm', 'pending');
             INSERT INTO authorization_role_assignments (business_id, user_id, app_id, role_id, status) VALUES
                ({business}, {person}, 'finance', {finance}, 'pending'), ({business}, {person}, 'crm', {crm}, 'pending');"
        )))
        .execute(&team.pool)
        .await
        .unwrap();
    }
    team.save(
        "edited",
        &["finance"],
        &[grant("finance", &[finance], &[])],
        &[],
    )
    .await
    .unwrap();
    // Granting a request adds the app alone, without a role.
    team.service()
        .approve_access_request(team.owner, business, 0, team.people["asked"], "crm")
        .await
        .unwrap();
    for (name, expected) in [
        ("edited", holding(&[("finance", finance)], "active")),
        ("asked", vec!["crm app active".to_string()]),
    ] {
        let person = team.people[name];
        team.repo
            .activate_normalized_authorization(business, person)
            .await
            .unwrap();
        assert_eq!(
            direct_access(&team.pool, business, person).await,
            expected,
            "{name}"
        );
    }
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to a migrated MySQL fixture"]
async fn invitations_saved_at_the_same_moment_do_not_deadlock() {
    let _guard = ONE_AT_A_TIME.lock().await;
    const NAMES: [&str; 8] = ["a", "b", "c", "d", "e", "f", "g", "h"];
    let team = std::sync::Arc::new(team(&NAMES.map(|name| (name, "member", "pending"))).await);
    let crm = system_role(&team.pool, "crm.manager").await;
    let mut saves = tokio::task::JoinSet::new();
    for round in 0..5 {
        // Twice, as two people can invite the same person at once.
        for name in NAMES.into_iter().chain(NAMES) {
            let team = team.clone();
            saves.spawn(async move {
                team.repo
                    .upsert_normalized_authorization(
                        team.business,
                        team.owner,
                        team.people[name],
                        &["crm".to_string()],
                        "member",
                        "pending",
                        &[grant("crm", &[crm], &[])],
                        &[],
                    )
                    .await
                    .map_err(|error| error.to_string())
            });
        }
        while let Some(saved) = saves.join_next().await {
            assert_eq!(saved.unwrap(), Ok(()), "round {round}");
        }
    }
    for name in NAMES {
        assert_eq!(
            direct_access(&team.pool, team.business, team.people[name]).await,
            holding(&[("crm", crm)], "pending"),
            "{name}"
        );
    }
}

/// Invites this address as the owner and gives the status of the answer.
async fn send_invite(team: &Team, path: &str, email: &str) -> u16 {
    use axum::body::Body;
    use axum::http::Request;
    use onion_platform::auth::AuthUser;
    use tower::ServiceExt;

    let owner = AuthUser {
        user_id: team.owner,
        business_id: team.business,
        effective_access: Some(EffectiveAccess {
            is_owner: true,
            ..Default::default()
        }),
        ..Default::default()
    };
    let request = serde_json::json!({
        "email": email,
        "emails": [email],
        "full_name": "Fixture",
        "member_type": "member",
        "licensed_app_ids": [],
        "permission_profile_assignments": [],
        "group_ids": [],
    });
    crate::team::router(std::sync::Arc::new(team.service()))
        .layer(axum::Extension(owner))
        .oneshot(
            Request::post(format!("/hub/team/invitations/v1/invitations{path}"))
                .header("content-type", "application/json")
                .body(Body::from(request.to_string()))
                .unwrap(),
        )
        .await
        .unwrap()
        .status()
        .as_u16()
}

/// Where mail to this address went, as it was written.
async fn mail(team: &Team, address: &str) -> Vec<String> {
    sqlx::query_scalar("SELECT to_email FROM email_jobs WHERE to_email = ? ORDER BY id")
        .bind(address)
        .fetch_all(&team.pool)
        .await
        .unwrap()
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to a migrated MySQL fixture"]
async fn an_invitation_goes_to_the_stored_address_of_the_account() {
    let _guard = ONE_AT_A_TIME.lock().await;
    let team = team(&[("waiting", "member", "pending")]).await;
    for person in ["outsider", "waiting"] {
        let stored = team.email(person).await;
        for path in ["", "/bulk"] {
            let status = send_invite(&team, path, &stored.to_uppercase()).await;
            assert_eq!(status, 200, "{person}");
        }
        let resend = format!("/{}/resend", team.people[person]);
        assert_eq!(send_invite(&team, &resend, "").await, 200, "{person}");
        assert_eq!(
            mail(&team, &stored).await,
            vec![stored.clone(); 3],
            "{person}"
        );
    }
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to a migrated MySQL fixture"]
async fn an_invitation_needs_the_exact_address_of_the_account() {
    let _guard = ONE_AT_A_TIME.lock().await;
    let team = team(&[("waiting", "member", "pending")]).await;
    for person in ["outsider", "waiting"] {
        let id = team.people[person];
        let stored = team.email(person).await;
        let other = stored.replace("example", "éxample");
        let before = invite_records(&team.pool, id).await;
        assert_eq!(send_invite(&team, "", &other).await, 400, "{person}");
        assert_eq!(send_invite(&team, "/bulk", &other).await, 200, "{person}");
        assert!(mail(&team, &stored).await.is_empty(), "{person}");
        assert!(mail(&team, &other).await.is_empty(), "{person}");
        assert_eq!(invite_records(&team.pool, id).await, before, "{person}");
    }
}
