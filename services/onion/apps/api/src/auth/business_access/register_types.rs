use super::*;
use crate::{IdentityAdapter, RegisterSettingsAccess};
use axum::middleware::{from_fn, from_fn_with_state};
use onion_platform::posoperator;
use onion_pos_orders::application::{resume::Gate, Orders};
use onion_pos_settings::{application::PosSettingsService, infrastructure::SqlxSettingsRepository};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const DASH: &str = "/hub/business/v1/register-types";
const TERMS: &str = "/hub/business/v1/tab-terms";
const REVIEWERS: &str = "/hub/business/v1/register-reviewers";
const LIMITS: &str = "/hub/business/v1/register-flag-limits";
const TILL: &str = "/pos/settings/v1/register-types?location_id=3";

async fn request(
    address: SocketAddr,
    session: &str,
    path: &str,
    operator: Option<&str>,
    write: bool,
    expected: u16,
) {
    check(
        address,
        session,
        path,
        operator,
        write,
        expected,
        r#"{"enabled_types":["drop"]}"#,
    )
    .await;
}

async fn check(
    address: SocketAddr,
    session: &str,
    path: &str,
    operator: Option<&str>,
    write: bool,
    expected: u16,
    selection: &str,
) {
    let header = operator
        .map(|token| format!("{}: {token}\r\n", posoperator::HEADER))
        .unwrap_or_default();
    let (method, body) = if write {
        ("PUT", selection)
    } else {
        ("GET", "")
    };
    let request = format!(
        "{method} {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\
         Authorization: Bearer {session}\r\n{header}Content-Type: application/json\r\n\
         Content-Length: {}\r\n\r\n{body}",
        body.len()
    );
    let mut stream = tokio::net::TcpStream::connect(address).await.unwrap();
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).await.unwrap();
    assert!(
        response.starts_with(&format!("HTTP/1.1 {expected} ")),
        "{method} {path}: {response}"
    );
    if expected == 200 {
        let body = response.split_once("\r\n\r\n").unwrap().1;
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(body).unwrap(),
            serde_json::from_str::<serde_json::Value>(selection).unwrap()
        );
    }
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn dash_roles_and_signed_tills_pass_through_auth() {
    let (pool, identity) = business_fixture(MySqlPoolOptions::new()).await;
    sqlx::raw_sql(
        "UPDATE users SET business_id=1 WHERE id=9;
         UPDATE businesses SET owner_id=23 WHERE id=2;
         INSERT INTO users (id,email,password_hash,business_id) VALUES
           (21,'viewer@example.invalid','',1),(22,'manager@example.invalid','',1),(23,'second@example.invalid','',2);
         INSERT INTO user_provisioning_states (user_id,business_id,mode,state,email_verified)
           SELECT id,business_id,'direct_credentials','active',TRUE FROM users WHERE id IN (21,22,23);
         INSERT INTO authorization_business_members (business_id,user_id,member_type)
           VALUES (1,21,'member'),(1,22,'member');
         INSERT INTO authorization_roles (id,business_id,app_id,role_key,display_name)
           VALUES (21,1,'dash','viewer','Viewer'),(22,1,'dash','manager','Manager');
         INSERT INTO authorization_role_permissions (role_id,permission_key)
           VALUES (12,'pos:register:use'),(21,'hub:business:settings:view'),(22,'hub:business:settings:manage');
         INSERT INTO authorization_role_assignments (business_id,user_id,app_id,role_id)
           VALUES (1,21,'dash',21),(1,22,'dash',22);
         INSERT INTO authorization_role_assignment_scopes (assignment_id,scope_type,scope_id)
           SELECT id,'pos_location','3' FROM authorization_role_assignments WHERE business_id=1 AND app_id='pos';
         INSERT INTO pos_users (id,owner_id,business_id,user_id,location_id,name)
           VALUES (5,7,1,10,3,'Operator');"
    ).execute(&pool).await.unwrap();
    let identity = Arc::new(identity);
    let owner = identity.generate_token(7).await.unwrap();
    let admin = identity.generate_token(8).await.unwrap();
    let other = identity.generate_token(23).await.unwrap();
    let viewer = identity.generate_token(21).await.unwrap();
    let manager = identity.generate_token(22).await.unwrap();
    let device = identity.generate_token(9).await.unwrap();
    let gate = Arc::new(Gate::new(
        "test-only",
        Arc::new(IdentityAdapter(identity.clone())),
    ));
    let operator = gate.issue(1, 3, 10, 5, 9).unwrap().0;
    let foreign = gate.issue(2, 3, 10, 5, 9).unwrap().0;
    let access = RegisterSettingsAccess {
        orders: Orders {
            repository: Arc::new(onion_pos_orders::infrastructure::SqlOrders(pool.clone())),
            backplane: Arc::new(onion_platform::backplane::Backplane::from_env().unwrap()),
        },
        gate,
    };
    let service = PosSettingsService::new(Arc::new(SqlxSettingsRepository::new(pool.clone())));
    let directory = onion_pos_audit::infrastructure::people::Reviewers {
        pool: pool.clone(),
        identity: identity.clone(),
    };
    let app =
        onion_pos_settings::api::router(Arc::new(service), Arc::new(access), Arc::new(directory))
            .layer(from_fn(posoperator::header_middleware))
            .layer(from_fn_with_state(identity, auth_middleware));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

    let today = r#"{"term_days":0}"#;
    let year = r#"{"term_days":365}"#;
    check(address, &owner, TERMS, None, true, 200, year).await;
    check(address, &admin, TERMS, None, false, 200, year).await;
    check(address, &admin, TERMS, None, true, 200, today).await;
    check(
        address,
        &other,
        TERMS,
        None,
        false,
        200,
        r#"{"term_days":30}"#,
    )
    .await;
    check(address, &other, TERMS, None, true, 200, year).await;
    check(address, &manager, TERMS, None, false, 200, today).await;
    check(address, &manager, TERMS, None, true, 200, today).await;
    check(address, &viewer, TERMS, None, false, 200, today).await;
    check(address, &viewer, TERMS, None, true, 403, year).await;
    for write in [false, true] {
        check(address, &device, TERMS, None, write, 403, year).await;
        check(address, &owner, TERMS, Some(&operator), write, 403, year).await;
    }
    check(address, &owner, TERMS, None, false, 200, today).await;
    check(address, &other, TERMS, None, false, 200, year).await;
    let own = r#"{"voids_per_shift":1,"currency":"USD","edits_after_close":false}"#;
    let built_in =
        r#"{"voids_per_shift":3,"short_close":"5.00","currency":"USD","edits_after_close":true}"#;
    check(address, &owner, LIMITS, None, false, 200, built_in).await;
    check(address, &manager, LIMITS, None, true, 200, own).await;
    for reader in [&owner, &admin, &viewer] {
        check(address, reader, LIMITS, None, false, 200, own).await;
    }
    check(address, &other, LIMITS, None, false, 200, built_in).await;
    // 23 owns the other business and 21 can approve nothing here.
    for stranger in ["23", "21"] {
        let ids = format!(r#"{{"reviewer_ids":["{stranger}"]}}"#);
        check(address, &owner, REVIEWERS, None, true, 400, &ids).await;
    }
    for path in [LIMITS, REVIEWERS] {
        check(address, &viewer, path, None, true, 403, own).await;
        for write in [false, true] {
            check(address, &device, path, None, write, 403, own).await;
            check(address, &owner, path, Some(&operator), write, 403, own).await;
        }
    }
    request(address, &manager, DASH, None, true, 200).await;
    request(address, &manager, DASH, None, false, 200).await;
    request(address, &viewer, DASH, None, false, 200).await;
    request(address, &viewer, DASH, None, true, 403).await;
    request(address, &device, DASH, None, false, 403).await;
    request(address, &device, DASH, None, true, 403).await;
    request(address, &device, TILL, Some(&operator), false, 200).await;
    request(address, &device, TILL, Some(&foreign), false, 401).await;
    sqlx::query("UPDATE pos_users SET is_active=FALSE WHERE business_id=1 AND id=5")
        .execute(&pool)
        .await
        .unwrap();
    request(address, &device, TILL, Some(&operator), false, 403).await;
    server.abort();
    drop_scratch(&pool).await;
}
