use super::*;
use crate::infrastructure::{
    settings_tests::{fixture, saved_settings},
    SqlxCurrencyRepository,
};
use axum::body::{to_bytes, Body};
use onion_platform::authorization::{EffectiveAccess, EffectiveAppAccess};
use onion_platform::tenant::TenantResolver;
use serde_json::{json, Value};
use sqlx::mysql::MySqlPoolOptions;

struct Tenant;

#[async_trait::async_trait]
impl TenantResolver for Tenant {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        match (business_id, user_id) {
            (1, 11..=15) | (2, 21) => Ok(business_id),
            _ => Err("no business scope".into()),
        }
    }
}

fn caller(business_id: i64, user_id: i64, permission: Option<&str>) -> AuthUser {
    AuthUser {
        user_id,
        business_id,
        effective_access: Some(EffectiveAccess {
            business_id,
            is_owner: user_id == 11,
            is_admin: user_id == 21,
            dash_permissions: permission.into_iter().map(String::from).collect(),
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn service(pool: sqlx::MySqlPool) -> Arc<CurrencyService> {
    Arc::new(CurrencyService::new(
        Arc::new(SqlxCurrencyRepository::new(pool.clone())),
        Arc::new(Tenant),
        onion_organization_currency::refresher(&pool),
    ))
}

async fn put(service: &Arc<CurrencyService>, user: &AuthUser, body: Value) -> Response {
    let request = Request::new(Body::from(body.to_string()));
    set_currency_settings(State(service.clone()), Extension(user.clone()), request).await
}

async fn get(service: &Arc<CurrencyService>, user: &AuthUser) -> Response {
    get_currency_settings(State(service.clone()), Extension(user.clone())).await
}

async fn percent(response: Response) -> String {
    assert_eq!(response.status(), StatusCode::OK);
    serde_json::from_slice::<dto::CurrencySettings>(
        &to_bytes(response.into_body(), 1024).await.unwrap(),
    )
    .unwrap()
    .register_rate_gap_percent
}

#[tokio::test]
async fn requires_dash_access_and_rejects_bad_input_before_storage() {
    let pool = MySqlPoolOptions::new()
        .connect_lazy("mysql://localhost/unused")
        .unwrap();
    pool.close().await;
    let service = service(pool);
    let mut approver = caller(1, 12, None);
    approver
        .effective_access
        .as_mut()
        .unwrap()
        .apps
        .push(EffectiveAppAccess {
            app_id: POS_APP.into(),
            has_access: true,
            licensed: true,
            permissions: vec![RATE_OVERRIDE_PERMISSION.into()],
            permission_scopes: [(RATE_OVERRIDE_PERMISSION.into(), vec![])].into(),
            ..Default::default()
        });
    let valid = json!({"register_rate_gap_percent":"2"});
    for denied in [
        approver,
        caller(1, 13, None),
        caller(2, 11, Some(MANAGE_PERMISSION)),
    ] {
        assert_eq!(get(&service, &denied).await.status(), StatusCode::FORBIDDEN);
        assert_eq!(
            put(&service, &denied, valid.clone()).await.status(),
            StatusCode::FORBIDDEN
        );
    }
    let viewer = caller(1, 14, Some(VIEW_PERMISSION));
    assert_eq!(
        put(&service, &viewer, valid.clone()).await.status(),
        StatusCode::FORBIDDEN
    );
    let manager = caller(1, 15, Some(MANAGE_PERMISSION));
    for value in ["", "-1", "1.001", "1000", "1.", ".3", "1e2", " 5", "5\n"] {
        let response = put(
            &service,
            &manager,
            json!({"register_rate_gap_percent": value}),
        )
        .await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST, "{value:?}");
    }
    for body in [
        json!({}),
        json!({"register_rate_gap_percent": null}),
        json!({"register_rate_gap_percent": 1}),
    ] {
        assert_eq!(
            put(&service, &manager, body).await.status(),
            StatusCode::BAD_REQUEST
        );
    }
    assert_eq!(
        get(&service, &viewer).await.status(),
        StatusCode::INTERNAL_SERVER_ERROR
    );
    assert_eq!(
        put(&service, &manager, valid).await.status(),
        StatusCode::INTERNAL_SERVER_ERROR
    );
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn saves_exact_percentages_for_only_the_callers_business() {
    let pool = fixture().await;
    let api = service(pool.clone());
    let owner = caller(1, 11, None);
    let admin = caller(2, 21, None);
    let manager = caller(1, 15, Some(MANAGE_PERMISSION));
    let viewer = caller(1, 14, Some(VIEW_PERMISSION));
    assert_eq!(percent(get(&api, &manager).await).await, "5");
    for (user, raw, expected) in [
        (&owner, "0.00", "0"),
        (&admin, "999.99", "999.99"),
        (&manager, "002.50", "2.5"),
        (&manager, "2.5", "2.5"),
    ] {
        let body = json!({"register_rate_gap_percent":raw,"business_id":99,"updated_by":99});
        assert_eq!(percent(put(&api, user, body).await).await, expected);
        assert_eq!(percent(get(&api, user).await).await, expected);
    }
    assert_eq!(percent(get(&api, &viewer).await).await, "2.5");
    assert_eq!(percent(get(&api, &admin).await).await, "999.99");
    assert_eq!(saved_settings(&pool, 1).await, ("2.50".to_owned(), 15));
    assert_eq!(saved_settings(&pool, 2).await, ("999.99".to_owned(), 21));
}
