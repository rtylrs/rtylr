use super::*;
use crate::{application::Notices, domain::deals::Moved, infrastructure::SqlSales};
use axum::body::Body;
use onion_platform::authorization::{EffectiveAccess, EffectiveAppAccess, APP_CRM};
use onion_platform::{backplane::Backplane, tenant::TenantResolver};
use serde_json::{json, Value};

struct Quiet;
#[async_trait::async_trait]
impl TenantResolver for Quiet {
    async fn resolve_business_id(&self, business: i64, _: i64) -> Result<i64, String> {
        Ok(business)
    }
}
type Sent = Result<(), String>;
#[async_trait::async_trait]
impl Notices for Quiet {
    async fn imported(&self, _: i64, _: i64, _: i64, _: i64, _: &str, _: i64) -> Sent {
        Ok(())
    }
    async fn moved(&self, _: i64, _: i64, _: i64, _: &Moved) -> Sent {
        Ok(())
    }
    async fn resolve(&self, _: i64, _: i64, _: Option<i64>, _: bool) -> Sent {
        Ok(())
    }
    async fn assigned(&self, _: i64, _: i64, _: i64, _: i64, _: String, _: Option<String>) -> Sent {
        Ok(())
    }
    async fn leads_assigned(&self, _: i64, _: i64, _: i64, _: Vec<(i64, String)>) -> Sent {
        Ok(())
    }
    async fn resolve_leads(&self, _: i64, _: &[(i64, Option<i64>)]) -> Sent {
        Ok(())
    }
    async fn captured(&self, _: i64, _: i64, _: String, _: String) -> Sent {
        Ok(())
    }
}

/// The owner of a business, or somebody with these CRM permissions there.
fn person(business: i64, permissions: Option<&[&str]>) -> AuthUser {
    let granted = permissions.unwrap_or_default();
    AuthUser {
        user_id: 1,
        business_id: business,
        effective_access: Some(EffectiveAccess {
            business_id: business,
            is_owner: permissions.is_none(),
            apps: vec![EffectiveAppAccess {
                app_id: APP_CRM.into(),
                licensed: true,
                has_access: true,
                permissions: granted.iter().map(|p| p.to_string()).collect(),
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    }
}

async fn send(s: &Arc<Sales>, u: &AuthUser, body: Value) -> StatusCode {
    let request = Request::builder()
        .method("POST")
        .uri("/")
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .unwrap();
    log(State(s.clone()), Extension(u.clone()), request)
        .await
        .unwrap_or_else(|refused| refused)
        .status()
}

#[tokio::test]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn the_call_of_a_task_needs_the_permission_to_edit() {
    let url = std::env::var("ONION_TEST_DATABASE_URL").expect("ONION_TEST_DATABASE_URL");
    let db = sqlx::MySqlPool::connect(&url).await.unwrap();
    sqlx::raw_sql(
        "DELETE FROM crm_tasks WHERE business_id IN (8911,8912);
        DELETE FROM crm_touchpoints WHERE business_id IN (8911,8912);
        DELETE FROM crm_leads WHERE business_id IN (8911,8912);
        INSERT INTO crm_leads(id,business_id,owner_id,first_name,status) VALUES(891101,8911,1,'Ada','new');
        INSERT INTO crm_tasks(id,business_id,owner_id,lead_id,title,type,due_date,created_by) VALUES(891102,8911,1,891101,'Call Ada','call','2030-01-10',1);",
    )
    .execute(&db)
    .await
    .unwrap();
    let s = Arc::new(Sales {
        backplane: Arc::new(Backplane::from_env().unwrap()),
        repo: Arc::new(SqlSales(db.clone())),
        tenant: Arc::new(Quiet),
        notices: Arc::new(Quiet),
    });
    let call = json!({"lead_id": "891101", "type": "call", "outcome": "connected"});
    let with = |key: &str, value: Value| {
        let mut body = call.clone();
        body["task_id"] = json!("891102");
        body[key] = value;
        body
    };
    let finish = with("notes", json!("Rang"));
    let follow_up = with("follow_up", json!({"due_date": "2030-02-02"}));
    let logged = || {
        sqlx::query_as::<_, (i64, i64)>(
            "SELECT COUNT(*),COUNT(task_id) FROM crm_touchpoints WHERE business_id=8911",
        )
        .fetch_one(&db)
    };
    let (yes, no) = (StatusCode::OK, StatusCode::FORBIDDEN);
    let (view, create, edit) = (
        "crm:customers:view",
        "crm:customers:create",
        "crm:customers:edit",
    );
    for (permissions, plain, finishes, schedules) in [
        (Some(&[view][..]), no, no, no),
        (Some(&[view, create][..]), yes, no, no),
        (Some(&[view, edit][..]), no, yes, no),
        (Some(&[view, create, edit][..]), yes, yes, yes),
        (None, yes, yes, yes),
    ] {
        let who = person(8911, permissions);
        for (body, expected) in [(&call, plain), (&finish, finishes), (&follow_up, schedules)] {
            assert_eq!(
                send(&s, &who, body.clone()).await,
                expected,
                "{permissions:?} {body}"
            );
        }
    }
    // Three plain calls, and one for the task however often it was saved.
    assert_eq!(logged().await.unwrap(), (4, 1));

    // Not from another business, and only as a call.
    let stranger = person(8912, None);
    assert_eq!(send(&s, &stranger, finish).await, StatusCode::NOT_FOUND);
    let email = with("type", json!("email"));
    assert_eq!(
        send(&s, &person(8911, None), email).await,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(logged().await.unwrap(), (4, 1));
}
