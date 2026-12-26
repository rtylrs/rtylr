//! A new CRM follow-up gets its Work task in the same transaction.
use super::*;
use voxie_contracts::contracts::crm::sales::v1::types::{LogActivityResponse, SalesTask};

const AT: i64 = 1_900_000_000;

/// What people logged, on a lead or on a deal.
fn activity(lead: Option<i64>, deal: Option<i64>, next: SalesTaskFields) -> LogActivityRequest {
    LogActivityRequest {
        lead_id: lead,
        deal_id: deal,
        r#type: "note".into(),
        notes: "Spoke to Ada".into(),
        follow_up: Some(Box::new(SalesTaskFields {
            lead_id: lead,
            deal_id: deal,
            ..next
        })),
        ..Default::default()
    }
}

fn ok<T>(result: Result<T, SalesError>, what: &str) -> T {
    result.unwrap_or_else(|_| panic!("{what} was refused"))
}

impl Shop {
    /// A business that never had a follow-up.
    pub(super) async fn unused(db: &MySqlPool, business: i64) -> Shop {
        let shop = Shop::open(db, business).await;
        for table in ["flow_statuses", "flow_projects", "flow_status_templates"] {
            insert(
                db,
                format!("DELETE FROM {table} WHERE business_id={business}"),
            )
            .await;
        }
        Shop { project: 0, ..shop }
    }
    pub(super) async fn add(&self, n: i64, t: SalesTaskFields) -> Result<SalesTask, SalesError> {
        let (crm, new) = (self.crm(), Change::Create(t));
        let saved = crm.task(self.business, self.user(n), new).await?;
        saved.ok_or(SalesError::Storage)
    }
    pub(super) async fn log(
        &self,
        n: i64,
        a: LogActivityRequest,
    ) -> Result<LogActivityResponse, SalesError> {
        self.crm().log(self.business, self.user(n), a, AT).await
    }
    /// On the lead and the deal.
    pub(super) fn both(&self, t: SalesTaskFields) -> SalesTaskFields {
        SalesTaskFields {
            lead_id: Some(self.lead),
            deal_id: Some(self.deal),
            ..t
        }
    }
    /// How many CRM tasks, Work tasks and activities there are.
    pub(super) async fn saved(&self) -> (i64, i64, i64) {
        let b = self.business;
        sqlx::query_as(sqlx::AssertSqlSafe(format!("SELECT (SELECT COUNT(*) FROM crm_tasks WHERE business_id={b}),(SELECT COUNT(*) FROM flow_tasks WHERE business_id={b}),(SELECT COUNT(*) FROM crm_touchpoints WHERE business_id={b})")))
            .fetch_one(&self.db)
            .await
            .unwrap()
    }
    pub(super) async fn my_tasks(&self, n: i64) -> Vec<i64> {
        let tasks = self
            .work()
            .assigned_tasks(self.business, self.user(n), None, 50, 0)
            .await
            .unwrap();
        tasks.0.into_iter().map(|t| t.id).collect()
    }
}

/// The Work task of a CRM task.
async fn work_of(db: &MySqlPool, id: i64) -> Option<i64> {
    value(
        db,
        format!("SELECT flow_task_id FROM crm_tasks WHERE id={id}"),
    )
    .await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn first_follow_ups_at_the_same_time_share_one_project() {
    let db = database().await;
    let away = Shop::unused(&db, 8916).await;
    // The other business chose its own statuses.
    insert(&db, "INSERT INTO flow_status_templates(business_id,name,bucket,legacy_status,color,sort_order) VALUES(8916,'Later','backlog','backlog','#111',1),(8916,'Open','backlog','todo','#222',2),(8916,'Closed','done','done','#333',3)".into()).await;
    for round in 0..5 {
        let s = Shop::unused(&db, 8915).await;
        let one = |shop: &Shop| {
            let (crm, b, user) = (shop.crm(), shop.business, shop.user(REP));
            let new = Change::Create(shop.both(fields("Call Ada", "call", "2030-01-10", None)));
            async move { ok(crm.task(b, user, new).await, "a first follow-up").unwrap() }
        };
        let logged = async {
            let next = fields("Mail Ada", "email", "2030-01-10", None);
            let saved = s.log(REP, activity(Some(s.lead), None, next)).await;
            *ok(saved, "a first logged follow-up").follow_up.unwrap()
        };
        let (a, b, c, d, theirs) = tokio::join!(one(&s), one(&s), logged, one(&s), one(&away));

        let projects: Vec<(i64, i64, i64, i64, String, String, bool)> = sqlx::query_as("SELECT id,workspace_id,owner_id,created_by,name,visibility,is_personal FROM flow_projects WHERE business_id=? AND system_key='crm_follow_ups'")
            .bind(s.business).fetch_all(&db).await.unwrap();
        let (project, owner) = (projects[0].0, s.user(OWNER));
        let expected = (
            project,
            0,
            owner,
            owner,
            "CRM follow-ups".into(),
            "private".into(),
            false,
        );
        assert_eq!(projects, [expected], "round {round}");
        let members =
            format!("SELECT COUNT(*) FROM flow_project_members WHERE project_id={project}");
        assert_eq!(value::<i64>(&db, members).await, 0);

        let statuses = |project: i64| {
            let db = &db;
            async move {
                sqlx::query_as::<_, (String, bool)>("SELECT name,is_default FROM flow_statuses WHERE project_id=? ORDER BY sort_order,id")
                    .bind(project).fetch_all(db).await.unwrap()
            }
        };
        let standard: Vec<_> = defaults()
            .into_iter()
            .map(|s| (s.name.clone(), s.name == "To Do"))
            .collect();
        assert_eq!(statuses(project).await, standard);
        let own = format!(
            "SELECT id FROM flow_projects WHERE business_id={}",
            away.business
        );
        let own: i64 = value(&db, own).await;
        let chosen = [("Later", false), ("Open", true), ("Closed", false)];
        assert_eq!(
            statuses(own).await,
            chosen.map(|(name, first)| (name.to_owned(), first))
        );

        // Every follow-up is in the project of its own business, where new tasks start.
        for (task, b, project, start) in [
            (a, s.business, project, "To Do"),
            (b, s.business, project, "To Do"),
            (c, s.business, project, "To Do"),
            (d, s.business, project, "To Do"),
            (theirs, away.business, own, "Open"),
        ] {
            let place: (i64, i64, String, String, bool) = sqlx::query_as("SELECT t.business_id,t.project_id,s.name,t.status,t.section_id=t.status_id FROM crm_tasks c JOIN flow_tasks t ON t.id=c.flow_task_id JOIN flow_statuses s ON s.id=t.status_id WHERE c.id=?")
                .bind(task.id).fetch_one(&db).await.unwrap();
            assert_eq!(place, (b, project, start.into(), "todo".into(), true));
        }
    }
}

#[tokio::test]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn a_follow_up_that_cannot_be_saved_leaves_nothing_on_either_side() {
    let db = database().await;
    let s = Shop::unused(&db, 8917).await;
    let away = Shop::unused(&db, 8918).await;
    let good = || fields("Call Ada", "call", "2030-01-10", None);
    let on_lead = |lead: i64, t: SalesTaskFields| SalesTaskFields {
        lead_id: Some(lead),
        ..t
    };
    // CRM refuses it: the lead or deal of the other business, and a type that does not exist.
    let refused = s.add(REP, on_lead(away.lead, good())).await;
    assert!(matches!(refused, Err(SalesError::Missing)));
    let deal = SalesTaskFields {
        deal_id: Some(away.deal),
        ..good()
    };
    let refused = s.add(REP, deal).await;
    assert!(matches!(refused, Err(SalesError::MissingDeal)));
    let fax = fields("Fax Ada", "fax", "2030-01-10", None);
    // Work refuses it: a day that does not exist.
    let never = fields("Call Ada", "call", "2030-02-30", None);
    for wrong in [&fax, &never] {
        let refused = s.add(REP, on_lead(s.lead, wrong.clone())).await;
        assert!(refused.is_err(), "{}", wrong.title);
    }
    assert_eq!(s.saved().await, (0, 0, 0));

    // The activity goes with it.
    let refused = s.log(REP, activity(Some(away.lead), None, good())).await;
    assert!(matches!(refused, Err(SalesError::Missing)));
    for wrong in [fax, never] {
        for (lead, deal) in [(Some(s.lead), None), (None, Some(s.deal))] {
            let refused = s.log(REP, activity(lead, deal, wrong.clone())).await;
            assert!(refused.is_err(), "{}", wrong.title);
        }
    }
    let stranger = fields("Call Ada", "call", "2030-01-10", Some(away.user(REP)));
    let refused = s.log(REP, activity(Some(s.lead), None, stranger)).await;
    assert!(matches!(refused, Err(SalesError::Invalid(_))));
    for shop in [&s, &away] {
        assert_eq!(shop.saved().await, (0, 0, 0));
        assert_eq!(shop.next().await, None);
    }

    // The same follow-up without a mistake is saved on both sides.
    ok(s.log(REP, activity(Some(s.lead), None, good())).await, "it");
    assert_eq!(
        (s.saved().await, away.saved().await),
        ((1, 1, 1), (0, 0, 0))
    );
}

#[tokio::test]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn an_assignee_outside_the_project_finishes_it_from_my_tasks() {
    let db = database().await;
    let s = Shop::unused(&db, 8919).await;
    let away = Shop::unused(&db, 8920).await;
    let (store, rep) = (s.work(), s.who(REP));
    let new = |shop: &Shop| {
        shop.both(fields(
            "Visit Ada",
            "todo",
            "2030-01-10",
            Some(shop.user(REP)),
        ))
    };
    let task = ok(s.add(OWNER, new(&s)).await, "it");
    let theirs = ok(away.add(OWNER, new(&away)).await, "theirs");
    let work = work_of(&db, task.id).await.unwrap();
    let their_work = work_of(&db, theirs.id).await.unwrap();

    let row: (String, String, i64, i64, i64, i64) = sqlx::query_as("SELECT title,DATE_FORMAT(due_date,'%Y-%m-%d'),assignee_id,reporter_id,owner_id,workspace_id FROM flow_tasks WHERE id=? AND completed_at IS NULL AND parent_task_id IS NULL")
        .bind(work).fetch_one(&db).await.unwrap();
    let owner = s.user(OWNER);
    assert_eq!(
        row,
        (
            "Visit Ada".into(),
            "2030-01-10".into(),
            rep.user,
            owner,
            owner,
            0
        )
    );
    // Nobody but the assignee has it, also not the same person of the other business.
    assert_eq!(s.my_tasks(REP).await, [work]);
    assert_eq!(away.my_tasks(REP).await, [their_work]);
    for n in [OWNER, ADMIN, OTHER_REP] {
        assert!(s.my_tasks(n).await.is_empty());
    }
    assert!(store.task_writer(rep, work, false).await.unwrap());
    assert!(!store
        .task_writer(s.who(OTHER_REP), work, false)
        .await
        .unwrap());

    store.legacy_status(rep, work, "done").await.unwrap();
    assert!(shown(&db, task.id).await.3);
    assert_eq!((s.next().await, s.calls().await), (None, 0));
    assert!(!shown(&db, theirs.id).await.3);
    assert_eq!(away.next().await.as_deref(), Some("2030-01-10"));

    // Deleting it in CRM removes its empty Work task too.
    let gone = Change::Delete(theirs.id);
    ok(away.crm().task(away.business, owner, gone).await, "removal");
    assert_eq!(away.saved().await, (0, 0, 0));
    assert_eq!(s.saved().await, (1, 1, 0));
}

#[tokio::test]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn a_call_finished_from_my_tasks_is_logged_and_counted_once() {
    let db = database().await;
    let s = Shop::unused(&db, 8921).await;
    let away = Shop::unused(&db, 8922).await;
    for shop in [&s, &away] {
        let rep = format!(
            "UPDATE crm_leads SET assigned_to={} WHERE id={}",
            shop.user(REP),
            shop.lead
        );
        insert(&db, rep).await;
    }
    // Logged by the owner with the next call, which goes to the rep who has the lead.
    let next = |due: &str| fields("Call Ada", "call", due, None);
    let logged = s
        .log(OWNER, activity(Some(s.lead), None, next("2030-01-10")))
        .await;
    let first = ok(logged, "the first call").follow_up.unwrap();
    let theirs = away
        .log(OWNER, activity(Some(away.lead), None, next("2030-01-10")))
        .await;
    let theirs = ok(theirs, "their call").follow_up.unwrap();
    assert_eq!(first.assigned_to, Some(s.user(REP)));
    let mine = s.my_tasks(REP).await;
    assert_eq!(mine, [work_of(&db, first.id).await.unwrap()]);

    let state = |shop: &Shop| {
        let (db, b, lead) = (db.clone(), shop.business, shop.lead);
        async move {
            let attempts = format!("SELECT attempt_count FROM crm_leads WHERE id={lead}");
            let calls: Vec<(i64, String)> = sqlx::query_as(
                "SELECT task_id,outcome FROM crm_touchpoints WHERE business_id=? AND type='call'",
            )
            .bind(b)
            .fetch_all(&db)
            .await
            .unwrap();
            (value::<i32>(&db, attempts).await, calls)
        }
    };
    s.work()
        .legacy_status(s.who(REP), mine[0], "done")
        .await
        .unwrap();
    assert_eq!(state(&s).await, (1, vec![(first.id, String::new())]));

    // How it went, and the call after it.
    let outcome = LogActivityRequest {
        r#type: "call".into(),
        outcome: "connected".into(),
        task_id: Some(first.id),
        ..activity(Some(s.lead), None, next("2030-02-02"))
    };
    let second = ok(s.log(REP, outcome).await, "the outcome")
        .follow_up
        .unwrap();
    assert_eq!(state(&s).await, (1, vec![(first.id, "connected".into())]));
    assert_eq!(s.my_tasks(REP).await.len(), 2);
    let second_work = work_of(&db, second.id).await.unwrap();
    s.work()
        .legacy_status(s.who(REP), second_work, "done")
        .await
        .unwrap();
    let both = vec![(first.id, "connected".into()), (second.id, String::new())];
    assert_eq!(state(&s).await, (2, both));

    assert_eq!(state(&away).await, (0, vec![]));
    assert!(!shown(&db, theirs.id).await.3);
}

#[tokio::test]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn an_old_task_stays_unlinked_and_works_as_before() {
    let db = database().await;
    let s = Shop::unused(&db, 8923).await;
    let away = Shop::unused(&db, 8924).await;
    let (crm, rep) = (s.crm(), s.user(REP));
    let old = insert(&db, format!("INSERT INTO crm_tasks(business_id,owner_id,lead_id,deal_id,title,type,due_date,created_by) VALUES({},1,{},{},'Old','call','2029-05-05',1)", s.business, s.lead, s.deal)).await;
    let new = s.both(fields("New", "call", "2030-01-10", Some(rep)));
    let new = ok(s.add(REP, new).await, "a new one").id;
    let work = work_of(&db, new).await.unwrap();
    // It has no Work task, and neither has the other business.
    let alone = || async {
        assert_eq!(work_of(&db, old).await, None);
        assert_eq!(s.my_tasks(REP).await, [work]);
        assert_eq!(away.saved().await, (0, 0, 0));
    };
    assert_eq!(s.next().await.as_deref(), Some("2029-05-05"));

    let moved = fields("Old, moved", "call", "2029-06-06", Some(rep));
    ok(
        crm.task(s.business, rep, Change::Edit(old, moved)).await,
        "the edit",
    );
    let expected = |done| ("Old, moved".into(), "2029-06-06".into(), Some(rep), done);
    assert_eq!(shown(&db, old).await, expected(false));
    assert_eq!(s.next().await.as_deref(), Some("2029-06-06"));
    alone().await;
    ok(
        crm.task(s.business, rep, Change::Complete(old, true)).await,
        "the tick",
    );
    assert_eq!(shown(&db, old).await, expected(true));
    // A tick alone never logged a call for it.
    assert_eq!(
        (s.calls().await, s.next().await.as_deref()),
        (0, Some("2030-01-10"))
    );
    ok(
        crm.task(s.business, rep, Change::Complete(old, false))
            .await,
        "the untick",
    );
    assert_eq!(s.next().await.as_deref(), Some("2029-06-06"));
    let call = LogActivityRequest {
        r#type: "call".into(),
        outcome: "busy".into(),
        task_id: Some(old),
        follow_up: None,
        ..activity(Some(s.lead), None, Default::default())
    };
    ok(s.log(REP, call).await, "its call");
    assert_eq!(s.calls().await, 1);
    assert_eq!(s.next().await.as_deref(), Some("2030-01-10"));
    alone().await;
    ok(
        crm.task(s.business, rep, Change::Delete(old)).await,
        "the removal",
    );
    assert_eq!(
        (s.count("crm_tasks", old).await, s.saved().await),
        (0, (1, 1, 1))
    );
    assert!(!shown(&db, new).await.3);
}

#[tokio::test]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn a_new_follow_up_waits_for_the_status_before_it_locks_its_lead_or_deal() {
    let db = database().await;
    let s = Shop::unused(&db, 8925).await;
    let away = Shop::unused(&db, 8926).await;
    let next = || fields("Call Ada", "call", "2030-01-10", None);
    let first = ok(s.add(REP, s.both(next())).await, "the first");
    let work = work_of(&db, first.id).await.unwrap();
    let project = format!("SELECT project_id FROM flow_tasks WHERE id={work}");
    let project: i64 = value(&db, project).await;
    ok(away.add(REP, away.both(next())).await, "their first");
    let finishing = LogActivityRequest {
        r#type: "call".into(),
        outcome: "busy".into(),
        task_id: Some(first.id),
        ..activity(Some(s.lead), None, next())
    };
    for (what, change) in [
        ("a task", Err(s.both(next()))),
        (
            "a touch on a lead",
            Ok(activity(Some(s.lead), None, next())),
        ),
        (
            "a touch on a deal",
            Ok(activity(None, Some(s.deal), next())),
        ),
        ("a finished call", Ok(finishing)),
    ] {
        // Somebody changes the statuses, which then locks the tasks, leads and deals in them.
        let mut other = db.begin().await.unwrap();
        sqlx::query("SELECT id FROM flow_statuses WHERE project_id=? FOR UPDATE")
            .bind(project)
            .fetch_all(&mut *other)
            .await
            .unwrap();
        let (crm, b, user) = (s.crm(), s.business, s.user(REP));
        let saving = tokio::spawn(async move {
            match change {
                Ok(a) => crm.log(b, user, a, AT).await.map(|_| ()),
                Err(t) => crm.task(b, user, Change::Create(t)).await.map(|_| ()),
            }
        });
        waits(&db, &saving).await;
        // The other business does not wait for it.
        ok(away.add(REP, away.both(next())).await, "theirs");
        for (table, id) in [
            ("flow_tasks", work),
            ("crm_leads", s.lead),
            ("crm_deals", s.deal),
            ("crm_tasks", first.id),
        ] {
            let lock = format!("SELECT id FROM {table} WHERE id={id} FOR UPDATE NOWAIT");
            let free = sqlx::query(sqlx::AssertSqlSafe(lock.as_str()))
                .fetch_one(&mut *other)
                .await;
            assert!(free.is_ok(), "{what} holds {table}");
        }
        other.commit().await.unwrap();
        ok(saving.await.unwrap(), what);
    }
    assert_eq!((s.saved().await.0, s.saved().await.1), (5, 5));
}

#[tokio::test]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn an_open_follow_up_never_lands_in_a_status_that_was_just_closed() {
    let db = database().await;
    let s = Shop::unused(&db, 8961).await;
    let away = Shop::unused(&db, 8962).await;
    let next = || fields("Call Ada", "todo", "2030-01-10", None);
    let first = ok(s.add(REP, s.both(next())).await, "the first").id;
    ok(away.add(REP, away.both(next())).await, "their first");
    let work = work_of(&db, first).await.unwrap();
    let project = format!("SELECT project_id FROM flow_tasks WHERE id={work}");
    let start = s.status(value(&db, project).await, "To Do").await;
    let (b, user) = (s.business, s.user(REP));
    let finish = Change::Complete(first, true);
    ok(s.crm().task(b, user, finish).await, "finishing it");
    for (what, change) in [
        ("a new one", Change::Create(s.both(next()))),
        ("a reopened one", Change::Complete(first, false)),
    ] {
        // Somebody turns the status where tasks start into a closed one.
        let mut other = db.begin().await.unwrap();
        sqlx::query("UPDATE flow_statuses SET bucket='done',legacy_status='done' WHERE id=?")
            .bind(start)
            .execute(&mut *other)
            .await
            .unwrap();
        let crm = s.crm();
        let saving = tokio::spawn(async move { crm.task(b, user, change).await });
        waits(&db, &saving).await;
        ok(away.add(REP, away.both(next())).await, "theirs");
        other.commit().await.unwrap();
        ok(saving.await.unwrap(), what);
        let closed = "SELECT COUNT(*) FROM flow_tasks t LEFT JOIN flow_statuses s ON s.id=t.status_id
            WHERE t.completed_at IS NULL AND COALESCE(s.bucket,t.status) IN ('done','cancelled') AND t.business_id=";
        assert_eq!(value::<i64>(&db, format!("{closed}{b}")).await, 0, "{what}");
        let open = format!(
            "UPDATE flow_statuses SET bucket='active',legacy_status='todo' WHERE id={start}"
        );
        sqlx::query(sqlx::AssertSqlSafe(open.as_str()))
            .execute(&db)
            .await
            .unwrap();
    }
    assert!(!shown(&db, first).await.3);
    let theirs = "SELECT COUNT(*) FROM flow_tasks t JOIN flow_statuses s ON s.id=t.status_id WHERE s.name='To Do' AND t.business_id=8962";
    assert_eq!(value::<i64>(&db, theirs.into()).await, 3);
}

#[tokio::test]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn a_follow_up_goes_to_who_has_the_lead_when_it_is_saved() {
    let db = database().await;
    let s = Shop::unused(&db, 8927).await;
    let give = |n: i64| {
        let rep = s.user(n);
        format!("UPDATE crm_leads SET assigned_to={rep} WHERE id={}", s.lead)
    };
    insert(&db, give(REP)).await;
    let mut other = db.begin().await.unwrap();
    sqlx::query(sqlx::AssertSqlSafe(give(OTHER_REP)))
        .execute(&mut *other)
        .await
        .unwrap();
    let (crm, b, user) = (s.crm(), s.business, s.user(OWNER));
    let a = activity(
        Some(s.lead),
        None,
        fields("Call Ada", "call", "2030-01-10", None),
    );
    let saving = tokio::spawn(async move { crm.log(b, user, a, AT).await });
    waits(&db, &saving).await;
    other.commit().await.unwrap();
    let task = ok(saving.await.unwrap(), "it").follow_up.unwrap();
    assert_eq!(task.assigned_to, Some(s.user(OTHER_REP)));
    assert_eq!(
        s.my_tasks(OTHER_REP).await,
        [work_of(&db, task.id).await.unwrap()]
    );
    assert!(s.my_tasks(REP).await.is_empty());
}
