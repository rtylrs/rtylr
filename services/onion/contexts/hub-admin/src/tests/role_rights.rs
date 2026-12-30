use axum::body::Body;
use axum::http::Request;
use onion_platform::auth::AuthUser;
use serde_json::{json, Value};
use tower::ServiceExt;

use super::*;
use crate::permission::service::PermissionService;
use crate::team::domain::{InviteUserInput, TeamError, UpdatePermissionsInput};

const HUB: [&str; 8] = [
    "hub:groups:manage",
    "hub:licenses:manage",
    "hub:roles:archive",
    "hub:roles:create",
    "hub:roles:edit",
    "hub:roles:view",
    "hub:team:edit",
    "hub:team:view",
];

/// A manager who holds two till rights everywhere, one who holds them in one shop,
/// and two members who hold one of them in that shop.
struct Rights {
    team: Team,
    pos: Vec<String>,
    till: i64,
    shop: String,
    other_shop: String,
}

async fn rights() -> Rights {
    let team = team(&[
        ("admin", "admin", "active"),
        ("manager", "member", "active"),
        ("shop", "member", "active"),
        ("member", "member", "active"),
        ("colleague", "member", "active"),
    ])
    .await;
    let pos = team.catalog("pos", 3).await;
    let hub = team.role("dash", "hub", None, &HUB).await;
    let floor = team.role("pos", "floor", None, &[&pos[0], &pos[1]]).await;
    let till = team.role("pos", "till", None, &[&pos[0]]).await;
    let shop = team.location(team.business).await.to_string();
    let other_shop = team.location(team.business).await.to_string();
    let here = [("pos_location", shop.clone())];
    for (person, access) in [
        (
            "manager",
            vec![grant("dash", &[hub], &[]), grant("pos", &[floor], &[])],
        ),
        (
            "shop",
            vec![grant("dash", &[hub], &[]), grant("pos", &[floor], &here)],
        ),
        ("member", vec![grant("pos", &[till], &here)]),
        ("colleague", vec![grant("pos", &[till], &here)]),
    ] {
        team.save(person, &["pos"], &access, &[]).await.unwrap();
    }
    Rights {
        team,
        pos,
        till,
        shop,
        other_shop,
    }
}

impl Rights {
    async fn send(&self, person: &str, method: &str, path: &str, body: Value) -> (u16, Value) {
        let user_id = self.team.people[person];
        let apps = ["pos".to_string()];
        let access = load_snapshot(&self.team.pool, self.team.business, user_id, &apps)
            .await
            .unwrap()
            .map(resolve);
        let service = PermissionService::new(
            PermissionRepository::new(self.team.pool.clone()),
            self.team.service().backplane,
            std::sync::Arc::new(SameBusiness),
        );
        let response = crate::permission::router(std::sync::Arc::new(service))
            .layer(axum::Extension(AuthUser {
                user_id,
                business_id: self.team.business,
                effective_access: access,
                ..Default::default()
            }))
            .oneshot(
                Request::builder()
                    .method(method)
                    .uri(format!("/hub/permission/v1/{path}"))
                    .header("content-type", "application/json")
                    .body(Body::from(body.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        let status = response.status().as_u16();
        let bytes = axum::body::to_bytes(response.into_body(), 1 << 20).await;
        let answer = serde_json::from_slice(&bytes.unwrap()).unwrap_or_default();
        (status, answer)
    }

    /// Creates a role and returns the answer with the id of the new role.
    async fn create(&self, person: &str, own: &[&String], parent: Option<i64>) -> (u16, i64) {
        let body = role_body("pos", own, parent);
        let (status, answer) = self.send(person, "POST", "roles", body).await;
        (status, id(&answer["role"]))
    }

    async fn assign(&self, person: &str, role: i64, shops: &[&String]) -> (u16, i64) {
        let scopes: Vec<String> = shops
            .iter()
            .map(|id| format!("pos_location:{id}"))
            .collect();
        self.assign_for(person, role, &scopes).await
    }

    /// Gives the role for these scopes, sent as they are written.
    async fn assign_for(&self, person: &str, role: i64, scopes: &[String]) -> (u16, i64) {
        let body = json!({
            "role_id": role.to_string(),
            "app_id": "pos",
            "user_id": self.team.people["member"].to_string(),
            "is_primary": false,
            "scopes": scopes,
        });
        let (status, answer) = self.send(person, "POST", "role-assignments", body).await;
        (status, id(&answer["assignment"]))
    }

    async fn on_team_page(
        &self,
        person: &str,
        target: &str,
        role: i64,
        shop: Option<&String>,
    ) -> Result<(), TeamError> {
        let here: Vec<_> = shop
            .iter()
            .map(|id| ("pos_location", id.to_string()))
            .collect();
        let input = UpdatePermissionsInput {
            user_id: self.team.people[target],
            permission_profile_assignments: Some(vec![grant("pos", &[role], &here)]),
            ..Default::default()
        };
        self.team
            .service()
            .update_permissions(self.team.people[person], self.team.business, input)
            .await
    }

    /// Every role with its rights and every active assignment with its shops.
    async fn saved(&self) -> (Vec<String>, Vec<String>) {
        let roles =
            "SELECT CONCAT_WS('|', r.id, r.lifecycle, r.version, IFNULL(r.parent_role_id, ''), \
             IFNULL((SELECT GROUP_CONCAT(permission_key ORDER BY permission_key) \
                     FROM authorization_role_permissions WHERE role_id = r.id), '')) \
             FROM authorization_roles r WHERE r.business_id = ? ORDER BY r.id";
        let given = "SELECT CONCAT_WS('|', a.id, IFNULL(a.user_id, ''), IFNULL(a.group_id, ''), a.role_id, \
             IFNULL((SELECT GROUP_CONCAT(scope_id ORDER BY scope_id) \
                     FROM authorization_role_assignment_scopes WHERE assignment_id = a.id), '')) \
             FROM authorization_role_assignments a \
             WHERE a.business_id = ? AND a.status = 'active' ORDER BY a.id";
        let mut rows = Vec::new();
        for query in [roles, given] {
            rows.push(
                sqlx::query_scalar::<_, String>(query)
                    .bind(self.team.business)
                    .fetch_all(&self.team.pool)
                    .await
                    .unwrap(),
            );
        }
        let given = rows.pop().unwrap();
        (rows.pop().unwrap(), given)
    }
}

fn role_body(app: &str, own: &[&String], parent: Option<i64>) -> Value {
    json!({
        "name": "Role",
        "description": "",
        "app_id": app,
        "parent_role_id": parent.map(|id| id.to_string()),
        "scope_rules": [],
        "permissions": own,
    })
}

fn id(row: &Value) -> i64 {
    row["id"]
        .as_str()
        .and_then(|id| id.parse().ok())
        .unwrap_or(0)
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to a migrated MySQL fixture"]
async fn roles_within_ones_own_rights_can_be_saved_and_given() {
    let _turn = ONE_AT_A_TIME.lock().await;
    let rights = rights().await;
    let (first, second, third) = (&rights.pos[0], &rights.pos[1], &rights.pos[2]);

    let (status, plain) = rights.create("manager", &[first], None).await;
    assert_eq!(status, 200);
    let (status, child) = rights.create("manager", &[second], Some(plain)).await;
    assert_eq!(status, 200);
    let path = format!("roles/{child}");
    let body = role_body("pos", &[first, second], Some(plain));
    assert_eq!(rights.send("manager", "PUT", &path, body).await.0, 200);
    let copy = json!({"name": "Copy", "description": ""});
    let (status, answer) = rights
        .send("manager", "POST", &format!("{path}/clone"), copy)
        .await;
    assert_eq!(status, 200);
    let copy = id(&answer["role"]);
    let (status, given) = rights.assign("manager", child, &[]).await;
    assert_eq!(status, 200);
    let given = format!("role-assignments/{given}");
    assert_eq!(
        rights
            .send("manager", "DELETE", &given, Value::Null)
            .await
            .0,
        200
    );
    rights
        .on_team_page("manager", "colleague", child, None)
        .await
        .unwrap();
    let service = rights.team.service();
    service
        .create_group(
            rights.team.people["manager"],
            rights.team.business,
            "Floor",
            "",
            "",
            &["pos".to_string()],
            &[grant("pos", &[child], &[])],
        )
        .await
        .unwrap();
    let archive = format!("roles/{copy}/archive");
    assert_eq!(
        rights
            .send("manager", "POST", &archive, json!({"reason": ""}))
            .await
            .0,
        200
    );
    assert_eq!(
        rights.send("manager", "DELETE", &path, Value::Null).await.0,
        200
    );

    // The owner and an admin hold every right.
    for person in ["owner", "admin"] {
        let (status, wide) = rights.create(person, &[third], Some(plain)).await;
        assert_eq!(status, 200, "{person}");
        assert_eq!(rights.assign(person, wide, &[]).await.0, 200, "{person}");
        rights
            .on_team_page(person, "colleague", wide, None)
            .await
            .unwrap();
    }
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to a migrated MySQL fixture"]
async fn the_rights_of_a_parent_role_count_when_a_role_is_saved_or_given() {
    let _turn = ONE_AT_A_TIME.lock().await;
    let rights = rights().await;
    let team = &rights.team;
    let (first, third) = (&rights.pos[0], &rights.pos[2]);
    let top = team.role("pos", "top", None, &[third]).await;
    let wide = team.role("pos", "wide", Some(top), &[]).await;
    let child = team.role("pos", "child", Some(wide), &[first]).await;
    let hub = team
        .role("dash", "lead", None, &["hub:team:deactivate"])
        .await;
    let (_, given) = rights.assign("owner", child, &[]).await;
    let group = team
        .repo
        .create_group(
            team.owner,
            team.business,
            "Leads",
            "",
            "",
            &["pos".to_string()],
            &[grant("pos", &[child], &[])],
        )
        .await
        .unwrap();
    let before = rights.saved().await;

    assert_eq!(rights.create("manager", &[], Some(wide)).await.0, 403);
    let body = role_body("dash", &[], Some(hub));
    assert_eq!(rights.send("manager", "POST", "roles", body).await.0, 403);
    assert_eq!(rights.assign("manager", child, &[]).await.0, 403);
    for (method, path, body) in [
        (
            "PUT",
            format!("roles/{}", rights.till),
            role_body("pos", &[first], Some(wide)),
        ),
        (
            "PUT",
            format!("roles/{child}"),
            role_body("pos", &[first], None),
        ),
        (
            "POST",
            format!("roles/{child}/clone"),
            json!({"name": "Copy", "description": ""}),
        ),
        (
            "POST",
            format!("roles/{child}/archive"),
            json!({"reason": ""}),
        ),
        ("DELETE", format!("roles/{child}"), Value::Null),
        ("DELETE", format!("role-assignments/{given}"), Value::Null),
    ] {
        let (status, _) = rights.send("manager", method, &path, body).await;
        assert_eq!(status, 403, "{method} {path}");
    }

    let manager = team.people["manager"];
    let service = team.service();
    let refused = |result: Result<(), TeamError>| {
        assert!(
            matches!(result, Err(TeamError::DelegationCeiling)),
            "{result:?}"
        );
    };
    refused(
        rights
            .on_team_page("manager", "colleague", child, None)
            .await,
    );
    let invite = InviteUserInput {
        email: team.email("outsider").await,
        licensed_app_ids: vec!["pos".into()],
        permission_profile_assignments: vec![grant("pos", &[child], &[])],
        ..Default::default()
    };
    refused(
        service
            .invite_user(manager, team.business, invite)
            .await
            .map(|_| ()),
    );
    let apps = ["pos".to_string()];
    let access = [grant("pos", &[child], &[])];
    let new_group = service.create_group(manager, team.business, "New", "", "", &apps, &access);
    refused(new_group.await.map(|_| ()));
    let join = UpdatePermissionsInput {
        user_id: team.people["member"],
        group_ids: Some(vec![group]),
        ..Default::default()
    };
    refused(
        service
            .update_permissions(manager, team.business, join)
            .await,
    );
    assert_eq!(rights.saved().await, before);

    // What someone already has can be saved again.
    let same = rights.on_team_page("manager", "member", child, None);
    same.await.unwrap();

    // An archived parent gives nothing, so the role is within the manager's rights.
    let archive = format!("roles/{wide}/archive");
    assert_eq!(
        rights
            .send("owner", "POST", &archive, json!({"reason": ""}))
            .await
            .0,
        200
    );
    let within = rights.on_team_page("manager", "colleague", child, None);
    within.await.unwrap();
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to a migrated MySQL fixture"]
async fn a_right_held_for_one_shop_is_given_for_that_shop_only() {
    let _turn = ONE_AT_A_TIME.lock().await;
    let rights = rights().await;
    let (here, there) = (&rights.shop, &rights.other_shop);
    let (first, second) = (&rights.pos[0], &rights.pos[1]);
    let serve = rights.team.role("pos", "serve", None, &[second]).await;

    for shops in [&[][..], &[there][..], &[here, there][..]] {
        assert_eq!(
            rights.assign("shop", serve, shops).await.0,
            403,
            "{shops:?}"
        );
    }
    let (_, elsewhere) = rights.assign("owner", serve, &[there]).await;
    let before = rights.saved().await;

    for shop in [None, Some(there)] {
        let result = rights.on_team_page("shop", "colleague", serve, shop).await;
        assert!(
            matches!(result, Err(TeamError::DelegationCeiling)),
            "{result:?}"
        );
    }
    // A role holds for the whole business.
    assert_eq!(rights.create("shop", &[first], None).await.0, 403);
    for (method, path, body) in [
        (
            "PUT",
            format!("roles/{serve}"),
            role_body("pos", &[second], None),
        ),
        (
            "POST",
            format!("roles/{serve}/clone"),
            json!({"name": "Copy", "description": ""}),
        ),
        ("DELETE", format!("roles/{serve}"), Value::Null),
        (
            "DELETE",
            format!("role-assignments/{elsewhere}"),
            Value::Null,
        ),
    ] {
        let (status, _) = rights.send("shop", method, &path, body).await;
        assert_eq!(status, 403, "{method} {path}");
    }
    assert_eq!(rights.saved().await, before);

    let elsewhere = format!("role-assignments/{elsewhere}");
    assert_eq!(
        rights
            .send("owner", "DELETE", &elsewhere, Value::Null)
            .await
            .0,
        200
    );
    let (status, given) = rights.assign("shop", serve, &[here]).await;
    assert_eq!(status, 200);
    let given = format!("role-assignments/{given}");
    assert_eq!(
        rights.send("shop", "DELETE", &given, Value::Null).await.0,
        200
    );
    rights
        .on_team_page("shop", "colleague", serve, Some(here))
        .await
        .unwrap();
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to a migrated MySQL fixture"]
async fn a_role_is_given_only_for_well_written_locations_of_the_business() {
    let _turn = ONE_AT_A_TIME.lock().await;
    let rights = rights().await;
    let serve = rights
        .team
        .role("pos", "serve", None, &[&rights.pos[1]])
        .await;
    let other = team(&[]).await;
    let here = format!("pos_location:{}", rights.shop);
    let foreign = format!("pos_location:{}", other.location(other.business).await);
    let garbage = "garbage".to_string();
    let before = rights.saved().await;
    for (person, scopes, expected) in [
        ("shop", vec![here.clone(), garbage.clone()], 400),
        ("shop", vec![garbage.clone()], 403),
        ("shop", vec![foreign.clone()], 403),
        ("shop", vec![here.clone(), foreign.clone()], 403),
        ("manager", vec![garbage.clone()], 400),
        ("manager", vec![here, garbage], 400),
        ("manager", vec![foreign], 400),
    ] {
        let (status, _) = rights.assign_for(person, serve, &scopes).await;
        assert_eq!(status, expected, "{person} {scopes:?}");
        assert_eq!(rights.saved().await, before, "{person} {scopes:?}");
    }
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to a migrated MySQL fixture"]
async fn a_role_is_never_above_its_own_parent() {
    let _turn = ONE_AT_A_TIME.lock().await;
    let rights = rights().await;
    let team = &rights.team;
    let (first, second) = (&rights.pos[0], &rights.pos[1]);
    let top = team.role("pos", "top", None, &[first]).await;
    let child = team.role("pos", "child", Some(top), &[second]).await;
    let before = rights.saved().await;
    for parent in [top, child] {
        let body = role_body("pos", &[first], Some(parent));
        let (status, _) = rights
            .send("owner", "PUT", &format!("roles/{top}"), body)
            .await;
        assert_eq!(status, 400);
    }
    assert_eq!(rights.saved().await, before);

    let foreign = self::team(&[])
        .await
        .role("pos", "foreign", None, &[first])
        .await;
    assert_eq!(rights.create("owner", &[first], Some(foreign)).await.0, 404);
    assert_eq!(
        rights.create("manager", &[first], Some(foreign)).await.0,
        404
    );
    assert_eq!(rights.assign("manager", foreign, &[]).await.0, 404);

    // Two rows that name each other still give the rights of both.
    sqlx::query("UPDATE authorization_roles SET parent_role_id = ? WHERE id = ?")
        .bind(child)
        .bind(top)
        .execute(&team.pool)
        .await
        .unwrap();
    let grants = get_role_grants(&team.pool, team.business, &[top, child])
        .await
        .unwrap();
    let both = vec![first.clone(), second.clone()];
    assert_eq!(grants[&top], ("pos".to_string(), both.clone()));
    assert_eq!(grants[&child], ("pos".to_string(), both));
    let body = role_body("pos", &[first], None);
    let (status, _) = rights
        .send("owner", "PUT", &format!("roles/{top}"), body)
        .await;
    assert_eq!(status, 200);
}
