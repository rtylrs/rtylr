//! Saved website forms to CRM leads, on real MySQL.
//! Needs MySQL at ONION_TEST_DATABASE_SERVER; each test makes its own database.

use onion_websitelead::crm::{run, Copied};
use sqlx::MySqlPool;

const MIGRATION: &str =
    include_str!("../../../internal/modules/websitelead/sql/migration_20261225_forms_to_crm.sql");

struct Crm(MySqlPool);

impl Crm {
    async fn new(name: &str) -> Self {
        let server = std::env::var("ONION_TEST_DATABASE_SERVER")
            .unwrap_or_else(|_| "mysql://root:fixture@127.0.0.1:33306".into());
        let admin = MySqlPool::connect(&format!("{server}/mysql"))
            .await
            .unwrap();
        for sql in ["DROP DATABASE IF EXISTS", "CREATE DATABASE"] {
            sqlx::raw_sql(&format!("{sql} forms_{name}"))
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
        sqlx::raw_sql(sql).execute(&self.0).await.unwrap();
    }
    async fn count(&self, sql: &str) -> i64 {
        sqlx::query_scalar(sql).fetch_one(&self.0).await.unwrap()
    }
    async fn text(&self, sql: &str) -> String {
        sqlx::query_scalar(sql).fetch_one(&self.0).await.unwrap()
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
