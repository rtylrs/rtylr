use super::*;
use axum::body::Body;
use onion_platform::authorization::{EffectiveAccess, EffectiveAppAccess, Scope};
use serde_json::{json, Value};

const PROJECT: i64 = 887301;
const DEAL_CALL: i64 = 887201;
const LEAD_CALL: i64 = 887202;
const PLAIN: i64 = 887203;

/// Somebody with these Work and CRM permissions.
pub(super) fn person(
    business: i64,
    user: i64,
    owner: bool,
    flow: &[&str],
    crm: &[&str],
) -> AuthUser {
    let app = |id: &str, permissions: &[&str]| {
        let scope = Scope {
            scope_type: "business".into(),
            id: business.to_string(),
        };
        EffectiveAppAccess {
            app_id: id.into(),
            licensed: true,
            has_access: owner || !permissions.is_empty(),
            permissions: permissions.iter().map(|p| p.to_string()).collect(),
            permission_scopes: permissions
                .iter()
                .map(|p| (p.to_string(), vec![scope.clone()]))
                .collect(),
            ..Default::default()
        }
    };
    AuthUser {
        user_id: user,
        business_id: business,
        effective_access: Some(EffectiveAccess {
            business_id: business,
            is_owner: owner,
            apps: vec![app(APP_FLOW, flow), app(APP_CRM, crm)],
            ..Default::default()
        }),
        ..Default::default()
    }
}

pub(super) async fn read(response: Result<Response, Response>) -> (StatusCode, Value) {
    let response = response.unwrap_or_else(|refused| refused);
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), 1 << 20)
        .await
        .unwrap();
    (status, serde_json::from_slice(&bytes).unwrap())
}

async fn detail(s: &Arc<Workspaces>, u: &AuthUser, task: i64) -> (StatusCode, Value) {
    let (state, user) = (State(s.clone()), Extension(u.clone()));
    read(hierarchy::detail::<true>(state, user, Path(task.to_string())).await).await
}

/// The CRM task of each of the caller's tasks, by task. An empty list is left out of the body.
async fn my_tasks(s: &Arc<Workspaces>, u: &AuthUser) -> Vec<(i64, Value)> {
    let (state, user) = (State(s.clone()), Extension(u.clone()));
    let (status, body) = read(dashboard::assigned_v2(state, user, RawQuery(None)).await).await;
    assert_eq!(status, StatusCode::OK);
    let mut tasks: Vec<_> = body["tasks"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|t| (id(&t["id"]), t["crm_task"].clone()))
        .collect();
    tasks.sort_by_key(|(id, _)| *id);
    tasks
}

fn id(value: &Value) -> i64 {
    value.as_str().unwrap().parse().unwrap()
}

async fn workspaces() -> (sqlx::MySqlPool, Arc<Workspaces>) {
    let url = std::env::var("ONION_TEST_DATABASE_URL").expect("ONION_TEST_DATABASE_URL");
    let db = sqlx::MySqlPool::connect(&url).await.unwrap();
    // Business 8873 is owned by 887001. 887002 has the follow-ups, 887003 has nothing. Business
    // 8874 is owned by 887004 and has a CRM task that points at a task of the first one.
    sqlx::raw_sql(
        "DELETE FROM crm_tasks WHERE business_id IN (8873,8874);
        DELETE FROM authorization_role_assignments WHERE business_id=8873;
        DELETE FROM authorization_license_assignments WHERE business_id=8873;
        DELETE FROM authorization_role_permissions WHERE role_id=887901;
        DELETE FROM authorization_roles WHERE id=887901;
        DELETE FROM crm_leads WHERE business_id IN (8873,8874);
        DELETE FROM crm_deals WHERE business_id IN (8873,8874);
        DELETE FROM flow_tasks WHERE business_id IN (8873,8874);
        DELETE FROM flow_statuses WHERE business_id IN (8873,8874);
        DELETE FROM flow_projects WHERE business_id IN (8873,8874);
        DELETE FROM flow_project_members WHERE project_id=887301;
        DELETE FROM authorization_business_members WHERE business_id IN (8873,8874);
        DELETE FROM user_provisioning_states WHERE user_id BETWEEN 887001 AND 887004;
        DELETE FROM users WHERE id BETWEEN 887001 AND 887004;
        DELETE FROM businesses WHERE id IN (8873,8874);
        INSERT INTO businesses(id,name,owner_id) VALUES(8873,'Follow-up coffee',887001),(8874,'Follow-up other',887004);
        INSERT INTO users(id,email,full_name,password_hash) VALUES
            (887001,'887001@gaps.test','Owner One','x'),(887002,'887002@gaps.test','Rami Haddad','x'),
            (887003,'887003@gaps.test','Outside Three','x'),(887004,'887004@gaps.test','Owner Four','x');
        INSERT INTO user_provisioning_states(user_id,business_id,mode,state) VALUES
            (887001,8873,'invitation','active'),(887002,8873,'invitation','active'),(887003,8873,'invitation','active'),(887004,8874,'invitation','active');
        INSERT INTO authorization_business_members(business_id,user_id,member_type,status) VALUES(8873,887002,'member','active'),(8873,887003,'member','active');
        INSERT INTO flow_projects(id,workspace_id,owner_id,created_by,business_id,name,visibility,system_key) VALUES(887301,0,887001,887001,8873,'CRM follow-ups','private','crm_follow_ups');
        INSERT INTO flow_tasks(id,project_id,workspace_id,owner_id,business_id,title,reporter_id,assignee_id) VALUES
            (887201,887301,0,887001,8873,'Call about the machine',887001,887002),(887202,887301,0,887001,8873,'Call Ada',887001,887002),
            (887203,887301,0,887001,8873,'Left behind',887001,887002);
        INSERT INTO crm_leads(id,business_id,owner_id,first_name,last_name,company_name,status) VALUES
            (887401,8873,887001,'Ada','Karam','','new'),(887402,8873,887001,'Bo','Saad','Mugs','new');
        INSERT INTO crm_deals(id,business_id,owner_id,title,pipeline_id,stage_id) VALUES(887501,8873,887001,'Machine',1,1),(887502,8874,887004,'Secret',1,1);
        INSERT INTO crm_tasks(id,business_id,owner_id,lead_id,deal_id,title,type,due_date,created_by,flow_task_id) VALUES
            (887601,8873,887001,887402,887501,'Call about the machine','call','2030-01-10',887001,887201),
            (887602,8873,887001,887401,887502,'Call Ada','todo','2030-01-10',887001,887202),
            (887603,8874,887004,NULL,887502,'Theirs','email','2030-01-10',887004,887203);",
    )
    .execute(&db)
    .await
    .unwrap();
    (db.clone(), Arc::new(crate::tests::workspaces(&db)))
}

#[tokio::test]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn a_task_names_its_lead_or_deal_and_says_who_may_edit_it() {
    let (db, s) = workspaces().await;
    let (view, edit) = (
        &["flow:tasks:view"][..],
        &["flow:tasks:view", "flow:tasks:edit"][..],
    );
    let customers = &["crm:customers:view"][..];
    let deal = json!({"id": "887601", "type": "call", "record_kind": "deal", "record_id": "887501", "record_name": "Machine"});
    // The deal of the other business is not one, so the lead is named.
    let lead = json!({"id": "887602", "type": "todo", "record_kind": "lead", "record_id": "887401", "record_name": "Ada Karam"});

    // With and without the CRM permission, and with and without the permission to edit.
    for (flow, crm, sees, edits) in [
        (edit, customers, true, true),
        (edit, &["crm:customers:edit"][..], false, true),
        (edit, &[][..], false, true),
        (view, customers, true, false),
    ] {
        let rep = person(8873, 887002, false, flow, crm);
        for (task, linked) in [(DEAL_CALL, &deal), (LEAD_CALL, &lead)] {
            let (status, body) = detail(&s, &rep, task).await;
            assert_eq!(status, StatusCode::OK);
            assert_eq!(body["can_edit"], json!(edits), "{flow:?}");
            let expected = if sees { linked } else { &Value::Null };
            assert_eq!(&body["task"]["crm_task"], expected, "{crm:?}");
            if !sees {
                let text = body.to_string();
                assert!(
                    !text.contains("Machine") && !text.contains("Karam"),
                    "{text}"
                );
            }
        }
        let shown = |v: &Value| if sees { v.clone() } else { Value::Null };
        let expected = [
            (DEAL_CALL, shown(&deal)),
            (LEAD_CALL, shown(&lead)),
            (PLAIN, Value::Null),
        ];
        assert_eq!(my_tasks(&s, &rep).await, expected, "{crm:?}");
    }

    let owner = person(8873, 887001, true, &[], &[]);
    let (_, body) = detail(&s, &owner, DEAL_CALL).await;
    assert_eq!(
        (&body["can_edit"], &body["task"]["crm_task"]),
        (&json!(true), &deal)
    );
    // A CRM task of another business is not this task's, and neither side opens the other's.
    let (_, body) = detail(&s, &owner, PLAIN).await;
    assert_eq!(body["task"]["crm_task"], Value::Null);
    let outsider = person(8873, 887003, false, edit, customers);
    let stranger = person(8874, 887004, true, &[], &[]);
    for closed in [outsider, stranger] {
        assert_eq!(
            detail(&s, &closed, DEAL_CALL).await.0,
            StatusCode::FORBIDDEN
        );
        assert!(my_tasks(&s, &closed).await.is_empty());
    }

    // Seeing a task is not always editing it: a viewer of an ordinary project.
    sqlx::raw_sql(
        "UPDATE flow_projects SET system_key=NULL WHERE id=887301;
        INSERT INTO flow_project_members(project_id,user_id,role) VALUES(887301,887002,'viewer');",
    )
    .execute(&db)
    .await
    .unwrap();
    let viewer = person(8873, 887002, false, edit, &[]);
    let (status, body) = detail(&s, &viewer, DEAL_CALL).await;
    assert_eq!((status, &body["can_edit"]), (StatusCode::OK, &json!(false)));
}

#[tokio::test]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn work_insights_total_leaves_follow_ups_out() {
    let (db, s) = workspaces().await;
    sqlx::raw_sql(
        "INSERT INTO flow_projects(id,workspace_id,owner_id,created_by,business_id,name) VALUES(887302,0,887001,887001,8873,'Board');
        INSERT INTO flow_tasks(id,project_id,workspace_id,owner_id,business_id,title,reporter_id,status) VALUES
            (887204,887302,0,887001,8873,'Paint',887001,'done'),(887205,887302,0,887001,8873,'Sand',887001,'todo');
        UPDATE flow_tasks SET status='done' WHERE id=887203;",
    )
    .execute(&db)
    .await
    .unwrap();
    let owner = crate::domain::Caller::for_user(8873, &person(8873, 887001, true, &[], &[]));
    let (insights, _) = s.flow_insights_v2(owner).await.unwrap();
    assert_eq!((insights.done_tasks, insights.total_tasks), (1, 2));
}

#[tokio::test]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn sharing_the_follow_ups_project_says_why_it_is_refused() {
    let (db, s) = workspaces().await;
    sqlx::raw_sql(
        "DELETE FROM flow_workspaces WHERE id IN (887801,887803);
        INSERT INTO flow_workspaces(id,owner_id,business_id,name,created_by) VALUES(887801,887001,8873,'Other',887001),(887803,887003,8873,'Theirs',887003);",
    )
    .execute(&db)
    .await
    .unwrap();
    let owner = person(8873, 887001, true, &[], &[]);
    let request = |body: Value| {
        Request::builder()
            .method("POST")
            .uri("/")
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap()
    };
    let (p, user) = (PROJECT.to_string(), "887002");
    let at = || (State(s.clone()), Extension(owner.clone()));
    let (a, b) = at();
    let invite = json!({"project_id": p, "email": "887002@gaps.test", "role": "member"});
    let add = json!({"project_id": p, "user_id": user, "role": "member"});
    let transfer = json!({"project_id": p, "new_owner_id": user});
    let moved = json!({"project_id": p, "workspace_id": "887801"});
    let public = json!({"id": p, "visibility": "public"});
    for (what, response) in [
        (
            "invite",
            project_members::invite(a, b, request(invite)).await,
        ),
        (
            "add",
            project_members::add(at().0, at().1, request(add.clone())).await,
        ),
        (
            "role",
            project_members::update(at().0, at().1, request(add)).await,
        ),
        (
            "transfer",
            project_members::transfer(at().0, at().1, request(transfer)).await,
        ),
        (
            "move",
            project_members::move_project(at().0, at().1, request(moved)).await,
        ),
        (
            "visibility",
            projects::visibility(at().0, at().1, request(public)).await,
        ),
    ] {
        let (status, body) = read(response).await;
        assert_eq!(status, StatusCode::CONFLICT, "{what} {body}");
        assert!(body.to_string().contains("CRM follow-ups"), "{what} {body}");
    }
    // Somebody else gets the same answer as for any project of another person.
    let other = Extension(person(8873, 887003, true, &[], &[]));
    let moved = json!({"project_id": p, "workspace_id": "887803"});
    let answer = project_members::move_project(State(s.clone()), other, request(moved)).await;
    assert_eq!(read(answer).await.0, StatusCode::OK);
    let workspace: i64 = sqlx::query_scalar("SELECT workspace_id FROM flow_projects WHERE id=?")
        .bind(PROJECT)
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(workspace, 0);
}

#[tokio::test]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn a_refused_archive_moves_nothing() {
    let (db, s) = workspaces().await;
    let owner = person(8873, 887001, true, &[], &[]);
    let body = json!({"parent_task_id": LEAD_CALL.to_string(), "archived": true});
    let request = Request::builder()
        .method("PUT")
        .uri("/")
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .unwrap();
    let task = Path(DEAL_CALL.to_string());
    let answer = task_create::update::<true>(State(s), Extension(owner), task, request).await;
    let (status, body) = read(answer).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    let parent: Option<i64> =
        sqlx::query_scalar("SELECT parent_task_id FROM flow_tasks WHERE id=?")
            .bind(DEAL_CALL)
            .fetch_one(&db)
            .await
            .unwrap();
    assert_eq!(parent, None);
}

#[tokio::test]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn a_follow_up_is_not_duplicated() {
    let (db, s) = workspaces().await;
    let owner = person(8873, 887001, true, &[], &[]);
    let duplicate = |task: i64| {
        let request = Request::builder()
            .method("POST")
            .uri("/")
            .header("content-type", "application/json")
            .body(Body::from("{}"))
            .unwrap();
        let (state, user) = (State(s.clone()), Extension(owner.clone()));
        task_create::duplicate(state, user, Path(task.to_string()), request)
    };
    let tasks = || {
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM flow_tasks WHERE business_id=8873")
            .fetch_one(&db)
    };
    let (status, body) = read(duplicate(DEAL_CALL).await).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(body.to_string().contains("CRM follow-up"), "{body}");
    assert_eq!(tasks().await.unwrap(), 3);
    // Only a CRM task of another business points at this one.
    let (status, body) = read(duplicate(PLAIN).await).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(tasks().await.unwrap(), 4);
}

#[tokio::test]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn a_new_follow_up_is_announced_to_somebody_else_who_opens_work() {
    let (db, s) = workspaces().await;
    // Both reps have a follow-up, and only 887002 may see tasks in Work.
    sqlx::raw_sql(
        "DELETE FROM flow_task_activity WHERE task_id BETWEEN 887201 AND 887203;
        DELETE FROM hub_notifications WHERE business_id IN (8873,8874);
        DELETE FROM hub_notification_follows WHERE business_id IN (8873,8874);
        INSERT INTO authorization_roles(id,business_id,app_id,role_key,display_name) VALUES(887901,8873,'flow','rep','Rep');
        INSERT INTO authorization_role_permissions(role_id,permission_key) VALUES(887901,'flow:tasks:view');
        INSERT INTO authorization_role_assignments(id,business_id,user_id,source,role_id,app_id,status) VALUES(887901,8873,887002,'explicit',887901,'flow','active');
        INSERT INTO authorization_license_assignments(business_id,user_id,app_id,source) VALUES(8873,887002,'flow','explicit'),(8873,887003,'flow','explicit');
        UPDATE flow_tasks SET assignee_id=887003 WHERE id=887202;",
    )
    .execute(&db)
    .await
    .unwrap();
    let list = |sql: &'static str| {
        let rows = sqlx::query_as::<_, (i64, i64, String)>(sql).fetch_all(&db);
        async move { rows.await.unwrap() }
    };
    let told = || {
        list("SELECT user_id,actor_id,CAST(CONCAT_WS(' ',business_id,event_type,subject_id,needs_action,subject_title) AS CHAR) FROM hub_notifications WHERE business_id IN (8873,8874) ORDER BY id")
    };
    let followed = || {
        list("SELECT user_id,subject_id,CAST(reason AS CHAR) FROM hub_notification_follows WHERE business_id IN (8873,8874) ORDER BY user_id,subject_id")
    };
    let history = || {
        list("SELECT task_id,user_id,CAST(CONCAT(action,' ',new_value) AS CHAR) FROM flow_task_activity WHERE task_id BETWEEN 887201 AND 887203 ORDER BY id")
    };
    let created = |task: i64, user: i64, title: &str| (task, user, format!("created_task {title}"));

    s.follow_up_created(8873, 887001, 887601).await.unwrap();
    let notice = "8873 flow.task.assigned 887201 1 Call about the machine";
    let first = vec![(887002, 887001, notice.to_owned())];
    assert_eq!(told().await, first);
    let mut follows = vec![(887002, DEAL_CALL, "assignee".to_owned())];
    assert_eq!(followed().await, follows);

    // Not somebody who cannot open Work, although the task has its history.
    s.follow_up_created(8873, 887001, 887602).await.unwrap();
    assert_eq!(
        (told().await, followed().await),
        (first.clone(), follows.clone())
    );
    // Not the person who made it.
    s.follow_up_created(8873, 887003, 887602).await.unwrap();
    assert_eq!(told().await, first);
    follows.push((887003, LEAD_CALL, "assignee".into()));
    assert_eq!(followed().await, follows);
    let made = vec![
        created(DEAL_CALL, 887001, "Call about the machine"),
        created(LEAD_CALL, 887001, "Call Ada"),
        created(LEAD_CALL, 887003, "Call Ada"),
    ];
    assert_eq!(history().await, made);

    // Another business reaches neither its CRM tasks nor its Work tasks.
    s.follow_up_created(8874, 887004, 887601).await.unwrap();
    assert!(s.follow_up_created(8874, 887004, 887603).await.is_err());
    // Without the permission to see tasks, the same person hears nothing.
    sqlx::raw_sql("DELETE FROM authorization_role_permissions WHERE role_id=887901; INSERT INTO authorization_role_permissions(role_id,permission_key) VALUES(887901,'flow:projects:view')")
        .execute(&db).await.unwrap();
    s.follow_up_created(8873, 887001, 887601).await.unwrap();
    assert_eq!((told().await, followed().await), (first, follows));
    assert_eq!(history().await.len(), 4);
}

#[tokio::test]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn a_follow_up_that_crm_closed_clears_its_notifications() {
    let (db, s) = workspaces().await;
    let notice = |b: i64, user: i64, app: &str, event: &str, kind: &str, task: i64| {
        format!("INSERT INTO hub_notifications(owner_id,business_id,user_id,actor_id,app,event_type,subject_type,subject_id,subject_title,title,needs_action) VALUES(1,{b},{user},887001,'{app}','{event}','{kind}',{task},'Call','Call',1);")
    };
    let (assigned, mentioned) = ("flow.task.assigned", "flow.task.mentioned");
    // 887201 was finished, 887299 was deleted, and 887202 was kept for what people added to it.
    let notices = [
        notice(8873, 887002, "flow", assigned, "task", DEAL_CALL),
        notice(8873, 887003, "flow", mentioned, "task", DEAL_CALL),
        notice(8873, 887002, "flow", assigned, "task", 887299),
        notice(8873, 887003, "flow", mentioned, "task", 887299),
        notice(8873, 887002, "flow", assigned, "task", LEAD_CALL),
        notice(8873, 887003, "flow", mentioned, "task", LEAD_CALL),
        notice(8873, 887002, "crm", assigned, "crm_lead", DEAL_CALL),
        notice(8874, 887004, "flow", assigned, "task", DEAL_CALL),
        notice(8874, 887004, "flow", mentioned, "task", LEAD_CALL),
    ];
    let sql = format!(
        "DELETE FROM hub_notifications WHERE business_id IN (8873,8874); {}
        UPDATE flow_tasks SET status_id=NULL,status=IF(id={DEAL_CALL},'done','todo') WHERE id IN ({DEAL_CALL},{LEAD_CALL});",
        notices.concat()
    );
    sqlx::raw_sql(sqlx::AssertSqlSafe(sql.as_str()))
        .execute(&db)
        .await
        .unwrap();
    let left = || async {
        sqlx::query_as::<_, (i64, i64, String, i64)>("SELECT business_id,user_id,CAST(event_type AS CHAR),subject_id FROM hub_notifications WHERE business_id IN (8873,8874) AND resolved_at IS NULL AND is_read=FALSE ORDER BY id")
            .fetch_all(&db).await.unwrap()
    };
    let all = left().await;
    assert_eq!(all.len(), 9);
    s.follow_ups_closed(8873, &[]).await.unwrap();
    assert_eq!(left().await, all);
    let tasks = [DEAL_CALL, 887299, LEAD_CALL];
    s.follow_ups_closed(8873, &tasks).await.unwrap();
    assert_eq!(left().await, all[5..]);
    // The same tasks from the other business reach only its own notifications.
    s.follow_ups_closed(8874, &tasks).await.unwrap();
    assert_eq!(left().await, all[5..7]);
}
