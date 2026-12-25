use super::*;
use crate::IdentityAdapter;
use axum::middleware::from_fn_with_state;
use onion_pos_locations::application::LocationsService;
use onion_pos_locations::infrastructure::SqlxLocationRepository;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const LOCATIONS: &str = "/pos/location/v1/locations";

async fn send(
    address: SocketAddr,
    session: &str,
    method: &str,
    path: &str,
    body: &str,
) -> (u16, serde_json::Value) {
    let request = format!(
        "{method} {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\
         Authorization: Bearer {session}\r\nContent-Type: application/json\r\n\
         Content-Length: {}\r\n\r\n{body}",
        body.len()
    );
    let mut stream = tokio::net::TcpStream::connect(address).await.unwrap();
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).await.unwrap();
    let status = response[9..12].parse().unwrap();
    let body = response.split_once("\r\n\r\n").unwrap().1;
    (status, serde_json::from_str(body).unwrap_or_default())
}

/// Settings > Business > Locations works for a business that never set POS up.
#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn owners_manage_locations_without_the_pos_app() {
    let (pool, identity) = business_fixture(MySqlPoolOptions::new()).await;
    sqlx::raw_sql(
        "UPDATE businesses SET owner_id=23 WHERE id=2;
         INSERT INTO users (id,email,password_hash,business_id) VALUES (23,'second@example.invalid','',2);
         INSERT INTO user_provisioning_states (user_id,business_id,mode,state,email_verified)
           VALUES (23,2,'direct_credentials','active',TRUE);
         INSERT INTO subscriptions (business_id,plan_id,status)
           SELECT 1,id,'active' FROM plans WHERE slug='hr_solo';",
    )
    .execute(&pool)
    .await
    .unwrap();
    let identity = Arc::new(identity);
    let mut owner_user = AuthUser {
        user_id: 7,
        business_id: 1,
        ..Default::default()
    };
    assert!(bind_business_access(
        &mut owner_user,
        identity.effective_access(1, 7).await.unwrap()
    ));
    assert!(!owner_user.has_app_access(APP_POS), "the plan has no POS");

    let owner = identity.generate_token(7).await.unwrap();
    let admin = identity.generate_token(8).await.unwrap();
    let member = identity.generate_token(10).await.unwrap();
    let other = identity.generate_token(23).await.unwrap();
    let service = LocationsService::new(
        Arc::new(SqlxLocationRepository::new(pool.clone())),
        Arc::new(IdentityAdapter(identity.clone())),
    );
    let app = onion_pos_locations::api::router(Arc::new(service))
        .layer(from_fn_with_state(identity, auth_middleware));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

    let (status, created) = send(
        address,
        &owner,
        "POST",
        LOCATIONS,
        r#"{"name":"[test] Downtown","address":"Hamra St","phone":""}"#,
    )
    .await;
    assert_eq!(status, 200, "{created}");
    let id = created["location_id"].as_str().unwrap().to_string();

    // The HR-only plan allows one location.
    let (status, _) = send(
        address,
        &admin,
        "POST",
        LOCATIONS,
        r#"{"name":"[test] Harbour"}"#,
    )
    .await;
    assert_eq!(status, 402);

    let (status, listed) = send(address, &member, "GET", LOCATIONS, "").await;
    assert_eq!(status, 200);
    assert_eq!(listed["locations"][0]["name"], "[test] Downtown");
    let (status, _) = send(
        address,
        &member,
        "POST",
        LOCATIONS,
        r#"{"name":"[test] Kiosk"}"#,
    )
    .await;
    assert_eq!(status, 403);

    let one = format!("{LOCATIONS}/{id}");
    let rename =
        r#"{"name":"[test] Downtown Hamra","address":"Hamra St","phone":"","is_active":false}"#;
    assert_eq!(send(address, &member, "PUT", &one, rename).await.0, 403);
    assert_eq!(send(address, &other, "PUT", &one, rename).await.0, 404);
    assert_eq!(send(address, &admin, "PUT", &one, rename).await.0, 200);
    let (_, listed) = send(address, &owner, "GET", LOCATIONS, "").await;
    assert_eq!(listed["locations"][0]["name"], "[test] Downtown Hamra");
    // The contract leaves false out of the answer, as it does every zero value.
    assert_eq!(listed["locations"][0].get("is_active"), None, "{listed}");
    let (status, listed) = send(address, &other, "GET", LOCATIONS, "").await;
    assert_eq!(status, 200);
    assert!(
        listed["locations"].as_array().is_none_or(Vec::is_empty),
        "{listed}"
    );

    server.abort();
    drop_scratch(&pool).await;
}
