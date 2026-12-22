use super::*;
use crate::infrastructure::SqlxReasonRepository;
use axum::body::{to_bytes, Body};
use onion_platform::{authorization::EffectiveAccess, tenant::TenantResolver};
use serde_json::{json, Value};
use sqlx::MySqlPool;

struct TestTenant;

#[async_trait::async_trait]
impl TenantResolver for TestTenant {
    async fn resolve_business_id(&self, business: i64, _: i64) -> Result<i64, String> {
        Ok(business)
    }
}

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

async fn save(service: &Arc<ReasonsService>, user: &AuthUser, kind: &str, body: Value) -> Response {
    save_reason_list(
        State(service.clone()),
        Extension(user.clone()),
        Path(kind.into()),
        Request::new(Body::from(json!({"kind": kind, "body": body}).to_string())),
    )
    .await
}

async fn list(response: Response) -> ReasonList {
    assert_eq!(response.status(), StatusCode::OK);
    let bytes = to_bytes(response.into_body(), MAX_REQUEST_BODY_BYTES)
        .await
        .unwrap();
    *serde_json::from_slice::<GetReasonListResponse>(&bytes)
        .unwrap()
        .list
        .unwrap()
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with pos_reason_lists and pos_reason_list_items"]
async fn register_lists_preserve_versions_access_and_business_boundaries() {
    let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    let service = Arc::new(ReasonsService::new(
        Arc::new(SqlxReasonRepository::new(pool)),
        Arc::new(TestTenant),
    ));
    let business = chrono::Utc::now().timestamp_micros();
    let owner = caller(
        business,
        1,
        EffectiveAccess {
            is_owner: true,
            ..Default::default()
        },
    );
    let admin = caller(
        business,
        2,
        EffectiveAccess {
            is_admin: true,
            ..Default::default()
        },
    );
    let editor = caller(
        business,
        3,
        EffectiveAccess {
            dash_permissions: vec![MANAGER_PERMISSION.into()],
            ..Default::default()
        },
    );
    let member = caller(business, 4, EffectiveAccess::default());
    let other = caller(business + 1, 5, EffectiveAccess::default());
    for (kind, code, manager) in [
        ("cash", "small_purchase", &owner),
        ("discount", "promotion", &editor),
        ("refund", "customer_complaint", &admin),
        ("void", "customer_left", &owner),
        ("waste", "damaged", &owner),
        ("staff_meal", "shift_meal", &admin),
        ("correction", "duplicate_entry", &editor),
    ] {
        let read = |user: &AuthUser| {
            get_reason_list(
                State(service.clone()),
                Extension(user.clone()),
                Path(kind.into()),
            )
        };
        let defaults = list(read(&member).await).await;
        assert!(defaults.reasons.iter().any(|reason| reason.code == code));
        let edit = json!({
            "base_version": 0,
            "reasons": [{"label": "  اختبار  "}, {"code": code}]
        });
        assert_eq!(
            save(&service, &member, kind, edit.clone()).await.status(),
            StatusCode::FORBIDDEN
        );
        let saved = list(save(&service, manager, kind, edit.clone()).await).await;
        assert_eq!(saved.version, 1);
        assert_eq!(saved.reasons.len(), 2);
        assert_eq!(saved.reasons[0].label, "اختبار");
        assert_eq!(saved.reasons[1].code, code);
        assert!(saved.built_in.iter().any(|reason| reason == code));
        assert_eq!(list(read(&member).await).await, saved);
        assert_eq!(list(read(&other).await).await, defaults);
        assert_eq!(
            save(&service, manager, kind, edit).await.status(),
            StatusCode::CONFLICT
        );

        let clear = json!({"base_version": saved.version, "reasons": []});
        let cleared = list(save(&service, manager, kind, clear).await).await;
        assert_eq!(cleared.version, 2);
        assert!(cleared.reasons.is_empty());
        assert_eq!(list(read(&member).await).await, cleared);
    }
}

#[test]
fn a_reason_from_another_list_cannot_replace_a_waste_reason() {
    let reasons = vec![DomainReason {
        code: "shift_meal".into(),
        label: String::new(),
    }];
    assert_eq!(
        domain::normalize("waste", &reasons),
        Err(ReasonError::UnknownCode)
    );
}

#[test]
fn editors_can_keep_built_ins_alongside_custom_reasons() {
    for kind in ["waste", "staff_meal", "correction"] {
        let mut reasons = domain::defaults(kind).reasons;
        reasons.insert(
            0,
            DomainReason {
                code: String::new(),
                label: "  اختبار  ".into(),
            },
        );
        let normalized = domain::normalize(kind, &reasons).unwrap();
        assert_eq!(normalized[0].label, "اختبار");
        assert_eq!(normalized[1..], reasons[1..]);
    }
}
