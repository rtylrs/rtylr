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
        CREATE TABLE hub_notification_profiles(user_id BIGINT PRIMARY KEY,language CHAR(2),chosen_at TIMESTAMP NULL);
        INSERT INTO hub_notification_profiles(user_id,language) VALUES(5,'ar');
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
    let routes = inbox.routes(&event, &[6, 4, 5], true).await?;
    assert_eq!(routes.iter().map(|r| r.user).collect::<Vec<_>>(), [5]);
    assert!(inbox.create_event(&event, &routes[0]).await?);
    assert!(!inbox.create_event(&event, &routes[0]).await?);
    sqlx::raw_sql(
        "INSERT INTO authorization_business_members VALUES(1,7,'active'),(1,8,'active'),(1,9,'active');
        INSERT INTO hub_notification_mutes(business_id,user_id,app,subject_type,subject_id) VALUES(1,7,'crm','crm_lead',43),(2,8,'crm','crm_lead',43);
        INSERT INTO hub_notification_defaults VALUES(1,'crm.lead.assigned','push',FALSE,3);
        INSERT INTO hub_notification_preferences VALUES(1,8,'crm.lead.assigned','push',TRUE),(1,9,'crm.lead.assigned','in_app',FALSE),(1,9,'crm.lead.assigned','email',FALSE),(2,5,'crm.lead.assigned','email',FALSE);
        INSERT INTO hub_notification_important_people VALUES(1,8,4),(1,9,4),(2,5,4);",
    )
    .execute(&pool)
    .await?;
    let assigned = crate::domain::Event {
        event: "crm.lead.assigned".into(),
        actor: 4,
        subject_id: 43,
        dedupe: "assigned-43".into(),
        ..event
    };
    let routes: Vec<_> = inbox
        .routes(&assigned, &[3, 5, 6, 7, 8, 9], true)
        .await?
        .into_iter()
        .map(|r| {
            let mode = r.settings.email_mode;
            (r.user, r.visible, r.email, r.push, r.breakthrough, mode)
        })
        .collect();
    assert_eq!(
        routes,
        [
            (3, true, true, false, false, "digest".to_string()),
            (5, true, true, false, false, "instant".to_string()),
            (8, true, true, true, true, "instant".to_string()),
        ]
    );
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

    // Sending or resolving many at once leaves the same rows as one at a time.
    struct SameBusiness;
    #[async_trait::async_trait]
    impl onion_platform::tenant::TenantResolver for SameBusiness {
        async fn resolve_business_id(&self, business: i64, _: i64) -> Result<i64, String> {
            Ok(business)
        }
    }
    let shared = crate::application::Inbox::new(
        std::sync::Arc::new(SqlxInbox(pool.clone())),
        std::sync::Arc::new(SameBusiness),
        std::sync::Arc::new(onion_platform::backplane::Backplane::from_env().unwrap()),
    );
    sqlx::raw_sql(
        "DELETE FROM hub_notifications; DELETE FROM hub_notification_mutes;
        INSERT INTO hub_notification_mutes(business_id,user_id,app,subject_type,subject_id) VALUES(1,8,'crm','crm_lead',103),(1,8,'erp','crm_lead',101),(1,5,'crm','crm_lead',102);
        INSERT INTO hub_notification_settings(business_id,user_id,email_mode,digest_time,timezone,quiet_enabled,quiet_start,quiet_end,quiet_days) VALUES(1,8,'instant','09:00','UTC',TRUE,'00:00','23:59',127);",
    )
    .execute(&pool)
    .await?;
    let lead = |id: i64| crate::domain::Event {
        subject_id: id,
        subject_title: format!("Lead {id}"),
        link: if id == 104 {
            String::new()
        } else {
            format!("/crm/sales/leads/{id}")
        },
        body: if id == 101 {
            "  ".into()
        } else {
            format!("Body {id}")
        },
        dedupe: String::new(),
        ..assigned.clone()
    };
    let rows = || {
        let pool = pool.clone();
        async move {
            sqlx::query_scalar::<_, String>("SELECT CAST(JSON_ARRAY(owner_id,business_id,user_id,app,event_type,title,body,type,actor_id,subject_type,subject_id,subject_title,context_label,context_color,dedupe_key,link,needs_action,show_in_app,email_wanted,email_due_at IS NULL,push_wanted,push_due_at IS NULL,breakthrough,is_read,resolved_at IS NULL) AS CHAR) FROM hub_notifications ORDER BY user_id,subject_id,event_type,subject_type,needs_action")
                .fetch_all(&pool)
                .await
        }
    };
    // 5 has defaults, 3 a digest and 8 quiet hours that the actor breaks through. 9
    // turned both channels off, 6 left, 4 is the actor and 7 is a plain member.
    let users = [3, 4, 5, 6, 7, 8, 9];
    let events: Vec<_> = [101, 102, 103, 104].map(lead).into();
    for user in users {
        for event in &events {
            shared.notify(event, vec![user]).await.unwrap();
        }
    }
    let one_by_one = rows().await?;
    assert_eq!(one_by_one.len(), 14, "{one_by_one:#?}");
    sqlx::raw_sql("DELETE FROM hub_notifications")
        .execute(&pool)
        .await?;
    for user in users {
        shared.notify_each(&events, user).await.unwrap();
    }
    assert_eq!(rows().await?, one_by_one);

    // One event for everyone, and again when MySQL refuses one person's row.
    for refused in ["", "7"] {
        if !refused.is_empty() {
            sqlx::raw_sql("DELETE FROM hub_notifications; ALTER TABLE hub_notifications ADD CONSTRAINT refuse CHECK (user_id<>7)").execute(&pool).await?;
        }
        let mut results = Vec::new();
        for together in [false, true] {
            sqlx::raw_sql("DELETE FROM hub_notifications")
                .execute(&pool)
                .await?;
            let mut reached = Vec::new();
            for event in &events {
                if together {
                    reached.push(shared.notify(event, users.to_vec()).await.unwrap());
                    continue;
                }
                let mut told = Vec::new();
                for user in users {
                    told.extend(shared.notify(event, vec![user]).await.unwrap_or_default());
                }
                reached.push(told);
            }
            results.push((rows().await?, reached));
        }
        assert_eq!(results[0], results[1]);
        assert_eq!(results[0].0 == one_by_one, refused.is_empty());
        assert_eq!(results[1].1[0].contains(&7), refused.is_empty());
    }
    sqlx::raw_sql("DELETE FROM hub_notifications; ALTER TABLE hub_notifications DROP CHECK refuse")
        .execute(&pool)
        .await?;
    for event in &events {
        shared.notify(event, users.to_vec()).await.unwrap();
    }
    assert_eq!(rows().await?, one_by_one);

    let mut mixed = events.clone();
    mixed[1].event = "crm.lead.captured".into();
    assert!(shared.notify_each(&mixed, 5).await.is_err());
    mixed[1] = crate::domain::Event {
        business: 2,
        ..lead(102)
    };
    assert!(shared.notify_each(&mixed, 5).await.is_err());
    shared.notify_each(&[], 5).await.unwrap();
    assert_eq!(rows().await?, one_by_one);

    let others = [
        crate::domain::Event {
            event: "crm.lead.captured".into(),
            ..lead(101)
        },
        crate::domain::Event {
            subject_type: "crm_deal".into(),
            ..lead(101)
        },
        crate::domain::Event {
            needs_action: false,
            ..lead(104)
        },
    ];
    let mut resolved = Vec::new();
    for many in [false, true] {
        sqlx::raw_sql("DELETE FROM hub_notifications")
            .execute(&pool)
            .await?;
        for user in users {
            shared.notify_each(&events, user).await.unwrap();
        }
        for event in &others {
            shared.notify(event, vec![5]).await.unwrap();
        }
        let subjects = [
            (0, None),
            (101, Some(5)),
            (102, None),
            (103, Some(4)),
            (104, None),
            (999, None),
        ];
        if many {
            shared
                .resolve_many(crate::domain::Resolutions {
                    business: 1,
                    app: "crm",
                    subject_type: "crm_lead",
                    subjects: &subjects,
                    event: "crm.lead.assigned",
                })
                .await
                .unwrap();
        } else {
            for (id, user) in subjects {
                let _ = shared
                    .resolve(crate::domain::Resolution {
                        business: 1,
                        app: "crm",
                        subject_type: "crm_lead",
                        id,
                        user,
                        event: user.map(|_| "crm.lead.assigned"),
                    })
                    .await;
            }
        }
        resolved.push(rows().await?);
    }
    assert_eq!(resolved[0], resolved[1]);
    let done = resolved[1].iter().filter(|row| row.ends_with(" 1, false]"));
    assert_eq!(done.count(), 8, "{:#?}", resolved[1]);
    Ok(())
}
