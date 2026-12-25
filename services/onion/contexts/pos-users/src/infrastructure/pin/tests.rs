use super::*;

#[tokio::test]
#[ignore = "requires the isolated settlement MySQL container"]
async fn pin_lifecycle_is_scoped_and_serializes_concurrent_attempts() -> sqlx::Result<()> {
    let pool = sqlx::MySqlPool::connect("mysql://root:fixture@127.0.0.1:33306/settlement").await?;
    sqlx::raw_sql("CREATE TABLE businesses(id BIGINT PRIMARY KEY,owner_id BIGINT,is_active BOOLEAN);
        INSERT INTO businesses VALUES(1,2,TRUE);
        CREATE TABLE authorization_business_members(business_id BIGINT,user_id BIGINT,status VARCHAR(16),authorization_version BIGINT);
        INSERT INTO authorization_business_members VALUES(1,7,'active',19);
        CREATE TABLE pos_member_locations(business_id BIGINT,user_id BIGINT,location_id BIGINT,can_manage_pos_users BOOLEAN,PRIMARY KEY(business_id,user_id,location_id));
        INSERT INTO pos_member_locations VALUES(1,7,3,TRUE);
        CREATE TABLE pos_users(id BIGINT PRIMARY KEY AUTO_INCREMENT,owner_id BIGINT,business_id BIGINT,user_id BIGINT,location_id BIGINT,
            name TEXT,pin_hash VARCHAR(255),role ENUM('manager','cashier'),hourly_rate DECIMAL(10,2),is_active BOOLEAN DEFAULT TRUE,
            max_discount_pct DECIMAL(5,2),can_void BOOLEAN,can_refund BOOLEAN,can_open_drawer BOOLEAN,can_apply_discount BOOLEAN,created_by BIGINT,UNIQUE(user_id,location_id));
        CREATE TABLE pos_user_pin_attempts(business_id BIGINT,location_id BIGINT,user_id BIGINT,failures INT,last_failure_at BIGINT,PRIMARY KEY(business_id,location_id,user_id));
        CREATE TABLE pos_audit_log(id BIGINT PRIMARY KEY AUTO_INCREMENT,business_id BIGINT,branch_id BIGINT,terminal_id BIGINT,employee_id BIGINT,
            pos_user_id BIGINT,recorded_by_user_id BIGINT,action VARCHAR(100),entity_type VARCHAR(50),entity_id BIGINT,details JSON,after_state JSON,
            history_key VARCHAR(191),UNIQUE(business_id,history_key));")
        .execute(&pool).await?;
    let users = Users(pool.clone());
    let key = Operator {
        business: 1,
        location: 3,
        user: 7,
    };
    let hash = onion_pos_manager::domain::hash_pin("123456").unwrap();
    let till = Till {
        account: 9,
        terminal: None,
    };
    let create = || users.write_pin(key, Some(("Employee".into(), hash.clone())), till);
    let (first, second) = tokio::join!(create(), create());
    assert!(matches!(
        (first, second),
        (Ok(()), Err(Failure::AlreadySet)) | (Err(Failure::AlreadySet), Ok(()))
    ));
    assert!(matches!(
        users
            .write_pin(Operator { business: 2, ..key }, None, till)
            .await,
        Err(Failure::NotAssigned)
    ));
    let (result, assigned) = users.verify(key, "123456".into()).await.ok().unwrap();
    assert!(assigned);
    assert_eq!(
        (
            result.authorization_version,
            result.can_void,
            result.max_discount_pct
        ),
        (19, true, 100.0)
    );
    let wrong = || users.verify(key, "999999".into());
    let (a, b) = tokio::join!(wrong(), wrong());
    assert!(matches!(a, Err(Failure::WrongPin)) && matches!(b, Err(Failure::WrongPin)));
    assert_eq!(
        sqlx::query_scalar::<_, i32>("SELECT failures FROM pos_user_pin_attempts WHERE business_id=1 AND location_id=3 AND user_id=7")
            .fetch_one(&pool).await?,
        2
    );
    sqlx::query("UPDATE pos_user_pin_attempts SET failures=5,last_failure_at=UNIX_TIMESTAMP()")
        .execute(&pool)
        .await?;
    assert!(matches!(
        users.verify(key, "123456".into()).await,
        Err(Failure::Locked(Lockout { failures: 5, .. }))
    ));
    assert!(users.write_pin(key, None, till).await.is_ok());
    assert_eq!(
        sqlx::query_as::<_, (String, i64, i64)>(
            "SELECT action,employee_id,recorded_by_user_id FROM pos_audit_log"
        )
        .fetch_all(&pool)
        .await?,
        [("people.pin_reset".to_string(), 9, 9)]
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM pos_user_pin_attempts")
            .fetch_one(&pool)
            .await?,
        0
    );
    assert!(matches!(
        users.verify(key, "123456".into()).await,
        Err(Failure::WrongPin)
    ));
    sqlx::query("DROP TABLE pos_user_pin_attempts")
        .execute(&pool)
        .await?;
    assert!(matches!(
        users.verify(key, "123456".into()).await,
        Err(Failure::Credentials)
    ));
    Ok(())
}
