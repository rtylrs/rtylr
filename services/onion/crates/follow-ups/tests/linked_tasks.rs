//! A CRM follow-up and its Work task stay the same, whichever side changes. Links are created by
//! hand here: nothing in the product creates them yet.
use onion_crm_sales::{
    application::Repository,
    domain::{work::Change, SalesError},
    infrastructure::SqlSales,
};
use onion_flow_workspaces::{
    domain::{
        cycles::Decision,
        fields::Error as TaskError,
        statuses::{defaults, Error as StatusError},
        Caller, LabelChange,
    },
    infrastructure::Store,
};
use sqlx::MySqlPool;
use std::collections::BTreeSet;
use voxie_contracts::contracts::{
    crm::sales::v1::types::SalesTaskFields,
    flow::{project::v2::types::UpdateProjectBody, task::v2::types::UpdateTaskBody},
};

const OWNER: i64 = 1;
const ADMIN: i64 = 2;
const REP: i64 = 3;
const OTHER_REP: i64 = 4;

struct Shop {
    db: MySqlPool,
    business: i64,
    /// The project that holds the follow-ups.
    project: i64,
    lead: i64,
    deal: i64,
}

async fn database() -> MySqlPool {
    MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").expect("ONION_TEST_DATABASE_URL"))
        .await
        .unwrap()
}

async fn insert(db: &MySqlPool, sql: String) -> i64 {
    sqlx::query(&sql)
        .execute(db)
        .await
        .unwrap()
        .last_insert_id() as i64
}

async fn value<T>(db: &MySqlPool, sql: String) -> T
where
    T: for<'r> sqlx::Decode<'r, sqlx::MySql> + sqlx::Type<sqlx::MySql> + Send + Unpin,
{
    sqlx::query_scalar(&sql).fetch_one(db).await.unwrap()
}

impl Shop {
    /// A business with an owner, an admin and two reps, one lead with a deal, and an empty
    /// follow-ups project without members.
    async fn open(db: &MySqlPool, business: i64) -> Shop {
        for table in [
            "crm_tasks",
            "crm_touchpoints",
            "crm_deals",
            "crm_leads",
            "flow_tasks",
            "flow_statuses",
            "flow_projects",
            "flow_workspaces",
            "flow_cycles",
            "flow_time_logs",
            "flow_task_attachments",
            "flow_labels",
            "flow_cycle_carryovers",
            "authorization_business_members",
        ] {
            sqlx::query(&format!("DELETE FROM {table} WHERE business_id={business}"))
                .execute(db)
                .await
                .unwrap();
        }
        let user = |n: i64| business * 100 + n;
        sqlx::raw_sql(&format!(
            "DELETE FROM user_provisioning_states WHERE user_id BETWEEN {business}00 AND {business}99;
             DELETE FROM flow_project_members WHERE user_id BETWEEN {business}00 AND {business}99;
             DELETE FROM users WHERE id BETWEEN {business}00 AND {business}99;
             DELETE FROM businesses WHERE id={business};
             INSERT INTO businesses(id,name,owner_id) VALUES({business},'Follow {business}',{});",
            user(OWNER)
        ))
        .execute(db)
        .await
        .unwrap();
        for n in [OWNER, ADMIN, REP, OTHER_REP] {
            let id = user(n);
            insert(db, format!("INSERT INTO users(id,email,full_name,password_hash) VALUES({id},'{id}@follow.test','P{n}','x')")).await;
            insert(db, format!("INSERT INTO user_provisioning_states(user_id,business_id,mode,state) VALUES({id},{business},'invitation','active')")).await;
            if n != OWNER {
                let kind = if n == ADMIN { "admin" } else { "member" };
                insert(db, format!("INSERT INTO authorization_business_members(business_id,user_id,member_type,status) VALUES({business},{id},'{kind}','active')")).await;
            }
        }
        let owner = user(OWNER);
        let workspace = insert(db, format!("INSERT INTO flow_workspaces(owner_id,business_id,name,created_by) VALUES({owner},{business},'CRM',{owner})")).await;
        let project = insert(db, format!("INSERT INTO flow_projects(workspace_id,owner_id,business_id,name,created_by,system_key) VALUES({workspace},{owner},{business},'CRM follow-ups',{owner},'crm_follow_ups')")).await;
        let mut shop = Shop {
            db: db.clone(),
            business,
            project,
            lead: 0,
            deal: 0,
        };
        shop.statuses(project).await;
        shop.lead = insert(db, format!("INSERT INTO crm_leads(business_id,owner_id,first_name,company_name,status) VALUES({business},{owner},'Ada','Beans','new')")).await;
        shop.deal = insert(db, format!("INSERT INTO crm_deals(business_id,owner_id,title,pipeline_id,stage_id) VALUES({business},{owner},'Machine',1,1)")).await;
        shop
    }
    fn user(&self, n: i64) -> i64 {
        self.business * 100 + n
    }
    fn who(&self, n: i64) -> Caller {
        Caller {
            business: self.business,
            user: self.user(n),
            admin: matches!(n, OWNER | ADMIN),
            team: matches!(n, OWNER | ADMIN),
        }
    }
    fn work(&self) -> Store {
        Store(self.db.clone())
    }
    fn crm(&self) -> SqlSales {
        SqlSales(self.db.clone())
    }
    async fn statuses(&self, project: i64) {
        for s in defaults() {
            insert(&self.db, format!("INSERT INTO flow_statuses(business_id,project_id,name,bucket,legacy_status,color,sort_order,is_default,created_by) VALUES({},{project},'{}','{}','{}','#fff',{},{},1)",
                self.business, s.name, s.bucket, s.legacy_status, s.sort_order, s.name == "To Do")).await;
        }
    }
    async fn status(&self, project: i64, name: &str) -> i64 {
        value(
            &self.db,
            format!("SELECT id FROM flow_statuses WHERE project_id={project} AND name='{name}'"),
        )
        .await
    }
    /// An open Work task for REP, due 2030-01-10.
    async fn task(&self, project: i64) -> i64 {
        let todo = self.status(project, "To Do").await;
        insert(&self.db, format!("INSERT INTO flow_tasks(project_id,workspace_id,owner_id,business_id,title,assignee_id,reporter_id,due_date,status,status_id,section_id)
            SELECT id,workspace_id,owner_id,business_id,'Call Ada',{},owner_id,'2030-01-10','todo',{todo},{todo} FROM flow_projects WHERE id={project}", self.user(REP))).await
    }
    /// The CRM task of a Work task, on the lead and the deal.
    async fn link(&self, work: i64, kind: &str) -> i64 {
        let id = insert(&self.db, format!("INSERT INTO crm_tasks(business_id,owner_id,lead_id,deal_id,title,type,due_date,assigned_to,created_by,flow_task_id)
            VALUES({},{},{},{},'Call Ada','{kind}','2030-01-10',{},{},{work})", self.business, self.user(OWNER), self.lead, self.deal, self.user(REP), self.user(OWNER))).await;
        self.set_next("'2030-01-10'").await;
        id
    }
    async fn set_next(&self, date: &str) {
        for (table, id) in [("crm_leads", self.lead), ("crm_deals", self.deal)] {
            sqlx::query(&format!(
                "UPDATE {table} SET next_follow_up={date} WHERE id={id}"
            ))
            .execute(&self.db)
            .await
            .unwrap();
        }
    }
    async fn follow_up(&self, kind: &str) -> (i64, i64) {
        let work = self.task(self.project).await;
        (work, self.link(work, kind).await)
    }
    /// The next follow-up of the lead and the deal, which always have the same tasks here.
    async fn next(&self) -> Option<String> {
        let sql = |table: &str, id: i64| {
            format!("SELECT DATE_FORMAT(next_follow_up,'%Y-%m-%d') FROM {table} WHERE id={id}")
        };
        let lead: Option<String> = value(&self.db, sql("crm_leads", self.lead)).await;
        let deal: Option<String> = value(&self.db, sql("crm_deals", self.deal)).await;
        assert_eq!(lead, deal);
        lead
    }
    async fn calls(&self) -> i64 {
        value(
            &self.db,
            format!(
                "SELECT COUNT(*) FROM crm_touchpoints WHERE business_id={} AND type='call'",
                self.business
            ),
        )
        .await
    }
    async fn count(&self, table: &str, id: i64) -> i64 {
        value(
            &self.db,
            format!("SELECT COUNT(*) FROM {table} WHERE id={id}"),
        )
        .await
    }
    async fn edit(
        &self,
        n: i64,
        work: i64,
        project: i64,
        body: UpdateTaskBody,
    ) -> Result<(), TaskError> {
        self.work()
            .edit_task(self.who(n), work, project, &body, false)
            .await
    }
}

/// Title, due date, assignee and whether it is done, as CRM reads them.
type Shown = (String, String, Option<i64>, bool);
async fn shown(db: &MySqlPool, id: i64) -> Shown {
    sqlx::query_as(&format!("SELECT title,DATE_FORMAT(due_date,'%Y-%m-%d'),assigned_to,completed_at IS NOT NULL FROM crm_tasks WHERE id={id}"))
        .fetch_one(db)
        .await
        .unwrap()
}

fn fields(title: &str, kind: &str, due: &str, assigned_to: Option<i64>) -> SalesTaskFields {
    SalesTaskFields {
        title: title.into(),
        r#type: kind.into(),
        due_date: due.into(),
        assigned_to,
        ..Default::default()
    }
}

#[tokio::test]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn every_work_change_reaches_the_crm_task_and_its_next_date() {
    let db = database().await;
    let s = Shop::open(&db, 8841).await;
    let (store, owner) = (s.work(), s.who(OWNER));
    let (work, crm) = s.follow_up("todo").await;
    let due = Some("2030-01-10".to_string());
    let done = |id| shown(&db, id);

    // Moving it to a status, by id, by name and on the board.
    let closed = s.status(s.project, "Done").await;
    let doing = s.status(s.project, "In Progress").await;
    store.set_status(owner, work, closed).await.unwrap();
    assert!(done(crm).await.3);
    assert_eq!(s.next().await, None);
    store
        .legacy_status(owner, work, "in_progress")
        .await
        .unwrap();
    assert!(!done(crm).await.3);
    assert_eq!(s.next().await, due);
    store.legacy_status(owner, work, "cancelled").await.unwrap();
    assert!(done(crm).await.3);
    assert_eq!(s.next().await, None);
    store.move_card(owner, work, doing, &[work]).await.unwrap();
    assert!(!done(crm).await.3);
    assert_eq!(s.next().await, due);

    // Editing it.
    let body = UpdateTaskBody {
        title: "Call Ada again".into(),
        due_date: Some("2030-02-20".into()),
        assignee_id: Some(s.user(OTHER_REP)),
        ..Default::default()
    };
    s.edit(OWNER, work, s.project, body).await.unwrap();
    let expected = (
        "Call Ada again".into(),
        "2030-02-20".into(),
        Some(s.user(OTHER_REP)),
        false,
    );
    assert_eq!(shown(&db, crm).await, expected);
    assert_eq!(s.next().await.as_deref(), Some("2030-02-20"));
    let body = UpdateTaskBody {
        assignee_id: Some(0),
        ..Default::default()
    };
    s.edit(OWNER, work, s.project, body).await.unwrap();
    assert_eq!(shown(&db, crm).await.2, None);

    // Removing its status, and changing what a status means.
    store.delete_status(owner, doing, closed).await.unwrap();
    assert!(done(crm).await.3);
    assert_eq!(s.next().await, None);
    let mut item = defaults().remove(4);
    (item.bucket, item.legacy_status) = ("active".into(), "in_progress".into());
    store
        .save_status(owner, 0, Some(closed), item, false)
        .await
        .unwrap();
    assert!(!done(crm).await.3);
    assert_eq!(s.next().await.as_deref(), Some("2030-02-20"));

    // Closing a cycle that still has it.
    let day = |d| sqlx::types::chrono::NaiveDate::from_ymd_opt(2030, 1, d).unwrap();
    let cycle = store
        .create_cycle(
            owner,
            0,
            Some(s.project),
            "Week".into(),
            String::new(),
            (day(1), day(8)),
        )
        .await
        .unwrap()
        .id;
    insert(
        &db,
        format!(
            "INSERT INTO flow_cycle_tasks(cycle_id,task_id,sort_rank) VALUES({cycle},{work},1)"
        ),
    )
    .await;
    let cancel = Decision {
        task_id: work,
        decision: "cancel".into(),
        to_cycle_id: 0,
    };
    store
        .complete_cycle(owner, cycle, vec![cancel])
        .await
        .unwrap();
    assert!(done(crm).await.3);
    assert_eq!(s.next().await, None);

    // Deleting it.
    let (work, crm) = s.follow_up("todo").await;
    store.delete_task(s.business, work).await.unwrap();
    assert_eq!(s.count("crm_tasks", crm).await, 0);
    assert_eq!(s.next().await, None);

    // Purging the project it is in, which only an ordinary project allows.
    let board = insert(&db, format!("INSERT INTO flow_projects(workspace_id,owner_id,business_id,name,created_by) VALUES(0,{0},{1},'Board',{0})", owner.user, s.business)).await;
    s.statuses(board).await;
    let crm = s.link(s.task(board).await, "todo").await;
    store
        .archive_project(s.business, board, false)
        .await
        .unwrap();
    store.purge_project(owner, board).await.unwrap();
    assert_eq!(s.count("crm_tasks", crm).await, 0);
    assert_eq!(s.next().await, None);
}

#[tokio::test]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn a_change_never_reaches_another_business() {
    let db = database().await;
    let a = Shop::open(&db, 8843).await;
    let b = Shop::open(&db, 8844).await;
    let (own_work, own) = b.follow_up("call").await;
    // A task of the first business that a row of the second one points at.
    let work = a.task(a.project).await;
    let forged = b.link(work, "call").await;
    let untouched = shown(&db, forged).await;
    let (store, owner) = (a.work(), a.who(OWNER));

    store.legacy_status(owner, work, "done").await.unwrap();
    let body = UpdateTaskBody {
        title: "Taken over".into(),
        due_date: Some("2031-01-01".into()),
        ..Default::default()
    };
    a.edit(OWNER, work, a.project, body).await.unwrap();
    // Not a follow-up of this business, so its due date can go.
    let body = UpdateTaskBody {
        due_date: Some(String::new()),
        ..Default::default()
    };
    a.edit(OWNER, work, a.project, body).await.unwrap();
    assert_eq!(shown(&db, forged).await, untouched);
    assert_eq!(b.next().await.as_deref(), Some("2030-01-10"));
    assert_eq!((a.calls().await, b.calls().await), (0, 0));

    // From the second business the forged link counts as no link.
    let title = |id| format!("SELECT title FROM flow_tasks WHERE id={id}");
    let edited = fields("Mine", "call", "2030-03-03", None);
    b.crm()
        .task(b.business, b.user(OWNER), Change::Edit(forged, edited))
        .await
        .unwrap();
    b.crm()
        .task(b.business, b.user(OWNER), Change::Complete(forged, true))
        .await
        .unwrap();
    assert_eq!(
        shown(&db, forged).await,
        ("Mine".into(), "2030-03-03".into(), None, true)
    );
    assert_eq!(value::<String>(&db, title(work)).await, "Taken over");
    assert_eq!(b.calls().await, 0);
    b.crm()
        .task(b.business, b.user(OWNER), Change::Delete(forged))
        .await
        .unwrap();
    assert_eq!(a.count("flow_tasks", work).await, 1);

    // One business cannot reach the other's rows by id either.
    let theirs = a
        .crm()
        .task(a.business, a.user(OWNER), Change::Complete(own, true))
        .await;
    assert!(matches!(theirs, Err(SalesError::MissingTask)));
    assert!(store.legacy_status(owner, own_work, "done").await.is_err());
    assert_eq!(store.delete_task(a.business, own_work).await.unwrap(), 0);

    // Deleting this business's lead and deal leaves a task they point at in the other one.
    let forged = b.link(work, "call").await;
    b.crm().remove(b.business, &[b.lead], true).await.unwrap();
    assert_eq!(b.count("crm_tasks", forged).await, 0);
    assert_eq!(b.count("flow_tasks", own_work).await, 0);
    assert_eq!(a.count("flow_tasks", work).await, 1);
}

#[tokio::test]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn a_finished_call_is_logged_once_from_either_side() {
    let db = database().await;
    let s = Shop::open(&db, 8845).await;
    let (store, rep, crm) = (s.work(), s.who(REP), s.crm());
    let (work, id) = s.follow_up("call").await;

    store.legacy_status(rep, work, "cancelled").await.unwrap();
    assert_eq!(s.calls().await, 0);
    // Cancelled yesterday, then done after all.
    sqlx::query(&format!(
        "UPDATE crm_tasks SET completed_at=NOW()-INTERVAL 1 DAY WHERE id={id}"
    ))
    .execute(&db)
    .await
    .unwrap();
    store.legacy_status(rep, work, "done").await.unwrap();
    assert_eq!(s.calls().await, 1);
    let logged = sqlx::query_as::<_, (Option<i64>, Option<i64>, String, i64, Option<i64>)>(
        "SELECT lead_id,deal_id,outcome,created_by,task_id FROM crm_touchpoints WHERE business_id=?",
    )
    .bind(s.business)
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(
        logged,
        (
            Some(s.lead),
            Some(s.deal),
            String::new(),
            rep.user,
            Some(id)
        )
    );
    // The lead shows the call the way a logged one does.
    let lead = format!("SELECT CONCAT(status,' ',attempt_count,' ',last_activity_at IS NOT NULL) FROM crm_leads WHERE id={}", s.lead);
    assert_eq!(value::<String>(&db, lead.clone()).await, "attempting 1 1");

    // Reopening keeps it, and finishing again on either side adds none.
    store.legacy_status(rep, work, "todo").await.unwrap();
    assert_eq!(s.calls().await, 1);
    crm.task(s.business, rep.user, Change::Complete(id, true))
        .await
        .unwrap();
    store.legacy_status(rep, work, "todo").await.unwrap();
    store.legacy_status(rep, work, "done").await.unwrap();
    assert_eq!(s.calls().await, 1);
    assert_eq!(value::<String>(&db, lead).await, "attempting 1 1");

    // Finished in CRM first.
    let (work, id) = s.follow_up("call").await;
    crm.task(s.business, rep.user, Change::Complete(id, true))
        .await
        .unwrap();
    store.legacy_status(rep, work, "todo").await.unwrap();
    store.legacy_status(rep, work, "done").await.unwrap();
    assert_eq!(s.calls().await, 2);

    // A task that was done before it was linked is history: editing it logs nothing.
    let (work, id) = s.follow_up("call").await;
    sqlx::raw_sql(&format!("UPDATE flow_tasks SET status='done',status_id=NULL,completed_at='2029-01-01' WHERE id={work};
        UPDATE crm_tasks SET completed_at='2029-01-01' WHERE id={id};"))
        .execute(&db)
        .await
        .unwrap();
    let body = UpdateTaskBody {
        title: "Old call".into(),
        ..Default::default()
    };
    s.edit(REP, work, s.project, body).await.unwrap();
    // Neither do other kinds of task, nor a CRM task without a Work task, as before.
    let (other, _) = s.follow_up("email").await;
    store.legacy_status(rep, other, "done").await.unwrap();
    let plain = insert(&db, format!("INSERT INTO crm_tasks(business_id,owner_id,lead_id,title,type,due_date,created_by) VALUES({},1,{},'Plain','call','2030-01-01',1)", s.business, s.lead)).await;
    crm.task(s.business, rep.user, Change::Complete(plain, true))
        .await
        .unwrap();
    assert!(shown(&db, plain).await.3);
    assert_eq!(s.calls().await, 2);
}

#[tokio::test]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn crm_changes_reach_the_work_task() {
    let db = database().await;
    let s = Shop::open(&db, 8846).await;
    let (crm, actor) = (s.crm(), s.user(OWNER));
    let (work, id) = s.follow_up("todo").await;
    let task = || async {
        sqlx::query_as::<_, (String, String, Option<i64>, String, Option<i64>, bool)>(&format!(
            "SELECT title,DATE_FORMAT(due_date,'%Y-%m-%d'),assignee_id,status,status_id,completed_at IS NOT NULL FROM flow_tasks WHERE id={work}"
        ))
        .fetch_one(&db)
        .await
        .unwrap()
    };
    let (todo, closed) = (
        s.status(s.project, "To Do").await,
        s.status(s.project, "Done").await,
    );

    let edit = fields("Visit Ada", "meeting", "2030-04-04", None);
    let saved = crm
        .task(s.business, actor, Change::Edit(id, edit))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        (
            saved.title.as_str(),
            saved.r#type.as_str(),
            saved.due_date.as_str()
        ),
        ("Visit Ada", "meeting", "2030-04-04")
    );
    assert_eq!(
        task().await,
        (
            "Visit Ada".into(),
            "2030-04-04".into(),
            None,
            "todo".into(),
            Some(todo),
            false
        )
    );
    assert_eq!(s.next().await.as_deref(), Some("2030-04-04"));

    let saved = crm
        .task(s.business, actor, Change::Complete(id, true))
        .await
        .unwrap()
        .unwrap();
    assert!(saved.completed_at.is_some());
    let (_, _, _, status, column, completed) = task().await;
    assert_eq!(
        (status.as_str(), column, completed),
        ("done", Some(closed), true)
    );
    assert_eq!(s.next().await, None);
    let saved = crm
        .task(s.business, actor, Change::Complete(id, false))
        .await
        .unwrap()
        .unwrap();
    assert!(saved.completed_at.is_none());
    let (_, _, _, status, column, completed) = task().await;
    assert_eq!(
        (status.as_str(), column, completed),
        ("todo", Some(todo), false)
    );

    // CRM shows 255 characters. Saving another field there keeps the rest of a longer title.
    let long = "a".repeat(400);
    let body = UpdateTaskBody {
        title: long.clone(),
        ..Default::default()
    };
    s.edit(OWNER, work, s.project, body).await.unwrap();
    let short = shown(&db, id).await.0;
    assert_eq!(short.len(), 255);
    crm.task(
        s.business,
        actor,
        Change::Edit(id, fields(&short, "todo", "2030-05-05", None)),
    )
    .await
    .unwrap();
    assert_eq!(
        (task().await.0, task().await.1),
        (long, "2030-05-05".into())
    );

    crm.task(s.business, actor, Change::Delete(id))
        .await
        .unwrap();
    assert_eq!(
        (
            s.count("crm_tasks", id).await,
            s.count("flow_tasks", work).await
        ),
        (0, 0)
    );
    assert_eq!(s.next().await, None);
}

#[tokio::test]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn deleting_in_crm_keeps_work_people_did() {
    let db = database().await;
    for from in ["task", "lead", "deal"] {
        let s = Shop::open(&db, 8847).await;
        let mut tasks = vec![];
        for _ in 0..10 {
            tasks.push(s.follow_up("todo").await);
        }
        let (b, user) = (s.business, s.user(REP));
        let id = |n: usize| tasks[n].0;
        insert(&db, format!("INSERT INTO flow_time_logs(owner_id,business_id,task_id,user_id,duration_minutes) VALUES({user},{b},{},{user},30)", id(1))).await;
        insert(&db, format!("INSERT INTO flow_task_comments(task_id,user_id,content) VALUES({},{user},'Rang twice')", id(2))).await;
        insert(&db, format!("INSERT INTO flow_task_attachments(task_id,owner_id,business_id,name,url,uploaded_by) VALUES({},{user},{b},'Quote','/f',{user})", id(3))).await;
        insert(&db, format!("INSERT INTO hr_time_entries(owner_id,business_id,employee_id,date,task_id,duration_minutes,logged_by,source) VALUES({b},{b},{user},'2030-01-01',{},15,{user},'flow')", id(4))).await;
        let sub = s.task(s.project).await;
        sqlx::query(&format!(
            "UPDATE flow_tasks SET parent_task_id={} WHERE id={sub}",
            id(5)
        ))
        .execute(&db)
        .await
        .unwrap();
        insert(&db, format!("INSERT INTO flow_task_links(business_id,task_id,kind,ref,url,added_by) VALUES({b},{},'pr','a/b#1','/pr',{user})", id(6))).await;
        insert(&db, format!("INSERT INTO flow_task_field_values(business_id,task_id,field_id,value_text) VALUES({b},{},1,'Large')", id(9))).await;
        for (n, column) in [(7, "description"), (8, "decision_note")] {
            sqlx::query(&format!(
                "UPDATE flow_tasks SET {column}='Asked for a quote' WHERE id={}",
                id(n)
            ))
            .execute(&db)
            .await
            .unwrap();
        }
        match from {
            "deal" => s.crm().delete_deal(b, s.deal).await.unwrap(),
            "lead" => {
                s.crm().remove(b, &[s.lead], true).await.unwrap();
            }
            _ => {
                for (_, crm) in &tasks {
                    let gone = Change::Delete(*crm);
                    s.crm().task(b, user, gone).await.unwrap();
                }
            }
        }
        let mut left = vec![];
        for (work, crm) in &tasks {
            assert_eq!(s.count("crm_tasks", *crm).await, 0);
            left.push(s.count("flow_tasks", *work).await);
        }
        assert_eq!(left, [0, 1, 1, 1, 1, 1, 1, 1, 1, 1], "{from}");
        // What stays is still its assignee's to finish.
        assert!(s.work().task_visible(s.who(REP), id(1)).await);
        s.work()
            .legacy_status(s.who(REP), id(1), "done")
            .await
            .unwrap();
        sqlx::query(&format!(
            "DELETE FROM hr_time_entries WHERE business_id={b}"
        ))
        .execute(&db)
        .await
        .unwrap();
    }
}

#[tokio::test]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn only_the_assignee_and_team_managers_open_a_follow_up() {
    let db = database().await;
    let s = Shop::open(&db, 8848).await;
    let store = s.work();
    let (work, _) = s.follow_up("todo").await;
    let people = [OWNER, ADMIN, REP, OTHER_REP];
    let everyone: BTreeSet<_> = people.iter().map(|n| s.user(*n)).collect();
    for (n, sees) in people.into_iter().zip([true, true, true, false]) {
        let who = s.who(n);
        assert_eq!(store.task_visible(who, work).await, sees, "{n} sees");
        assert_eq!(
            store.task_writer(who, work, false).await.unwrap(),
            sees,
            "{n} edits"
        );
        assert_eq!(
            store.legacy_status(who, work, "in_progress").await.is_ok(),
            sees,
            "{n} moves"
        );
        let labels = store
            .set_labels(s.business, who.user, work, who.admin, &[])
            .await
            .unwrap();
        assert_eq!(matches!(labels, LabelChange::Denied), !sees, "{n} labels");
    }
    let rep = s.who(REP);
    let label = insert(
        &db,
        format!(
            "INSERT INTO flow_labels(workspace_id,business_id,name) VALUES(0,{},'Warm')",
            s.business
        ),
    )
    .await;
    let labelled = store
        .set_labels(s.business, rep.user, work, false, &[label])
        .await
        .unwrap();
    assert_eq!(labelled, LabelChange::Updated(Some(rep.user)));
    assert!(store.task_member(rep, work).await.unwrap());
    assert!(!store.task_member(s.who(OTHER_REP), work).await.unwrap());
    // Deleting it still takes a project admin, and the project itself stays closed.
    assert!(!store.task_writer(rep, work, true).await.unwrap());
    assert!(!store.project_writer(rep, s.project, false).await.unwrap());
    let audience = store
        .task_audience(s.business, &everyone, work)
        .await
        .unwrap();
    assert!(audience.readers.contains(&rep.user) && !audience.readers.contains(&s.user(OTHER_REP)));
    // Time the assignee logs counts on the task.
    store.add_log(rep, work, 90, "").await.unwrap();
    assert_eq!(
        value::<String>(
            &db,
            format!("SELECT CAST(actual_hours AS CHAR) FROM flow_tasks WHERE id={work}")
        )
        .await,
        "1.50"
    );

    // Handing it over moves the access with it and makes nobody a project member.
    let body = UpdateTaskBody {
        assignee_id: Some(s.user(OTHER_REP)),
        ..Default::default()
    };
    s.edit(REP, work, s.project, body).await.unwrap();
    assert!(!store.task_visible(rep, work).await);
    assert!(store.legacy_status(rep, work, "done").await.is_err());
    assert!(store.task_visible(s.who(OTHER_REP), work).await);
    let members = format!(
        "SELECT COUNT(*) FROM flow_project_members WHERE project_id={}",
        s.project
    );
    assert_eq!(value::<i64>(&db, members).await, 0);

    // In another business the same person has no access to it.
    let away = Shop::open(&db, 8849).await;
    let visitor = Caller {
        business: away.business,
        ..s.who(OTHER_REP)
    };
    assert!(!store.task_visible(visitor, work).await);
    assert!(!store.task_writer(visitor, work, false).await.unwrap());

    // An ordinary project does not open to an assignee who is not a member.
    sqlx::query(&format!(
        "UPDATE flow_projects SET system_key=NULL WHERE id={}",
        s.project
    ))
    .execute(&db)
    .await
    .unwrap();
    assert!(!store.task_visible(s.who(OTHER_REP), work).await);
    assert!(!store
        .task_writer(s.who(OTHER_REP), work, false)
        .await
        .unwrap());
}

#[tokio::test]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn a_follow_up_keeps_its_due_date_and_its_project() {
    let db = database().await;
    let s = Shop::open(&db, 8850).await;
    let (store, owner) = (s.work(), s.who(OWNER));
    let (work, crm) = s.follow_up("todo").await;
    let no_date = || UpdateTaskBody {
        due_date: Some(String::new()),
        ..Default::default()
    };
    assert!(matches!(
        s.edit(OWNER, work, s.project, no_date()).await,
        Err(TaskError::Invalid(_))
    ));
    assert_eq!(shown(&db, crm).await.1, "2030-01-10");
    let plain = s.task(s.project).await;
    s.edit(OWNER, plain, s.project, no_date()).await.unwrap();

    let archived = UpdateProjectBody {
        name: "CRM follow-ups".into(),
        status: "Archived".into(),
        ..Default::default()
    };
    for refused in [
        store.archive_project(s.business, s.project, false).await,
        store.update_project(s.business, s.project, &archived).await,
        store.purge_project(owner, s.project).await.map(|_| ()),
    ] {
        assert!(matches!(refused, Err(StatusError::Conflict(m)) if m.contains("CRM follow-ups")));
    }
    // Even once it is in the bin some other way.
    sqlx::query(&format!(
        "UPDATE flow_projects SET archived_at=NOW() WHERE id={}",
        s.project
    ))
    .execute(&db)
    .await
    .unwrap();
    assert!(store.purge_project(owner, s.project).await.is_err());
    assert_eq!(s.count("flow_tasks", work).await, 1);

    // One follow-ups project per business.
    let second = sqlx::query(&format!("INSERT INTO flow_projects(workspace_id,owner_id,business_id,name,created_by,system_key) VALUES(0,1,{},'Again',1,'crm_follow_ups')", s.business)).execute(&db).await;
    assert!(second.is_err());
}

#[tokio::test]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn follow_ups_are_left_out_of_what_work_delivers() {
    let db = database().await;
    let s = Shop::open(&db, 8851).await;
    let away = Shop::open(&db, 8908).await;
    let (store, rep) = (s.work(), s.user(REP));
    let mut boards = vec![];
    for (shop, days) in [(&s, 2), (&away, 9)] {
        let b = shop.business;
        let board = insert(&db, format!("INSERT INTO flow_projects(workspace_id,owner_id,business_id,name,created_by) VALUES(0,1,{b},'Board',1)")).await;
        boards.push(board);
        for (project, days) in [(board, days), (shop.project, 40)] {
            for (status, done) in [
                ("done", "UTC_TIMESTAMP()"),
                ("in_progress", "NULL"),
                ("todo", "NULL"),
            ] {
                insert(&db, format!("INSERT INTO flow_tasks(project_id,workspace_id,owner_id,business_id,title,reporter_id,assignee_id,status,due_date,created_at,completed_at)
                    VALUES({project},0,1,{b},'T',1,{rep},'{status}','2020-01-01',UTC_TIMESTAMP()-INTERVAL {days} DAY,{done})")).await;
            }
        }
    }
    let reader = onion_flow_insights::infrastructure::Reader(&db);
    let delivery = reader.delivery(s.business).await.unwrap();
    assert_eq!(
        (
            delivery.total,
            delivery.completed,
            delivery.overdue,
            delivery.active,
            delivery.this_week,
            delivery.cycle_days
        ),
        (3, 1, 2, 1, 1, 2.)
    );
    let team = reader.workload(s.business).await.unwrap();
    assert_eq!(team.len(), 1);
    assert_eq!(
        (
            team[0].total,
            team[0].completed,
            team[0].active,
            team[0].overdue
        ),
        (3, 1, 1, 2)
    );
    // The counts leave them out and My tasks keeps them.
    let counts = store.dashboard(s.business, rep, None).await.unwrap();
    assert_eq!(
        (
            counts.open_tasks,
            counts.in_progress_tasks,
            counts.completed_this_week,
            counts.overdue_tasks,
            counts.my_tasks.len()
        ),
        (1, 1, 1, 2, 6)
    );
    // Work insights: throughput and cycle time leave them out and logged time keeps them.
    let work = value::<i64>(
        &db,
        format!(
            "SELECT MIN(id) FROM flow_tasks WHERE project_id={}",
            s.project
        ),
    )
    .await;
    store.add_log(s.who(REP), work, 30, "").await.unwrap();
    let now =
        value::<sqlx::types::chrono::NaiveDateTime>(&db, "SELECT UTC_TIMESTAMP()".into()).await;
    let insights = store
        .insights_v2(s.business, &[boards[0], s.project], now, now.date())
        .await
        .unwrap();
    let finished: i64 = insights.throughput.iter().map(|(_, count)| count).sum();
    assert_eq!((finished, insights.cycle_time), (1, 2.));
    let logged: Vec<_> = insights
        .members
        .iter()
        .map(|m| (m.user_id, m.minutes))
        .collect();
    assert_eq!(logged, [(rep, 30)]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn crm_and_work_changes_at_the_same_time_neither_deadlock_nor_log_twice() {
    let db = database().await;
    let s = Shop::open(&db, 8852).await;
    let (store, crm, rep) = (s.work(), s.crm(), s.who(REP));
    // A second lead and deal of the same business, which never wait for the first.
    let lead = insert(&db, format!("INSERT INTO crm_leads(business_id,owner_id,first_name,company_name,status) VALUES({},1,'Bo','Mugs','new')", s.business)).await;
    let deal = insert(&db, format!("INSERT INTO crm_deals(business_id,owner_id,title,pipeline_id,stage_id) VALUES({},1,'Grinder',1,1)", s.business)).await;
    let next = Shop {
        db: db.clone(),
        lead,
        deal,
        ..s
    };
    for round in 1..=30 {
        // The same call finished on both sides, next to another one on the same lead and deal.
        let (work, id) = s.follow_up("call").await;
        let (sibling, sibling_id) = s.follow_up("todo").await;
        let plain = insert(&db, format!("INSERT INTO crm_tasks(business_id,owner_id,lead_id,deal_id,title,due_date,created_by) VALUES({},1,{},{},'Plain','2030-01-01',1)", s.business, s.lead, s.deal)).await;
        let edited = fields("Moved", "todo", "2030-06-06", Some(rep.user));
        let (away, _) = next.follow_up("todo").await;
        let added = SalesTaskFields {
            lead_id: Some(s.lead),
            ..fields("Added", "todo", "2031-01-01", None)
        };
        let (a, b, c, d, e, f, g) = tokio::join!(
            store.legacy_status(rep, work, "done"),
            crm.task(s.business, rep.user, Change::Complete(id, true)),
            store.legacy_status(rep, sibling, "done"),
            crm.task(s.business, rep.user, Change::Edit(sibling_id, edited)),
            crm.task(s.business, rep.user, Change::Complete(plain, true)),
            store.legacy_status(rep, away, "done"),
            crm.task(s.business, rep.user, Change::Create(added)),
        );
        for changed in [a, c, f] {
            changed.unwrap();
        }
        let added = g.unwrap_or_else(|_| panic!("round {round}")).unwrap().id;
        for (n, changed) in [b, d, e].into_iter().enumerate() {
            assert!(changed.is_ok(), "round {round}, CRM change {n}");
        }
        let left = format!(
            "SELECT DATE_FORMAT(next_follow_up,'%Y-%m-%d') FROM crm_leads WHERE id={}",
            s.lead
        );
        assert_eq!(
            value::<Option<String>>(&db, left).await.as_deref(),
            Some("2031-01-01")
        );
        let removed = crm.task(s.business, rep.user, Change::Delete(added)).await;
        assert!(removed.is_ok(), "round {round}");
        assert_eq!(next.next().await, None);
        assert_eq!(s.calls().await, round);
        let sibling = shown(&db, sibling_id).await;
        assert_eq!(
            (sibling.0.as_str(), sibling.1.as_str(), sibling.3),
            ("Moved", "2030-06-06", true)
        );
        assert_eq!(s.next().await, None);
    }

    // A lead deleted while its call is being finished leaves no half of either.
    let (work, id) = s.follow_up("call").await;
    let ids = [s.lead];
    let (finished, removed) = tokio::join!(
        store.legacy_status(rep, work, "done"),
        crm.remove(s.business, &ids, true),
    );
    assert_eq!(removed.unwrap(), 1);
    assert!(finished.is_ok() || s.count("flow_tasks", work).await == 0);
    assert_eq!(
        (
            s.count("crm_tasks", id).await,
            s.count("flow_tasks", work).await
        ),
        (0, 0)
    );
}
