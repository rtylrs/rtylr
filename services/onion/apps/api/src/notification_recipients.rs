//! Who each event notifies, checked against the access rules one person at a time.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use onion_crm_sales::application::Notices as _;
use onion_finance_invoices::application::Invoices;
use onion_hr_time_off::application::TimeOffNotifier;
use onion_hr_time_off::domain::{TimeOffNotice, TIME_OFF_REQUESTED};
use onion_identity::infrastructure::IdentityRepository;
use onion_notifications::application::Inbox;
use onion_platform::auth::AuthUser;
use onion_platform::authorization::EffectiveAccess;
use onion_platform::backplane::Backplane;
use sqlx::MySqlPool;

use super::{hr::TimeOffNotices, sales::Notices, IdentityService};

const APPS: [(&str, &str); 4] = [
    ("hr", "hr:time_off:approve"),
    ("finance", "finance:invoices:create"),
    ("recruit", "recruit:candidates:view"),
    ("crm", "crm:customers:edit"),
];

async fn insert(pool: &MySqlPool, sql: String) -> i64 {
    sqlx::query(sqlx::AssertSqlSafe(sql.as_str()))
        .execute(pool)
        .await
        .unwrap()
        .last_insert_id() as i64
}

struct Business {
    pool: MySqlPool,
    id: i64,
    people: HashMap<&'static str, i64>,
}

impl Business {
    async fn person(&mut self, name: &'static str, account: &str) -> i64 {
        let pool = &self.pool;
        let id = insert(
            pool,
            format!("INSERT INTO users (email,password_hash,full_name) VALUES (CONCAT(UUID(),'@example.test'),'','{name}')"),
        )
        .await;
        if !account.is_empty() {
            insert(pool, format!("INSERT INTO user_provisioning_states (user_id,business_id,mode,state) VALUES ({id},0,'invitation','{account}')")).await;
        }
        self.people.insert(name, id);
        id
    }

    async fn member(&mut self, name: &'static str, kind: &str, status: &str, account: &str) -> i64 {
        let id = self.person(name, account).await;
        self.join(self.id, id, kind, status).await;
        id
    }

    async fn join(&self, business: i64, user: i64, kind: &str, status: &str) {
        insert(&self.pool, format!("INSERT INTO authorization_business_members (business_id,user_id,member_type,status) VALUES ({business},{user},'{kind}','{status}')")).await;
    }

    async fn role(&self, business: i64, app: &str, key: &str, parent: i64, grants: &str) -> i64 {
        let id = insert(&self.pool, format!("INSERT INTO authorization_roles (business_id,app_id,role_key,display_name,parent_role_id) VALUES ({business},'{app}','{key}','{key}',NULLIF({parent},0))")).await;
        if !grants.is_empty() {
            insert(&self.pool, format!("INSERT INTO authorization_role_permissions (role_id,permission_key) VALUES ({id},'{grants}')")).await;
        }
        id
    }

    /// `target` is `user_id` or `group_id`.
    async fn license(&self, business: i64, target: &str, id: i64, app: &str, status: &str) {
        insert(&self.pool, format!("INSERT INTO authorization_license_assignments (business_id,{target},app_id,source,status) VALUES ({business},{id},'{app}',IF('{target}'='group_id','group','explicit'),'{status}')")).await;
    }

    async fn assign(&self, business: i64, target: &str, id: i64, app: &str, role: i64) -> i64 {
        insert(&self.pool, format!("INSERT INTO authorization_role_assignments (business_id,{target},app_id,role_id,source,is_primary) VALUES ({business},{id},'{app}',{role},IF('{target}'='group_id','group','explicit'),TRUE)")).await
    }

    async fn group(&self, business: i64, name: &str, users: &[i64]) -> i64 {
        let id = insert(
            &self.pool,
            format!("INSERT INTO user_groups (business_id,name) VALUES ({business},'{name}')"),
        )
        .await;
        for user in users {
            insert(&self.pool, format!("INSERT INTO user_group_members (group_id,user_id,business_id) VALUES ({id},{user},{business})")).await;
        }
        id
    }

    /// Names of the people notified about one event, in alphabetical order.
    async fn notified(&self, event: &str, subject: i64) -> Vec<&'static str> {
        let users: Vec<i64> = sqlx::query_scalar(
            "SELECT user_id FROM hub_notifications WHERE business_id=? AND event_type=? AND subject_id=?",
        )
        .bind(self.id)
        .bind(event)
        .bind(subject)
        .fetch_all(&self.pool)
        .await
        .unwrap();
        self.names(&users)
    }

    fn names(&self, users: &[i64]) -> Vec<&'static str> {
        let mut names: Vec<_> = users
            .iter()
            .map(|id| *self.people.iter().find(|p| p.1 == id).unwrap().0)
            .collect();
        names.sort_unstable();
        names
    }
}

async fn business() -> Business {
    let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    let mut b = Business {
        pool,
        id: 0,
        people: HashMap::new(),
    };
    let owner = b.person("owner", "active").await;
    b.id = insert(
        &b.pool,
        format!("INSERT INTO businesses (name,owner_id) VALUES ('Here {owner}',{owner})"),
    )
    .await;
    let here = b.id;
    insert(&b.pool, format!("INSERT INTO subscriptions (business_id,plan_id) SELECT {here},id FROM plans WHERE slug='pro'")).await;
    let neighbour = b.person("other owner", "active").await;
    let there = insert(
        &b.pool,
        format!("INSERT INTO businesses (name,owner_id) VALUES ('There {neighbour}',{neighbour})"),
    )
    .await;

    b.member("admin", "admin", "active", "active").await;
    b.member("suspended admin", "admin", "suspended", "active")
        .await;
    let direct = b.member("role", "member", "active", "active").await;
    let inherits = b
        .member("inherited role", "member", "active", "active")
        .await;
    let grouped = b.member("group", "member", "active", "active").await;
    let both = b
        .member("role and group", "member", "active", "active")
        .await;
    let viewer = b.member("viewer", "member", "active", "active").await;
    let unlicensed = b.member("unlicensed", "member", "active", "active").await;
    let revoked = b
        .member("revoked licence", "member", "active", "active")
        .await;
    let roleless = b.member("no role", "member", "active", "active").await;
    let archived = b
        .member("archived role", "member", "active", "active")
        .await;
    let suspended = b.member("suspended", "member", "suspended", "active").await;
    let invited = b.member("pending", "member", "pending", "active").await;
    let locked = b
        .member("suspended account", "member", "active", "suspended")
        .await;
    let waiting = b
        .member("pending account", "member", "active", "pending_activation")
        .await;
    let blank = b.member("no account state", "member", "active", "").await;
    // Has everything in the other business, and a plain membership here.
    let visitor = b
        .member("access elsewhere", "member", "active", "active")
        .await;
    b.join(there, visitor, "admin", "active").await;
    let outsider = b.person("other member", "active").await;
    b.join(there, outsider, "member", "active").await;

    let team = b.group(here, "Team", &[grouped, both, suspended]).await;
    let team_there = b.group(there, "Team", &[visitor, outsider]).await;
    for (app, permission) in APPS {
        let role = b.role(here, app, "does", 0, permission).await;
        if app == "crm" {
            insert(&b.pool, format!("INSERT INTO authorization_role_permissions (role_id,permission_key) VALUES ({role},'crm:customers:view')")).await;
        }
        let child = b.role(here, app, "child", role, "").await;
        let looks = if app == "finance" {
            "finance:invoices:view"
        } else {
            ""
        };
        let looks = b.role(here, app, "looks", 0, looks).await;
        let old = b.role(here, app, "old", 0, permission).await;
        sqlx::query("UPDATE authorization_roles SET is_archived=TRUE WHERE id=?")
            .bind(old)
            .execute(&b.pool)
            .await
            .unwrap();
        for (user, role) in [
            (direct, role),
            (inherits, child),
            (both, looks),
            (viewer, looks),
            (unlicensed, role),
            (revoked, role),
            (archived, old),
            (suspended, role),
            (invited, role),
            (locked, role),
            (waiting, role),
            (blank, role),
        ] {
            b.assign(here, "user_id", user, app, role).await;
            if user != unlicensed {
                let status = if user == revoked { "revoked" } else { "active" };
                b.license(here, "user_id", user, app, status).await;
            }
        }
        b.license(here, "user_id", roleless, app, "active").await;
        b.license(here, "group_id", team, app, "active").await;
        b.assign(here, "group_id", team, app, role).await;
        let role = b.role(there, app, "does", 0, permission).await;
        b.license(there, "group_id", team_there, app, "active")
            .await;
        b.assign(there, "group_id", team_there, app, role).await;
    }
    // Scopes and Hub roles travel with the rest of a person's access.
    let hub = b.role(here, "dash", "hub", 0, "hub:team:view").await;
    b.assign(here, "user_id", direct, "dash", hub).await;
    let flow = b.role(here, "flow", "flow", 0, "flow:team:manage").await;
    b.license(here, "user_id", direct, "flow", "active").await;
    let scoped = b.assign(here, "user_id", direct, "flow", flow).await;
    insert(&b.pool, format!("INSERT INTO authorization_role_assignment_scopes (assignment_id,scope_type,scope_id) VALUES ({scoped},'flow_project','1'),({scoped},'flow_project','2')")).await;
    b
}

fn identity(pool: &MySqlPool) -> Arc<IdentityService> {
    Arc::new(IdentityService::new(
        IdentityRepository::new(pool.clone()),
        String::new(),
        Duration::ZERO,
    ))
}

/// Everything in someone's access, with the lists the database returns in no
/// particular order sorted.
fn describe(access: &EffectiveAccess) -> String {
    let mut licenses: Vec<_> = access.licenses.iter().map(|l| format!("{l:?}")).collect();
    licenses.sort();
    let apps: Vec<_> = access
        .apps
        .iter()
        .map(|app| {
            let mut scopes: Vec<_> = app
                .permission_scopes
                .iter()
                .map(|(permission, scopes)| {
                    let mut scopes: Vec<_> = scopes.iter().map(|s| format!("{s:?}")).collect();
                    scopes.sort();
                    (permission, scopes)
                })
                .collect();
            scopes.sort();
            let mut sources: Vec<_> = app.sources.iter().map(|s| format!("{s:?}")).collect();
            sources.sort();
            format!(
                "{} {} {} {:?} {scopes:?} {sources:?}",
                app.app_id, app.licensed, app.has_access, app.permissions
            )
        })
        .collect();
    format!(
        "{} {} {} {} {:?} {:?} {licenses:?} {apps:?}",
        access.business_id,
        access.is_owner,
        access.is_admin,
        access.authorization_version,
        access.dash_permissions,
        access.subscribed_apps,
    )
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn a_batch_gives_each_person_the_access_they_get_alone() {
    let b = business().await;
    let identity = identity(&b.pool);
    let ids: Vec<i64> = b
        .people
        .values()
        .copied()
        .chain([0, -1, i64::MAX])
        .collect();
    let batch = identity.effective_access_for(b.id, &ids).await.unwrap();
    for (name, id) in &b.people {
        let alone = identity.effective_access(b.id, *id).await.ok();
        assert_eq!(
            batch.get(id).map(describe),
            alone.as_ref().map(describe),
            "{name}"
        );
    }
    let refused = [
        "no account state",
        "other member",
        "other owner",
        "pending account",
        "suspended account",
    ];
    assert_eq!(batch.len(), b.people.len() - refused.len());
    assert!(refused
        .iter()
        .all(|name| !batch.contains_key(&b.people[name])));

    for nowhere in [0, -1, i64::MAX] {
        let access = identity.effective_access_for(nowhere, &ids).await.unwrap();
        assert!(access.is_empty());
    }
    let twice = [b.people["role"], b.people["owner"], b.people["role"]];
    let kept = identity
        .allowed_users(b.id, &twice, |_| true)
        .await
        .unwrap();
    assert_eq!(kept, twice[..2]);
    b.pool.close().await;
    assert!(identity.allowed_users(b.id, &ids, |_| true).await.is_err());
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn events_notify_only_people_whose_access_allows_it_now() {
    let b = business().await;
    let identity = identity(&b.pool);
    let backplane = Arc::new(Backplane::from_env().unwrap());
    let inbox = Inbox::new(
        Arc::new(onion_notifications::infrastructure::SqlxInbox(
            b.pool.clone(),
        )),
        identity.clone(),
        backplane.clone(),
    );
    let time_off = TimeOffNotices {
        inbox: inbox.clone(),
        identity: identity.clone(),
    };
    let sales = Notices {
        inbox: inbox.clone(),
        identity: identity.clone(),
        work: Arc::new(onion_flow_workspaces::application::Workspaces {
            files: onion_cdn::file_links::FileLinks {
                base: String::new(),
                secret: String::new(),
            },
            inbox: inbox.clone(),
            identity: identity.clone(),
            backplane: backplane.clone(),
            github: None,
            store: onion_flow_workspaces::infrastructure::Store(b.pool.clone()),
        }),
    };
    let invoices = Invoices {
        identity: identity.clone(),
        inbox: inbox.clone(),
        backplane,
        tenant: identity.clone(),
        store: onion_finance_invoices::infrastructure::Store(b.pool.clone()),
    };
    let careers = onion_recruit_careers::application::Service::new(
        onion_recruit_careers::infrastructure::Repository::new(b.pool.clone()),
        identity.clone(),
        inbox,
    );

    let mut allowed = vec![
        "admin",
        "group",
        "inherited role",
        "owner",
        "role",
        "role and group",
    ];
    for name in ["admin", "role", "viewer", "owner", "group"] {
        sqlx::query("INSERT INTO hub_notification_preferences (business_id,user_id,event_type,channel,enabled) VALUES (?,?,'crm.lead.team_assigned','in_app',TRUE)")
            .bind(b.id).bind(b.people[name]).execute(&b.pool).await.unwrap();
    }
    for subject in 1..=2 {
        // The same rule, asked about one person at a time.
        for (app, permission) in APPS {
            let mut one_by_one = Vec::new();
            for id in b.people.values() {
                let Ok(access) = identity.effective_access(b.id, *id).await else {
                    continue;
                };
                let user = AuthUser {
                    user_id: *id,
                    business_id: b.id,
                    effective_access: Some(access),
                    ..Default::default()
                };
                if user.has_app_access(app) && user.has_app_permission(app, permission) {
                    one_by_one.push(*id);
                }
            }
            assert_eq!(b.names(&one_by_one), allowed, "{app}");
        }

        let approvers = time_off.approvers(b.id).await.unwrap();
        assert_eq!(b.names(&approvers), allowed);
        // Everyone is offered; only people who can open HR are told.
        time_off
            .notify(&TimeOffNotice {
                business_id: b.id,
                event: TIME_OFF_REQUESTED.into(),
                request_id: subject,
                actor_id: 0,
                request_type: "Vacation".into(),
                start_date: "2026-01-01".into(),
                end_date: "2026-01-02".into(),
                reason: String::new(),
                needs_action: true,
                recipients: b.people.values().copied().collect(),
            })
            .await
            .unwrap();
        let mut hr = allowed.clone();
        hr.push("viewer");
        assert_eq!(b.notified("hr.leave.requested", subject).await, hr);

        sales
            .captured(b.id, subject, "Lead".into(), "web".into())
            .await
            .unwrap();
        assert_eq!(b.notified("crm.lead.captured", subject).await, allowed);

        sales
            .assigned(
                b.id,
                b.people["owner"],
                subject,
                b.people["group"],
                "Lead".into(),
                None,
            )
            .await
            .unwrap();
        assert_eq!(
            b.notified("crm.lead.team_assigned", subject).await,
            if subject == 1 {
                vec!["admin", "role"]
            } else {
                vec![]
            }
        );
        assert_eq!(
            b.notified("crm.lead.assigned", subject).await,
            vec!["group"]
        );

        if subject == 1 {
            let leads = (1000..=1200).map(|id| (id, "Lead".into())).collect();
            sales
                .leads_assigned(b.id, b.people["owner"], b.people["group"], leads)
                .await
                .unwrap();
            assert_eq!(
                b.notified("crm.lead.team_assigned", 1200).await,
                vec!["admin", "role"]
            );
            assert!(b.notified("crm.lead.assigned", 1200).await.is_empty());
        }

        careers
            .notify_new_application(onion_recruit_careers::domain::ApplicationNotice {
                business_id: b.id,
                submission_id: subject,
                career_title: "Cook".into(),
                candidate_name: "Ann".into(),
            })
            .await;
        assert_eq!(
            b.notified("recruit.application.received", subject).await,
            allowed
        );

        // A viewer hears about invoices they created, and no others.
        for creator in ["viewer", "no role"] {
            let invoice = insert(&b.pool, format!("INSERT INTO finance_invoices (owner_id,business_id,invoice_number,client_name,created_by,issue_date,due_date,amount_due) VALUES ({0},{0},'{creator}{subject}','Ann',{1},'2026-01-01','2026-01-02',5)", b.id, b.people[creator])).await;
            let payment = voxie_contracts::contracts::finance::invoices::v1::types::RecordPaymentResponsePayload {
                id: invoice,
                invoice_id: invoice,
                amount: 5.0,
                currency: "USD".into(),
                ..Default::default()
            };
            invoices.announce(b.id, 0, &payment).await.unwrap();
            let expected = if creator == "viewer" { &hr } else { &allowed };
            assert_eq!(
                &b.notified("finance.invoice.payment_received", invoice)
                    .await,
                expected
            );
        }

        // Taking access away counts from the very next event.
        for sql in [
            "UPDATE authorization_business_members SET status='suspended' WHERE business_id=? AND user_id=?",
            "UPDATE authorization_license_assignments SET status='revoked' WHERE business_id=? AND user_id=?",
        ]
        .into_iter()
        .zip(["admin", "role"])
        {
            sqlx::query(sql.0)
                .bind(b.id)
                .bind(b.people[sql.1])
                .execute(&b.pool)
                .await
                .unwrap();
        }
        allowed.retain(|name| !matches!(*name, "admin" | "role"));
    }
}
