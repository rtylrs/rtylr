//! Saved website forms to CRM leads, on real MySQL.
//! Needs MySQL at ONION_TEST_DATABASE_SERVER; each test makes its own database.

use onion_websitelead::crm::{run, Copied};
use sqlx::MySqlPool;

const MIGRATION: &str =
    include_str!("../../../internal/modules/websitelead/sql/migration_20261225_forms_to_crm.sql");

const INDEX: &str = include_str!(
    "../../../internal/modules/websitelead/sql/migration_20261225_forms_to_crm_index.sql"
);

struct Crm(MySqlPool);

impl Crm {
    async fn new(name: &str) -> Self {
        let server = std::env::var("ONION_TEST_DATABASE_SERVER")
            .unwrap_or_else(|_| "mysql://root:fixture@127.0.0.1:33306".into());
        let admin = MySqlPool::connect(&format!("{server}/mysql"))
            .await
            .unwrap();
        for sql in ["DROP DATABASE IF EXISTS", "CREATE DATABASE"] {
            sqlx::raw_sql(sqlx::AssertSqlSafe(format!("{sql} forms_{name}")))
                .execute(&admin)
                .await
                .unwrap();
        }
        let crm = Self(
            MySqlPool::connect(&format!("{server}/forms_{name}"))
                .await
                .unwrap(),
        );
        for schema in [
            include_str!("../../../internal/modules/websitelead/sql/schema/voxire/website_leads.sql"),
            include_str!("../../../internal/modules/websitelead/sql/schema/voxire/newsletter_subscribers.sql"),
            include_str!("../../../internal/modules/crm/sql/schema/crm/v2_sales_pipeline.sql"),
            "CREATE TABLE businesses(id BIGINT PRIMARY KEY,owner_id BIGINT,slug VARCHAR(64),is_active BOOLEAN);
             INSERT INTO businesses VALUES(1,10,'voxire',TRUE),(2,20,'other',TRUE);",
        ] {
            crm.sql(schema).await;
        }
        crm
    }
    async fn sql(&self, sql: &str) {
        sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
            .execute(&self.0)
            .await
            .unwrap();
    }
    async fn count(&self, sql: &str) -> i64 {
        sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
            .fetch_one(&self.0)
            .await
            .unwrap()
    }
    async fn text(&self, sql: &str) -> String {
        sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
            .fetch_one(&self.0)
            .await
            .unwrap()
    }
    async fn shape(&self, table: &str) -> String {
        sqlx::query_as::<_, (String, String)>(sqlx::AssertSqlSafe(format!(
            "SHOW CREATE TABLE {table}"
        )))
        .fetch_one(&self.0)
        .await
        .unwrap()
        .1
    }
    async fn copy(&self) -> Copied {
        let copied = run(&self.0).await.unwrap();
        assert_eq!(copied.failed, 0);
        copied
    }
}

const LEADS: &str = "SELECT COUNT(*) FROM crm_leads";
const DUE: &str = "SELECT (SELECT COUNT(*) FROM voxire_website_leads WHERE crm_copied_at IS NULL)+(SELECT COUNT(*) FROM voxire_newsletter_subscribers WHERE crm_copied_at IS NULL)";

#[tokio::test]
#[ignore = "requires isolated MySQL"]
async fn a_quote_becomes_one_unassigned_lead_and_is_announced_once() {
    let crm = Crm::new("quote").await;
    crm.sql("INSERT INTO voxire_website_leads(name,email,phone,company,service,project,budget,source) VALUES('Rana Haddad Test','Rana@Example.invalid','+961 70 000 001','Cedar','Web design','Timeline: No rush\n\nA new site','$2k-$5k','Google')").await;
    let copied = crm.copy().await;
    assert_eq!(copied.business, Some(1));
    assert_eq!(copied.announce.len(), 1);
    assert_eq!(copied.announce[0].title, "Cedar");
    assert_eq!(copied.announce[0].source, "website");
    assert_eq!(crm.count("SELECT COUNT(*) FROM crm_leads WHERE business_id=1 AND owner_id=10 AND assigned_to IS NULL AND status='new' AND source='website' AND first_name='Rana' AND last_name='Haddad Test' AND email='rana@example.invalid' AND phone_digits='96170000001'").await, 1);
    assert_eq!(
        crm.text("SELECT notes FROM crm_leads").await,
        "Quote form #1\nService: Web design\nBudget: $2k-$5k\nHeard about us: Google\n\nTimeline: No rush\n\nA new site"
    );
    assert_eq!(crm.count("SELECT COUNT(*) FROM voxire_website_leads f JOIN crm_leads l ON l.id=f.crm_lead_id AND l.created_at=f.created_at").await, 1);
    assert!(crm.copy().await.announce.is_empty());
    assert_eq!(crm.count(LEADS).await, 1);
}

#[tokio::test]
#[ignore = "requires isolated MySQL"]
async fn a_known_person_keeps_one_lead_and_gains_an_activity() {
    let crm = Crm::new("known").await;
    // Another workspace's lead with the same contact is not touched.
    crm.sql("INSERT INTO crm_leads(id,owner_id,business_id,first_name,email,phone,phone_digits,status,assigned_to,notes) VALUES
        (5,10,1,'Rana','rana@example.invalid',NULL,NULL,'connected',12,'Met at the fair'),
        (6,20,2,'Rana','sami@example.invalid',NULL,NULL,'new',NULL,NULL),
        (7,10,1,'Sami',NULL,'+961 70 000 002','96170000002','disqualified',NULL,NULL)").await;
    crm.sql(
        "INSERT INTO voxire_website_leads(name,email,phone,service,project) VALUES
        ('Rana H','rana@example.invalid','+961 70 000 001','contact','Call me'),
        ('Sami','sami@example.invalid','+961-70-000-002','SEO',NULL)",
    )
    .await;
    let copied = crm.copy().await;
    assert_eq!(
        copied.announce.iter().map(|l| l.id).collect::<Vec<_>>(),
        [5, 7]
    );
    assert_eq!(crm.count(LEADS).await, 3);
    assert_eq!(crm.count("SELECT COUNT(*) FROM crm_leads WHERE id=5 AND status='connected' AND assigned_to=12 AND notes='Met at the fair' AND phone_digits='96170000001' AND last_name='H'").await, 1);
    assert_eq!(crm.count("SELECT COUNT(*) FROM crm_leads WHERE id=7 AND status='disqualified' AND email='sami@example.invalid'").await, 1);
    assert_eq!(
        crm.text(
            "SELECT notes FROM crm_touchpoints WHERE lead_id=5 AND type='note' AND business_id=1"
        )
        .await,
        "Contact form #1\n\nCall me"
    );
    // The request counts as contact, so the lead leaves "Never contacted".
    assert_eq!(crm.count("SELECT COUNT(*) FROM crm_leads l JOIN voxire_website_leads f ON f.crm_lead_id=l.id AND l.last_activity_at=f.created_at").await, 2);
}

#[tokio::test]
#[ignore = "requires isolated MySQL"]
async fn an_old_request_does_not_move_the_last_activity_back() {
    let crm = Crm::new("activity").await;
    crm.sql("INSERT INTO crm_leads(id,owner_id,business_id,first_name,email,status,last_activity_at) VALUES(5,10,1,'Rana','rana@example.invalid','connected','2026-12-01 08:00:00');
        INSERT INTO voxire_website_leads(name,email,created_at) VALUES('Rana','rana@example.invalid','2026-10-14 08:00:00')").await;
    crm.copy().await;
    assert_eq!(
        crm.count("SELECT COUNT(*) FROM crm_touchpoints WHERE lead_id=5")
            .await,
        1
    );
    assert_eq!(
        crm.count("SELECT COUNT(*) FROM crm_leads WHERE last_activity_at='2026-12-01 08:00:00'")
            .await,
        1
    );
}

#[tokio::test]
#[ignore = "requires isolated MySQL"]
async fn the_migrations_bring_older_tables_to_the_current_shape() {
    let crm = Crm::new("upgrade").await;
    let tables = ["voxire_website_leads", "voxire_newsletter_subscribers"];
    let fresh = [crm.shape(tables[0]).await, crm.shape(tables[1]).await];
    crm.sql("ALTER TABLE voxire_website_leads DROP KEY idx_website_leads_crm_due, DROP COLUMN crm_copied_at, DROP COLUMN crm_lead_id;
        ALTER TABLE voxire_newsletter_subscribers DROP KEY idx_newsletter_crm_due, DROP COLUMN crm_copied_at, DROP COLUMN crm_lead_id").await;
    for _ in 0..2 {
        crm.sql(MIGRATION).await;
        crm.sql(INDEX).await;
    }
    assert_eq!(
        [crm.shape(tables[0]).await, crm.shape(tables[1]).await],
        fresh
    );
}

#[tokio::test]
#[ignore = "requires isolated MySQL"]
async fn the_index_migration_dates_leads_whose_forms_were_already_copied() {
    let crm = Crm::new("backfill").await;
    crm.sql("INSERT INTO crm_leads(id,owner_id,business_id,first_name,status,last_activity_at,updated_at) VALUES
        (5,10,1,'Behind','new',NULL,'2026-12-20 08:00:00'),(6,10,1,'Newer','new','2026-12-24 08:00:00','2026-12-20 08:00:00'),
        (7,10,1,'No form','new',NULL,'2026-12-20 08:00:00'),(8,10,1,'First form','new',NULL,'2026-12-20 08:00:00');
        INSERT INTO crm_touchpoints(owner_id,business_id,lead_id,type,created_by,occurred_at) VALUES
        (10,1,5,'note',10,'2026-12-01 08:00:00'),(10,1,5,'note',10,'2026-12-02 08:00:00'),(10,1,6,'note',10,'2026-12-02 08:00:00'),(10,1,7,'note',10,'2026-12-02 08:00:00');
        INSERT INTO voxire_website_leads(name,email,crm_copied_at,crm_lead_id) VALUES('A','a@example.invalid',NOW(),5),('B','b@example.invalid',NOW(),6),('C','c@example.invalid',NOW(),8)").await;
    crm.sql(INDEX).await;
    assert_eq!(
        crm.text("SELECT GROUP_CONCAT(id,' ',COALESCE(last_activity_at,'none') ORDER BY id) FROM crm_leads WHERE updated_at='2026-12-20 08:00:00'").await,
        "5 2026-12-02 08:00:00,6 2026-12-24 08:00:00,7 none,8 none"
    );
}

#[tokio::test]
#[ignore = "requires isolated MySQL"]
async fn a_local_number_finds_the_lead_saved_with_a_country_code() {
    let crm = Crm::new("phone").await;
    crm.sql(
        "INSERT INTO crm_leads(id,owner_id,business_id,first_name,phone,phone_digits) VALUES
        (4,20,2,'Other','+961 3 849 744','9613849744'),
        (5,10,1,'No number',NULL,NULL),
        (6,10,1,'Rana','+961 3 849 744','9613849744'),
        (7,10,1,'Sami','+966 3 849 744','9663849744')",
    )
    .await;
    crm.sql(
        "INSERT INTO voxire_website_leads(name,email,phone) VALUES
        ('Rana','','00961 3 849 744'),('Nour','','03 111 222'),('Nour','','+961 3 111 222')",
    )
    .await;
    let copied = crm.copy().await;
    let ids: Vec<i64> = copied.announce.iter().map(|l| l.id).collect();
    assert_eq!((ids[0], ids[1] == ids[2]), (6, true));
    assert_eq!(crm.count(LEADS).await, 5);
    assert_eq!(
        crm.text("SELECT phone FROM crm_leads WHERE id=6").await,
        "+961 3 849 744"
    );
}

#[tokio::test]
#[ignore = "requires isolated MySQL"]
async fn a_signup_waits_in_nurture_until_the_person_asks() {
    let crm = Crm::new("nurture").await;
    crm.sql("INSERT INTO voxire_newsletter_subscribers(email,source,post_title,language) VALUES('rana@example.invalid','article_pdf_mid','A post','ar')").await;
    let copied = crm.copy().await;
    assert!(copied.announce.is_empty());
    assert_eq!(copied.business, Some(1));
    assert_eq!(crm.count("SELECT COUNT(*) FROM crm_leads WHERE status='nurture' AND source='newsletter' AND first_name='rana@example.invalid'").await, 1);
    // Signing up again changes nothing but the history.
    crm.sql("INSERT INTO voxire_newsletter_subscribers(email,source) VALUES('rana@example.invalid','intel_drop')").await;
    crm.copy().await;
    assert_eq!(
        crm.count("SELECT COUNT(*) FROM crm_leads WHERE status='nurture'")
            .await,
        1
    );
    crm.sql(
        "INSERT INTO voxire_website_leads(name,email) VALUES('Rana Haddad','rana@example.invalid')",
    )
    .await;
    assert_eq!(crm.copy().await.announce.len(), 1);
    assert_eq!(crm.count("SELECT COUNT(*) FROM crm_leads WHERE status='new' AND first_name='Rana' AND last_name='Haddad'").await, 1);
    assert_eq!(crm.count(LEADS).await, 1);
}

#[tokio::test]
#[ignore = "requires isolated MySQL"]
async fn old_forms_keep_their_dates_and_stay_quiet() {
    let crm = Crm::new("history").await;
    crm.sql("INSERT INTO crm_leads(id,owner_id,business_id,first_name,email,status) VALUES(5,10,1,'Sami','sami@example.invalid','nurture')").await;
    crm.sql(
        "INSERT INTO voxire_website_leads(id,name,email,created_at) VALUES
        (3,'Vendor','vendor@example.invalid','2026-10-09 08:00:00'),
        (5,'Rana','rana@example.invalid','2026-10-14 08:00:00'),
        (6,'Rana','rana@example.invalid','2026-10-14 08:01:00'),
        (7,'Sami','sami@example.invalid','2026-10-15 08:00:00')",
    )
    .await;
    crm.sql(MIGRATION).await;
    crm.sql(MIGRATION).await;
    assert!(crm.copy().await.announce.is_empty());
    assert_eq!(crm.count(LEADS).await, 2);
    assert_eq!(crm.count("SELECT COUNT(*) FROM crm_leads WHERE first_name='Rana' AND created_at='2026-10-14 08:00:00'").await, 1);
    assert_eq!(crm.count("SELECT COUNT(*) FROM crm_touchpoints WHERE lead_id<>5 AND occurred_at='2026-10-14 08:01:00'").await, 1);
    assert_eq!(
        crm.count("SELECT COUNT(*) FROM crm_leads WHERE id=5 AND status='nurture'")
            .await,
        1
    );
    assert_eq!(crm.count(DUE).await, 0);
}

#[tokio::test]
#[ignore = "requires isolated MySQL"]
async fn daily_checks_are_left_out_and_odd_contacts_are_kept_as_typed() {
    let crm = Crm::new("odd").await;
    crm.sql(
        "INSERT INTO voxire_website_leads(name,email,phone,service,project,created_at) VALUES
        ('Check','funnel-check@voxire.com',NULL,'SEO','x',NOW()),
        ('Check','someone@example.invalid',NULL,'SEO','[TEST] Daily funnel check',NOW()),
        ('Two','a@b.invalid,c@d.invalid','123','contact','Hi',NOW()),
        ('','','+961 70 000 003',NULL,NULL,NULL)",
    )
    .await;
    assert_eq!(crm.copy().await.announce.len(), 2);
    assert_eq!(crm.count(LEADS).await, 2);
    assert_eq!(crm.count(DUE).await, 0);
    assert_eq!(crm.count("SELECT COUNT(*) FROM voxire_website_leads WHERE crm_copied_at IS NOT NULL AND crm_lead_id IS NULL").await, 2);
    assert_eq!(
        crm.text("SELECT notes FROM crm_leads WHERE first_name='Two' AND email IS NULL AND phone IS NULL").await,
        "Contact form #3\nEmail: a@b.invalid,c@d.invalid\nPhone: 123\n\nHi"
    );
    assert_eq!(
        crm.count("SELECT COUNT(*) FROM crm_leads WHERE first_name='Website form #4'")
            .await,
        1
    );
}

#[tokio::test]
#[ignore = "requires isolated MySQL"]
async fn a_signup_without_a_usable_address_is_left_out_once() {
    let crm = Crm::new("signups").await;
    crm.sql("INSERT INTO voxire_newsletter_subscribers(email,source) VALUES('','a'),('no address','a'),('a@b.invalid,c@d.invalid','a'),(' Rana@Example.invalid ','a')").await;
    crm.copy().await;
    assert_eq!(crm.count(DUE).await, 0);
    assert_eq!(
        crm.count("SELECT COUNT(*) FROM voxire_newsletter_subscribers WHERE crm_lead_id IS NULL")
            .await,
        3
    );
    assert_eq!(
        crm.text("SELECT email FROM crm_leads").await,
        "rana@example.invalid"
    );
}

#[tokio::test]
#[ignore = "requires isolated MySQL"]
async fn forms_wait_for_a_workspace_and_one_failure_holds_back_nobody() {
    let crm = Crm::new("wait").await;
    crm.sql("INSERT INTO voxire_website_leads(name,email) VALUES('A','a@example.invalid'),('B','b@example.invalid'); UPDATE businesses SET is_active=FALSE WHERE id=1").await;
    assert_eq!(crm.copy().await.business, None);
    assert_eq!(crm.count(DUE).await, 2);
    crm.sql("UPDATE businesses SET is_active=TRUE WHERE id=1; ALTER TABLE crm_leads ADD CONSTRAINT refuse_a CHECK (COALESCE(first_name,'')<>'A')").await;
    let copied = run(&crm.0).await.unwrap();
    assert_eq!((copied.failed, copied.announce.len()), (1, 1));
    assert_eq!(crm.count(DUE).await, 1);
    crm.sql("ALTER TABLE crm_leads DROP CHECK refuse_a").await;
    crm.copy().await;
    assert_eq!(crm.count(LEADS).await, 2);
    assert_eq!(crm.count(DUE).await, 0);
}
