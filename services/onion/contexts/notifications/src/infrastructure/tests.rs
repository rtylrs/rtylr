use super::*;
use onion_platform::webpush::Subscription;

#[tokio::test]
#[ignore = "requires isolated MySQL"]
async fn preferences_stay_scoped_and_shared_browsers_change_owner() -> sqlx::Result<()> {
    let pool = MySqlPool::connect("mysql://root:fixture@127.0.0.1:33306/notifications").await?;
    sqlx::raw_sql("CREATE TABLE businesses(id BIGINT,owner_id BIGINT,is_active BOOLEAN);
        INSERT INTO businesses VALUES(1,3,TRUE),(2,4,TRUE);
        CREATE TABLE authorization_business_members(business_id BIGINT,user_id BIGINT,status TEXT);
        INSERT INTO authorization_business_members VALUES(1,5,'active'),(1,6,'revoked');
        CREATE TABLE hub_notification_important_people(business_id BIGINT,user_id BIGINT,person_id BIGINT);
        CREATE TABLE hub_notifications(id BIGINT,business_id BIGINT,user_id BIGINT,app TEXT,subject_type TEXT,subject_id BIGINT,subject_title TEXT,context_label TEXT,title TEXT,snoozed_until TIMESTAMP NULL);
        INSERT INTO hub_notifications VALUES(7,1,5,'flow','task',9,NULL,NULL,'Test',NULL);
        CREATE TABLE hub_notification_mutes(business_id BIGINT,user_id BIGINT,app TEXT,subject_type TEXT,subject_id BIGINT,subject_title TEXT,context_label TEXT,created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP,UNIQUE(business_id,user_id,subject_id));
        CREATE TABLE hub_notification_push_subscriptions(id BIGINT PRIMARY KEY AUTO_INCREMENT,user_id BIGINT,endpoint TEXT,endpoint_hash CHAR(64),p256dh TEXT,auth TEXT,updated_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP,UNIQUE(user_id,endpoint_hash));").execute(&pool).await?;
    let inbox = SqlxInbox(pool.clone());
    sqlx::raw_sql("CREATE TABLE hub_notification_preferences(business_id BIGINT,user_id BIGINT,event_type VARCHAR(100),channel VARCHAR(16),enabled BOOLEAN,PRIMARY KEY(business_id,user_id,event_type,channel));
        CREATE TABLE hub_notification_defaults(business_id BIGINT,event_type VARCHAR(100),channel VARCHAR(16),enabled BOOLEAN,updated_by BIGINT,PRIMARY KEY(business_id,event_type,channel));
        CREATE TABLE hub_notification_settings(business_id BIGINT,user_id BIGINT,email_mode VARCHAR(16),digest_time CHAR(5),timezone VARCHAR(64),quiet_enabled BOOLEAN,quiet_start CHAR(5),quiet_end CHAR(5),quiet_days SMALLINT,paused_until TIMESTAMP NULL,PRIMARY KEY(business_id,user_id));
        CREATE TABLE hub_notification_profiles(user_id BIGINT,language CHAR(2));
        INSERT INTO hub_notification_profiles VALUES(5,'ar');
        CREATE TABLE hub_notification_unsubscribe_tokens(token_hash CHAR(64),business_id BIGINT,user_id BIGINT,event_type VARCHAR(100),created_at TIMESTAMP);
        INSERT INTO hub_notification_unsubscribe_tokens VALUES(SHA2('fixture',256),1,5,'flow.task.assigned',CURRENT_TIMESTAMP);").execute(&pool).await?;
    let recipient = Recipient {
        business: 1,
        user: 5,
    };
    let choice = |enabled| {
        vec![PreferenceChoice {
            event_type: "flow.task.assigned".into(),
            channel: "email".into(),
            enabled,
        }]
    };
    inbox
        .save_settings(recipient, true, choice(true), None)
        .await?;
    let delivery = DeliverySettings {
        timezone: "Asia/Beirut".into(),
        ..defaults()
    };
    inbox
        .save_settings(recipient, false, choice(false), Some(delivery))
        .await?;
    let (own, team, _) = inbox.settings(recipient).await?;
    assert!(!own[0].2 && team[0].2);
    inbox.reset(recipient).await?;
    let (own, team, delivery) = inbox.settings(recipient).await?;
    assert!(own.is_empty() && team[0].2);
    assert_eq!(delivery.timezone, "Asia/Beirut");
    let now = Utc::now().naive_utc();
    let (target, event, language) = inbox
        .link("fixture", now - chrono::TimeDelta::days(90))
        .await?
        .unwrap();
    assert_eq!(
        (
            target.business,
            target.user,
            event.as_str(),
            language.as_str()
        ),
        (1, 5, "flow.task.assigned", "ar")
    );
    assert!(inbox
        .link("fixture", now + chrono::TimeDelta::days(1))
        .await?
        .is_none());
    sqlx::raw_sql("CREATE TABLE users(id BIGINT,business_id BIGINT,full_name TEXT,email TEXT);
        INSERT INTO users VALUES(3,1,'Actor','actor@example.invalid'),(4,2,'Foreign','other@example.invalid');
        ALTER TABLE hub_notifications ADD created_at TIMESTAMP(6) NULL,ADD body TEXT,ADD type TEXT,ADD actor_id BIGINT,ADD link TEXT,ADD event_type TEXT,
        ADD is_read BOOLEAN DEFAULT FALSE,ADD needs_action BOOLEAN DEFAULT TRUE,ADD show_in_app BOOLEAN DEFAULT TRUE,ADD context_color TEXT,ADD resolved_at DATETIME;
        INSERT INTO hub_notifications(id,business_id,user_id,app,subject_title,event_type,actor_id,created_at) VALUES
        (8,1,5,'flow','A','task.mentioned',3,'2026-01-01 00:00:00.123400'),(9,1,5,'flow','B','task.keyword',4,'2026-01-01 00:00:00.123400'),
        (10,2,5,'flow','Hidden','task.mentioned',4,'2026-01-02 00:00:00');").execute(&pool).await?;
    let filter = || crate::domain::Filter {
        app: "flow".into(),
        kind: "mentioned".into(),
        unread: true,
        done: false,
        needs_you: true,
        limit: 1,
    };
    let account = Recipient {
        business: 1,
        user: 5,
    };
    let page = inbox.list(account, filter(), None).await?;
    assert_eq!(page.needs_you_count, 2);
    assert_eq!(page.notifications[0].body, "B");
    assert!(page.notifications[0].actor_name.is_empty());
    let next = onion_platform::cursor::decode(&page.next_cursor).unwrap();
    let page = inbox.list(account, filter(), next).await?;
    assert_eq!(page.needs_you_count, 2);
    assert_eq!(page.notifications[0].actor_name, "Actor");
    assert!(page.next_cursor.is_empty());
    use crate::application::push::{PushStore, Update};
    sqlx::raw_sql("ALTER TABLE hub_notifications ADD push_due_at TIMESTAMP NULL, ADD pushed_at TIMESTAMP NULL, ADD breakthrough BOOLEAN DEFAULT FALSE;
        UPDATE hub_notifications SET push_due_at=CURRENT_TIMESTAMP WHERE id IN (8,9,10);").execute(&pool).await?;
    let at = Utc::now() + chrono::TimeDelta::seconds(1);
    let due = inbox.due(at).await?;
    assert_eq!(due.len(), 3);
    let rows = due.iter().collect::<Vec<_>>();
    assert_eq!(inbox.update(account, &rows, Update::Claim(at)).await?, 2);
    assert_eq!(inbox.update(account, &rows, Update::Claim(at)).await?, 0);
    assert_eq!(inbox.due(at).await?[0].business, 2);
    inbox.update(account, &rows, Update::Release).await?;
    inbox.update(account, &rows[..1], Update::Drop).await?;
    inbox
        .update(
            account,
            &rows[1..],
            Update::Defer(at + chrono::TimeDelta::hours(1)),
        )
        .await?;
    assert_eq!(inbox.due(at).await?.len(), 1);
    assert_eq!(inbox.due(at + chrono::TimeDelta::hours(2)).await?.len(), 2);
    let r = Recipient {
        business: 1,
        user: 5,
    };
    assert_eq!(inbox.people(r, Some(vec![3])).await?, Some(vec![3]));
    for other in [4, 6] {
        assert_eq!(inbox.people(r, Some(vec![other])).await?, None);
    }
    assert_eq!(inbox.people(r, None).await?, Some(vec![3]));
    assert!(!inbox.mute(Recipient { business: 2, ..r }, 7).await?);
    assert!(!inbox.mute(Recipient { user: 3, ..r }, 7).await?);
    for _ in 0..2 {
        assert!(inbox.mute(r, 7).await?)
    }
    assert_eq!(inbox.mutes(r).await?.mutes.len(), 1);
    let devices = SqlxProfiles(pool.clone());
    let sub = |id| Subscription {
        endpoint: format!("https://example.invalid/{id}"),
        p256dh: "test".into(),
        auth: "test".into(),
    };
    for i in 0..11 {
        devices.subscribe(5, sub(i)).await?
    }
    devices.subscribe(3, sub(10)).await?;
    devices.unsubscribe(5, &sub(10).endpoint).await?;
    let owners:Vec<(i64,i64)>=sqlx::query_as("SELECT user_id,COUNT(*) FROM hub_notification_push_subscriptions GROUP BY user_id ORDER BY user_id").fetch_all(&pool).await?;
    assert_eq!(owners, [(3, 1), (5, 9)]);
    sqlx::raw_sql("ALTER TABLE businesses ADD name VARCHAR(100) DEFAULT 'Studio';
        INSERT INTO users VALUES(5,1,'Member','member@example.invalid'),(6,1,'Former','former@example.invalid');
        ALTER TABLE hub_notification_settings ADD last_digest_at TIMESTAMP NULL;
        ALTER TABLE hub_notification_unsubscribe_tokens MODIFY created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP;
        ALTER TABLE hub_notifications ADD email_wanted BOOLEAN DEFAULT FALSE,ADD email_due_at TIMESTAMP NULL,ADD emailed_at TIMESTAMP NULL;
        CREATE TABLE email_jobs(priority TINYINT,to_email TEXT,subject TEXT,html MEDIUMTEXT,text_body MEDIUMTEXT,from_email TEXT,reply_to TEXT,dedupe_key VARCHAR(191) UNIQUE,id BIGINT PRIMARY KEY AUTO_INCREMENT);
        INSERT INTO hub_notifications(id,business_id,user_id,app,event_type,subject_title,created_at,email_due_at,email_wanted)
        VALUES (11,1,5,'flow','flow.task.assigned','First',NOW(),NOW(),TRUE),
        (12,1,6,'flow','flow.task.assigned','Revoked',NOW(),NOW(),TRUE),
        (13,1,3,'flow','flow.task.assigned','Digest',NOW(),NOW(),TRUE);
        INSERT INTO hub_notification_settings(business_id,user_id,email_mode,digest_time,timezone,quiet_enabled,quiet_start,quiet_end,quiet_days)
        VALUES (1,3,'digest','00:00','UTC',FALSE,'20:00','08:00',127);").execute(&pool).await?;
    let now = Utc::now() + chrono::TimeDelta::seconds(2);
    crate::application::email::instant(&inbox, now)
        .await
        .unwrap();
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM email_jobs")
        .fetch_one(&pool)
        .await?;
    assert_eq!(count, 1);
    for _ in 0..2 {
        crate::application::email::summaries(&inbox, now)
            .await
            .unwrap();
    }
    let jobs: Vec<(String, String)> =
        sqlx::query_as("SELECT to_email,dedupe_key FROM email_jobs ORDER BY id")
            .fetch_all(&pool)
            .await?;
    assert_eq!(
        jobs,
        [
            ("member@example.invalid".into(), "notif-email:11-11".into()),
            ("actor@example.invalid".into(), "notif-email:13-13".into())
        ]
    );
    let stamp: Option<chrono::NaiveDateTime> = sqlx::query_scalar(
        "SELECT CAST(last_digest_at AS DATETIME) FROM hub_notification_settings WHERE user_id=3",
    )
    .fetch_one(&pool)
    .await?;
    assert!(stamp.is_some());
    sqlx::raw_sql("ALTER TABLE hub_notifications MODIFY id BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,ADD owner_id BIGINT,ADD push_wanted BOOLEAN,ADD dedupe_key VARCHAR(100),ADD UNIQUE(business_id,user_id,dedupe_key)").execute(&pool).await?;
    let event = crate::domain::Event {
        business: 1,
        app: "crm".into(),
        event: "crm.lead.captured".into(),
        title: "New lead to assign".into(),
        subject_type: "crm_lead".into(),
        subject_id: 42,
        dedupe: "capture-42".into(),
        needs_action: true,
        ..Default::default()
    };
    assert!(!inbox.create_event(&event, 6, true).await?);
    assert!(!inbox.create_event(&event, 4, true).await?);
    assert!(inbox.create_event(&event, 5, true).await?);
    assert!(!inbox.create_event(&event, 5, true).await?);
    let route=sqlx::query_as::<_,(i64,bool,bool,bool)>("SELECT owner_id,show_in_app,email_wanted,push_wanted FROM hub_notifications WHERE dedupe_key='capture-42'").fetch_one(&pool).await?;
    assert_eq!(route, (3, true, true, false));
    let mut resolution = crate::domain::Resolution {
        business: 1,
        app: "crm",
        subject_type: "crm_lead",
        id: 42,
        user: Some(5),
        event: Some("crm.lead.assigned"),
    };
    assert!(inbox.resolve(&resolution).await?.is_empty());
    resolution.event = None;
    assert_eq!(inbox.resolve(&resolution).await?, [5]);
    assert!(inbox.resolve(&resolution).await?.is_empty());
    Ok(())
}

#[tokio::test]
#[ignore = "requires INBOX_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn inbox_pages_include_undated_notifications_for_only_the_recipient() -> sqlx::Result<()> {
    let pool = sqlx::mysql::MySqlPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("INBOX_TEST_DATABASE_URL").expect("set INBOX_TEST_DATABASE_URL"))
        .await?;
    sqlx::raw_sql(
        "CREATE TEMPORARY TABLE inbox_fixture LIKE hub_notifications;
         INSERT INTO inbox_fixture
             (id, owner_id, business_id, user_id, title, app, subject_type, context_color, created_at)
         VALUES
             (1,1,1,1,'First','flow','task','blue','2020-01-02 12:00:00'),
             (2,1,1,1,'Older','flow','task','blue',NULL),
             (3,1,1,1,'Undated','flow','task','blue',NULL),
             (4,2,2,1,'Other business','flow','task','blue',NULL),
             (5,1,1,2,'Other user','flow','task','blue',NULL);
         ALTER TABLE inbox_fixture RENAME TO hub_notifications;",
    )
    .execute(&pool)
    .await?;
    let inbox = SqlxInbox(pool);
    let filter = |limit| crate::domain::Filter {
        app: String::new(),
        kind: String::new(),
        unread: false,
        done: false,
        needs_you: false,
        limit,
    };
    let owner = Recipient {
        business: 1,
        user: 1,
    };
    let page = inbox.list(owner, filter(100), None).await?;
    assert_eq!(page.notifications.len(), 3);
    let first = &page.notifications[0];
    assert_eq!(first.created_at, "2020-01-02T12:00:00Z");
    assert_eq!(first.subject_type, "task");
    assert_eq!(first.context_color, "blue");
    assert!(page.notifications[1].created_at.is_empty());

    let mut cursor = None;
    for id in [1, 3, 2] {
        let page = inbox.list(owner, filter(1), cursor).await?;
        assert_eq!(page.notifications.len(), 1);
        assert_eq!(page.notifications[0].id, id);
        cursor = onion_platform::cursor::decode(&page.next_cursor).unwrap();
        assert_eq!(cursor.is_some(), id != 2);
    }
    for (business, user, expected) in [(2, 1, vec![4]), (1, 2, vec![5]), (2, 2, vec![])] {
        let page = inbox
            .list(Recipient { business, user }, filter(100), None)
            .await?;
        assert_eq!(
            page.notifications.iter().map(|n| n.id).collect::<Vec<_>>(),
            expected
        );
    }
    Ok(())
}
