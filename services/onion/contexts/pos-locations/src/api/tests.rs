use super::*;
use crate::infrastructure::{LocationLimitReader, SqlxLocationRepository};
use axum::body::{to_bytes, Body};
use onion_platform::authorization::{EffectiveAccess, EffectiveAppAccess, Scope};
use onion_platform::tenant::TenantResolver;
use serde_json::{json, Value};
use sqlx::mysql::MySqlPoolOptions;
use std::collections::HashMap;

const SHOP: i64 = 7_410_001;
const OTHER: i64 = 7_410_002;

struct TestTenant;

#[async_trait::async_trait]
impl TenantResolver for TestTenant {
    async fn resolve_business_id(&self, business: i64, _: i64) -> Result<i64, String> {
        Ok(business)
    }
}

/// The shop's plan allows two locations; the other business has no limit.
struct TwoForTheShop;

#[async_trait::async_trait]
impl LocationLimitReader for TwoForTheShop {
    async fn location_limit(&self, business_id: i64) -> Result<(i64, bool), String> {
        Ok(if business_id == SHOP {
            (2, true)
        } else {
            (0, false)
        })
    }
}

mod stock;

async fn service() -> Arc<LocationsService> {
    service_and_pool().await.0
}

/// One connection, so the location table below stays this test's own.
async fn service_and_pool() -> (Arc<LocationsService>, sqlx::MySqlPool) {
    let pool = MySqlPoolOptions::new()
        .max_connections(1)
        .after_connect(|conn, _| {
            Box::pin(async move {
                sqlx::Executor::execute(
                    conn,
                    "CREATE TEMPORARY TABLE test_locations LIKE pos_locations;
                     ALTER TABLE test_locations RENAME TO pos_locations;
                     CREATE TEMPORARY TABLE test_locks LIKE pos_location_creation_locks;
                     ALTER TABLE test_locks RENAME TO pos_location_creation_locks;",
                )
                .await?;
                Ok(())
            })
        })
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    let repository = SqlxLocationRepository::new(pool.clone())
        .with_location_limit_reader(Arc::new(TwoForTheShop));
    let service = Arc::new(LocationsService::new(
        Arc::new(repository),
        Arc::new(TestTenant),
    ));
    (service, pool)
}

/// A business member as the auth middleware binds them. Nobody here holds the
/// POS app: the business has not set POS up.
fn caller(business_id: i64, user_id: i64, access: EffectiveAccess) -> AuthUser {
    AuthUser {
        user_id,
        business_id,
        effective_access: Some(EffectiveAccess {
            business_id,
            ..access
        }),
        ..Default::default()
    }
}

fn owner(business_id: i64) -> AuthUser {
    caller(
        business_id,
        1,
        EffectiveAccess {
            is_owner: true,
            subscribed_apps: vec!["hr".into()],
            apps: vec![EffectiveAppAccess {
                app_id: "hr".into(),
                licensed: true,
                has_access: true,
                ..Default::default()
            }],
            ..Default::default()
        },
    )
}

fn admin(business_id: i64) -> AuthUser {
    caller(
        business_id,
        2,
        EffectiveAccess {
            is_admin: true,
            ..Default::default()
        },
    )
}

fn member(business_id: i64) -> AuthUser {
    caller(
        business_id,
        3,
        EffectiveAccess {
            dash_permissions: vec!["hub:dashboard:view".into()],
            ..Default::default()
        },
    )
}

/// A member whose role may change business settings is still not an owner or admin.
fn settings_member(business_id: i64) -> AuthUser {
    caller(
        business_id,
        4,
        EffectiveAccess {
            dash_permissions: vec![
                "hub:dashboard:view".into(),
                "hub:business:settings:view".into(),
                "hub:business:settings:manage".into(),
            ],
            ..Default::default()
        },
    )
}

/// A POS manager whose `pos:employees:manage` covers the given locations, or
/// the whole business when there are none.
fn pos_manager(business_id: i64, user_id: i64, locations: &[i64]) -> AuthUser {
    let permission = "pos:employees:manage".to_string();
    let scopes = locations
        .iter()
        .map(|id| Scope {
            scope_type: "pos_location".into(),
            id: id.to_string(),
        })
        .collect();
    caller(
        business_id,
        user_id,
        EffectiveAccess {
            dash_permissions: vec!["hub:dashboard:view".into()],
            subscribed_apps: vec!["pos".into()],
            apps: vec![EffectiveAppAccess {
                app_id: "pos".into(),
                licensed: true,
                has_access: true,
                permissions: vec![permission.clone()],
                permission_scopes: HashMap::from([(permission, scopes)]),
                ..Default::default()
            }],
            ..Default::default()
        },
    )
}

async fn create(service: &Arc<LocationsService>, user: &AuthUser, body: Value) -> Response {
    create_location(
        State(service.clone()),
        Extension(user.clone()),
        Request::new(Body::from(body.to_string())),
    )
    .await
}

async fn update(
    service: &Arc<LocationsService>,
    user: &AuthUser,
    id: i64,
    body: Value,
) -> Response {
    update_location(
        State(service.clone()),
        Extension(user.clone()),
        Path(id.to_string()),
        Request::new(Body::from(body.to_string())),
    )
    .await
}

async fn list(service: &Arc<LocationsService>, user: &AuthUser) -> Response {
    list_locations(State(service.clone()), Extension(user.clone())).await
}

async fn body<T: serde::de::DeserializeOwned>(response: Response) -> T {
    let bytes = to_bytes(response.into_body(), MAX_REQUEST_BODY_BYTES)
        .await
        .unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

async fn created(response: Response) -> i64 {
    assert_eq!(response.status(), StatusCode::OK);
    body::<CreateLocationResponse>(response).await.location_id
}

async fn locations(response: Response) -> Vec<Location> {
    assert_eq!(response.status(), StatusCode::OK);
    body::<ListLocationsResponse>(response).await.locations
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn owners_and_admins_manage_locations_without_pos_and_members_only_read() {
    let service = service().await;

    let downtown = created(
        create(
            &service,
            &owner(SHOP),
            json!({"name": "  [test] Downtown  ", "address": "Hamra St", "phone": "01 234"}),
        )
        .await,
    )
    .await;
    let harbour = created(
        create(
            &service,
            &admin(SHOP),
            json!({"name": "[test] Harbour", "address": "", "phone": ""}),
        )
        .await,
    )
    .await;

    for user in [member(SHOP), settings_member(SHOP)] {
        assert_eq!(
            create(&service, &user, json!({"name": "[test] Kiosk"}))
                .await
                .status(),
            StatusCode::FORBIDDEN
        );
        assert_eq!(
            update(&service, &user, downtown, json!({"name": "[test] Renamed"}))
                .await
                .status(),
            StatusCode::FORBIDDEN
        );
    }
    let outsider = AuthUser {
        user_id: 5,
        business_id: SHOP,
        ..Default::default()
    };
    assert_eq!(
        list(&service, &outsider).await.status(),
        StatusCode::FORBIDDEN
    );

    let seen = locations(list(&service, &member(SHOP)).await).await;
    let names: Vec<_> = seen.iter().map(|location| location.name.as_str()).collect();
    assert_eq!(names, ["[test] Downtown", "[test] Harbour"]);
    assert_eq!(seen[0].address, "Hamra St");
    assert!(seen.iter().all(|location| location.is_active));

    let renamed = update(
        &service,
        &admin(SHOP),
        downtown,
        json!({"name": "[test] Downtown Hamra", "address": "Hamra St 12", "phone": "", "is_active": false}),
    )
    .await;
    assert_eq!(renamed.status(), StatusCode::OK);
    let seen = locations(list(&service, &owner(SHOP)).await).await;
    let downtown_row = seen
        .iter()
        .find(|location| location.id == downtown)
        .unwrap();
    assert_eq!(
        (
            downtown_row.name.as_str(),
            downtown_row.address.as_str(),
            downtown_row.phone.as_str()
        ),
        ("[test] Downtown Hamra", "Hamra St 12", "")
    );
    assert!(!downtown_row.is_active);
    assert!(
        seen.iter()
            .find(|location| location.id == harbour)
            .unwrap()
            .is_active
    );
    assert_eq!(
        update(
            &service,
            &owner(SHOP),
            downtown,
            json!({"name": "[test] Downtown Hamra", "is_active": true})
        )
        .await
        .status(),
        StatusCode::OK
    );

    // A deactivated location still counts toward the plan's two.
    let refused = create(&service, &owner(SHOP), json!({"name": "[test] Third"})).await;
    assert_eq!(refused.status(), StatusCode::PAYMENT_REQUIRED);
    assert_eq!(locations(list(&service, &owner(SHOP)).await).await.len(), 2);

    // The other business sees none of the shop's locations and cannot change them.
    assert!(locations(list(&service, &member(OTHER)).await)
        .await
        .is_empty());
    for user in [owner(OTHER), admin(OTHER)] {
        assert_eq!(
            update(&service, &user, downtown, json!({"name": "[test] Taken"}))
                .await
                .status(),
            StatusCode::NOT_FOUND
        );
    }
    let theirs =
        created(create(&service, &owner(OTHER), json!({"name": "[test] Elsewhere"})).await).await;
    assert_eq!(
        update(
            &service,
            &admin(SHOP),
            theirs,
            json!({"name": "[test] Taken"})
        )
        .await
        .status(),
        StatusCode::NOT_FOUND
    );
    let shop_names: Vec<_> = locations(list(&service, &owner(SHOP)).await)
        .await
        .into_iter()
        .map(|location| location.name)
        .collect();
    assert_eq!(shop_names, ["[test] Downtown Hamra", "[test] Harbour"]);
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn location_fields_are_checked_before_they_reach_the_table() {
    let service = service().await;
    for body in [
        json!({"name": "   "}),
        json!({"name": "x".repeat(256)}),
        json!({"name": "[test] Long phone", "phone": "1".repeat(51)}),
        json!({"name": "[test] Long address", "address": "a".repeat(1001)}),
    ] {
        assert_eq!(
            create(&service, &owner(OTHER), body).await.status(),
            StatusCode::BAD_REQUEST
        );
    }
    let id = created(
        create(
            &service,
            &owner(OTHER),
            json!({"name": "ب".repeat(255), "phone": "9".repeat(50)}),
        )
        .await,
    )
    .await;
    for body in [
        json!({"name": ""}),
        json!({"name": "x".repeat(256)}),
        json!({"name": "[test] Ok", "phone": "1".repeat(51)}),
    ] {
        assert_eq!(
            update(&service, &owner(OTHER), id, body).await.status(),
            StatusCode::BAD_REQUEST
        );
    }
    assert_eq!(
        locations(list(&service, &owner(OTHER)).await).await[0].name,
        "ب".repeat(255)
    );
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn only_business_wide_pos_managers_change_locations() {
    let service = service().await;
    let mine = created(create(&service, &owner(OTHER), json!({"name": "[test] Mine"})).await).await;
    let theirs =
        created(create(&service, &owner(OTHER), json!({"name": "[test] Theirs"})).await).await;

    let scoped = pos_manager(OTHER, 6, &[mine]);
    assert_eq!(
        create(&service, &scoped, json!({"name": "[test] Scoped"}))
            .await
            .status(),
        StatusCode::FORBIDDEN
    );
    for id in [mine, theirs] {
        assert_eq!(
            update(
                &service,
                &scoped,
                id,
                json!({"name": "[test] Renamed", "is_active": false})
            )
            .await
            .status(),
            StatusCode::FORBIDDEN
        );
    }
    assert_eq!(locations(list(&service, &scoped).await).await.len(), 2);

    let wide = pos_manager(OTHER, 7, &[]);
    created(create(&service, &wide, json!({"name": "[test] Wide"})).await).await;
    assert_eq!(
        update(
            &service,
            &wide,
            theirs,
            json!({"name": "[test] Theirs", "is_active": false})
        )
        .await
        .status(),
        StatusCode::OK
    );
    let names: Vec<_> = locations(list(&service, &owner(OTHER)).await)
        .await
        .into_iter()
        .map(|location| (location.name, location.is_active))
        .collect();
    assert_eq!(
        names,
        [
            ("[test] Mine".to_string(), true),
            ("[test] Theirs".to_string(), false),
            ("[test] Wide".to_string(), true),
        ]
    );
}
