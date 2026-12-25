use super::*;
use crate::{application::Notices, domain::deals::Moved, infrastructure::SqlSales};
use axum::body::Body;
use onion_platform::authorization::{EffectiveAccess, EffectiveAppAccess, APP_CRM};
use onion_platform::{backplane::Backplane, tenant::TenantResolver};
use serde_json::{json, Value};

/// Knows no names and sends nothing, but remembers which follow-ups it heard about.
struct Quiet {
    db: sqlx::MySqlPool,
    told: std::sync::Mutex<Vec<(i64, i64, i64)>>,
}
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
    async fn follow_up_created(&self, business: i64, actor: i64, id: i64) -> Sent {
        // Another connection sees it with its Work task only once it is saved.
        let saved = sqlx::query(
            "SELECT c.id FROM crm_tasks c JOIN flow_tasks t ON t.id=c.flow_task_id WHERE c.id=?",
        );
        saved.bind(id).fetch_one(&self.db).await.unwrap();
        let first = {
            let mut told = self.told.lock().unwrap();
            told.push((business, actor, id));
            told.len() == 1
        };
        if !first {
            std::future::pending::<()>().await;
        }
        Err("nobody listens".into())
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

fn request(body: Value) -> Request {
    Request::builder()
        .method("POST")
        .uri("/")
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .unwrap()
}

async fn send(s: &Arc<Sales>, u: &AuthUser, body: Value) -> StatusCode {
    log(State(s.clone()), Extension(u.clone()), request(body))
        .await
        .unwrap_or_else(|refused| refused)
        .status()
}

/// Two businesses of user 1, each without leads and follow-ups.
async fn sales(businesses: [i64; 2]) -> (sqlx::MySqlPool, Arc<Quiet>, Arc<Sales>) {
    let url = std::env::var("ONION_TEST_DATABASE_URL").expect("ONION_TEST_DATABASE_URL");
    let db = sqlx::MySqlPool::connect(&url).await.unwrap();
    for b in businesses {
        for table in [
            "crm_tasks",
            "crm_touchpoints",
            "crm_leads",
            "flow_tasks",
            "flow_statuses",
            "flow_projects",
        ] {
            let clean = format!("DELETE FROM {table} WHERE business_id={b}");
            sqlx::raw_sql(sqlx::AssertSqlSafe(clean.as_str()))
                .execute(&db)
                .await
                .unwrap();
        }
        let open = format!("DELETE FROM businesses WHERE id={b}; INSERT INTO businesses(id,name,owner_id) VALUES({b},'Calls {b}',1)");
        sqlx::raw_sql(sqlx::AssertSqlSafe(open.as_str()))
            .execute(&db)
            .await
            .unwrap();
    }
    let quiet = Arc::new(Quiet {
        db: db.clone(),
        told: Default::default(),
    });
    let sales = Arc::new(Sales {
        backplane: Arc::new(Backplane::from_env().unwrap()),
        repo: Arc::new(SqlSales(db.clone())),
        tenant: quiet.clone(),
        notices: quiet.clone(),
    });
    (db, quiet, sales)
}

#[tokio::test]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn only_a_new_follow_up_is_announced_and_only_once_it_is_saved() {
    let (db, quiet, s) = sales([8928, 8929]).await;
    sqlx::raw_sql("INSERT INTO crm_leads(id,business_id,owner_id,first_name,status) VALUES(892801,8928,1,'Ada','new'),(892901,8929,1,'Bo','new')")
        .execute(&db)
        .await
        .unwrap();
    let last = || {
        sqlx::query_scalar::<_, i64>("SELECT MAX(id) FROM crm_tasks WHERE business_id=8928")
            .fetch_one(&db)
    };
    let owner = person(8928, None);
    let at = || (State(s.clone()), Extension(owner.clone()));
    let new = |lead: &str| json!({"task": {"lead_id": lead, "title": "Call Ada", "due_date": "2030-01-10"}});
    let mut expected = vec![];

    // Nobody listens, and it is saved all the same.
    let (state, user) = at();
    assert!(create(state, user, request(new("892801"))).await.is_ok());
    let first = last().await.unwrap();
    expected.push((8928, 1, first));
    let mut note = json!({"lead_id": "892801", "type": "note", "notes": "Spoke to Ada"});
    assert_eq!(send(&s, &owner, note.clone()).await, StatusCode::OK);
    // Telling them hangs, and the answer comes all the same.
    note["follow_up"] = json!({"due_date": "2030-02-02"});
    let slow = send(&s, &owner, note.clone());
    let answer = tokio::time::timeout(std::time::Duration::from_secs(20), slow).await;
    assert_eq!(answer.unwrap(), StatusCode::OK);
    expected.push((8928, 1, last().await.unwrap()));
    assert_ne!(expected[0], expected[1]);
    assert_eq!(*quiet.told.lock().unwrap(), expected);

    // Not a refused one, and not a change to an old one.
    let (state, user) = at();
    assert!(create(state, user, request(new("892901"))).await.is_err());
    note["lead_id"] = json!("892901");
    assert_eq!(send(&s, &owner, note).await, StatusCode::NOT_FOUND);
    let path = || Path(first.to_string());
    let (state, user) = at();
    let body = json!({"title": "Call Ada again", "due_date": "2030-01-11"});
    assert!(edit(state, user, path(), request(body)).await.is_ok());
    let (state, user) = at();
    let done = request(json!({"done": true}));
    assert!(complete(state, user, path(), done).await.is_ok());
    let (state, user) = at();
    assert!(delete(state, user, path()).await.is_ok());
    assert_eq!(*quiet.told.lock().unwrap(), expected);
}

#[tokio::test]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn the_call_of_a_task_needs_the_permission_to_edit() {
    let (db, _, s) = sales([8911, 8912]).await;
    sqlx::raw_sql(
        "INSERT INTO crm_leads(id,business_id,owner_id,first_name,status) VALUES(891101,8911,1,'Ada','new');
        INSERT INTO crm_tasks(id,business_id,owner_id,lead_id,title,type,due_date,created_by) VALUES(891102,8911,1,891101,'Call Ada','call','2030-01-10',1);",
    )
    .execute(&db)
    .await
    .unwrap();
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
