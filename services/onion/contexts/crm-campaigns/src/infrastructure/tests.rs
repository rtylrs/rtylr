use super::*;

#[tokio::test]
#[ignore = "isolated campaign database"]
async fn consent_claim_and_delivery() -> sqlx::Result<()> {
    let pool = MySqlPool::connect("mysql://root:fixture@127.0.0.1:33306/campaigns").await?;
    sqlx::raw_sql(r#"
    CREATE TABLE crm_customers(id BIGINT PRIMARY KEY,business_id BIGINT,is_active BOOLEAN,first_name TEXT,last_name TEXT,email TEXT,loyalty_points INT,loyalty_tier TEXT,consent JSON);
    INSERT INTO crm_customers VALUES
    (1,7,1,'A & B',NULL,'test@example.invalid',120,NULL,'{"marketing":true,"sms":true}'),
    (2,7,1,NULL,NULL,'no@example.invalid',200,NULL,'{"marketing":"true"}'),
    (3,7,1,NULL,NULL,'unknown@example.invalid',200,NULL,NULL),
    (4,7,0,NULL,NULL,'inactive@example.invalid',200,NULL,'{"marketing":true}'),
    (5,8,1,NULL,NULL,'other@example.invalid',200,NULL,'{"marketing":true}'),
    (6,7,1,NULL,NULL,NULL,200,NULL,'{"marketing":true}');
    CREATE TABLE crm_segments(id BIGINT,business_id BIGINT,rules JSON);
    INSERT INTO crm_segments VALUES(1,7,'{"rules":["points >= 150"]}');
    CREATE TABLE crm_campaigns(id BIGINT PRIMARY KEY,business_id BIGINT,segment_id BIGINT,subject TEXT,content TEXT,status TEXT,channel TEXT,sent_at TIMESTAMP NULL,audience_count INT,sent_count INT);
    INSERT INTO crm_campaigns VALUES(10,7,NULL,'Hello','Hi {{first_name}}','draft','email',NULL,0,0);
    CREATE TABLE crm_campaign_sends(campaign_id BIGINT,business_id BIGINT,customer_id BIGINT,status TEXT,sent_at TIMESTAMP);
    CREATE TABLE email_jobs(id BIGINT PRIMARY KEY AUTO_INCREMENT,priority TINYINT,to_email TEXT,subject TEXT,html TEXT,text_body TEXT,from_email TEXT,reply_to TEXT,dedupe_key VARCHAR(191) UNIQUE);
    "#).execute(&pool).await?;
    let repo = SqlxCampaignRepository::new(pool.clone());
    assert!(matches!(
        repo.audience(8, Some(1)).await,
        Err(DeliveryError::MissingSegment)
    ));
    assert!(repo.audience(7, Some(1)).await.unwrap().members.is_empty());
    let audience = repo.audience(7, None).await.unwrap();
    assert_eq!((audience.total, audience.members.len()), (4, 1));
    let (a, b) = tokio::join!(repo.claim(7, 10), repo.claim(7, 10));
    let draft = match (a, b) {
        (Ok(d), Err(DeliveryError::Conflict)) | (Err(DeliveryError::Conflict), Ok(d)) => d,
        _ => panic!("expected exactly one successful claim"),
    };
    let key = SigningKey::new("fixture");
    let token = key.token(7, 1);
    assert_eq!(key.parse(&token), Some((7, 1)));
    assert_eq!(SigningKey::new("other").parse(&token), None);
    let msg = render(
        &draft,
        &Sender {
            name: "Shop".into(),
            address: "Street".into(),
            reply: String::new(),
        },
        &audience.members[0],
        &token,
    );
    assert!(msg.html.contains("Hi A &amp; B"));
    let messages = [msg];
    repo.enqueue(&messages).await?;
    repo.enqueue(&messages).await?;
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM email_jobs")
            .fetch_one(&pool)
            .await?,
        1
    );
    // One refused message queues none of its batch.
    sqlx::raw_sql("ALTER TABLE email_jobs MODIFY subject VARCHAR(20)")
        .execute(&pool)
        .await?;
    let message = |subject: &str| onion_platform::email::queue::Message {
        to: "x@example.invalid".into(),
        subject: subject.into(),
        dedupe_key: subject.into(),
        ..Default::default()
    };
    assert!(repo
        .enqueue(&[message("short"), message(&"long".repeat(9))])
        .await
        .is_err());
    repo.enqueue(&[message("one"), message("two"), message("one")])
        .await?;
    assert_eq!(
        sqlx::query_scalar::<_, String>("SELECT subject FROM email_jobs WHERE id>1 ORDER BY id")
            .fetch_all(&pool)
            .await?,
        ["one", "two"]
    );
    repo.record(7, 10, 4, &[1]).await?;
    assert_eq!(
        sqlx::query_as::<_, (i32, i32)>("SELECT audience_count,sent_count FROM crm_campaigns")
            .fetch_one(&pool)
            .await?,
        (4, 1)
    );
    repo.unsubscribe(8, 1).await?;
    assert_eq!(repo.audience(7, None).await.unwrap().members.len(), 1);
    repo.unsubscribe(7, 1).await?;
    assert!(repo.audience(7, None).await.unwrap().members.is_empty());
    assert_eq!(
        sqlx::query_scalar::<_, serde_json::Value>("SELECT consent FROM crm_customers WHERE id=1")
            .fetch_one(&pool)
            .await?,
        serde_json::json!({"marketing":false,"sms":true})
    );
    Ok(())
}
