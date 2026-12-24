use super::workspaces;
use crate::{
    application::Workspaces,
    domain::{hierarchy::copy_input, Caller},
    infrastructure::ImportRow,
};
use sqlx::MySqlPool;
use voxie_contracts::contracts::flow::task::v2::types::CreateTaskRequest;

const BUSINESS: i64 = 8811;
const CALLER: Caller = Caller {
    business: BUSINESS,
    user: 881001,
    admin: true,
    team: true,
};

fn rows(project_id: i64, column: i64, bad_subtask: bool) -> Vec<ImportRow> {
    let task = |title: &str, assignee_id| CreateTaskRequest {
        project_id,
        title: title.into(),
        assignee_id,
        ..Default::default()
    };
    let mut detailed = task("Detailed", Some(881002));
    detailed.description = "Bring the launch list".into();
    detailed.priority = "high".into();
    detailed.due_date = "2031-05-06".into();
    detailed.effort_minutes = Some(90);
    detailed.section_id = Some(column);
    let row = |task, subtasks: &[&str]| ImportRow {
        task,
        subtasks: subtasks.iter().map(|s| s.to_string()).collect(),
    };
    let long = "x".repeat(501);
    let last = if bad_subtask {
        long.as_str()
    } else {
        "Third launch"
    };
    vec![
        row(detailed, &["Launch poster", "Second"]),
        row(task("Plain", None), &[]),
        row(task("Mine", Some(881001)), &["Only"]),
        row(task("Launch day", Some(881003)), &["First", last, "Fourth"]),
        row(task("After", Some(881002)), &[]),
    ]
}

/// The import as it was: every task created and announced by itself.
async fn one_by_one(s: &Workspaces, rows: Vec<ImportRow>) -> Result<usize, usize> {
    let mut created = 0;
    for row in rows {
        let project_id = row.task.project_id;
        let task = s
            .create_task(CALLER, 0, row.task)
            .await
            .map_err(|_| created)?;
        created += 1;
        for title in row.subtasks {
            let subtask = CreateTaskRequest {
                project_id,
                title,
                parent_task_id: Some(task.id),
                ..Default::default()
            };
            s.create_task(CALLER, 0, subtask)
                .await
                .map_err(|_| created)?;
        }
    }
    Ok(created)
}

type Stored = Vec<(String, String)>;
/// Everything written for the project's tasks, without IDs and times. A person's
/// notifications are grouped by kind, because the order they are sent in differs.
async fn stored(db: &MySqlPool, p: i64) -> [Stored; 6] {
    let mut result: [Stored; 6] = Default::default();
    for (rows, sql) in result.iter_mut().zip([
        "SELECT t.title,CONCAT_WS('|',t.workspace_id,t.owner_id,t.business_id,COALESCE(p.title,'-'),COALESCE(t.description,'-'),t.priority,COALESCE(t.assignee_id,'-'),
            t.reporter_id,COALESCE(t.due_date,'-'),COALESCE(t.start_date,'-'),COALESCE(t.estimated_hours,'-'),CAST(t.labels AS CHAR),COALESCE(s.name,'-'),t.section_id<=>t.status_id,
            t.status,COALESCE(t.effort_minutes,'-'),t.completed_at IS NOT NULL,t.task_type,COALESCE(e.title,'-'),COALESCE(t.epic_color,'-'))
            FROM flow_tasks t LEFT JOIN flow_tasks p ON p.id=t.parent_task_id LEFT JOIN flow_tasks e ON e.id=t.epic_id LEFT JOIN flow_statuses s ON s.id=t.status_id WHERE t.project_id=? ORDER BY t.id",
        "SELECT t.title,CONCAT_WS('|',a.user_id,a.action,a.old_value,a.new_value) FROM flow_task_activity a JOIN flow_tasks t ON t.id=a.task_id WHERE t.project_id=? AND a.action='created_task' ORDER BY a.id",
        "SELECT t.title,CONCAT_WS('|',v.business_id,v.value_text) FROM flow_task_field_values v JOIN flow_tasks t ON t.id=v.task_id WHERE t.project_id=? ORDER BY t.id",
        "SELECT t.title,CONCAT_WS('|',n.user_id,n.event_type,n.title,COALESCE(n.body,'-'),n.actor_id,n.subject_title,n.context_label,n.needs_action) FROM hub_notifications n JOIN flow_tasks t ON t.id=n.subject_id
            WHERE n.business_id=8811 AND n.app='flow' AND t.project_id=? ORDER BY n.user_id,n.event_type,n.id",
        "SELECT t.title,CAST(CONCAT_WS('|',f.user_id,f.following,f.reason) AS CHAR) FROM hub_notification_follows f JOIN flow_tasks t ON t.id=f.subject_id
            WHERE f.business_id=8811 AND f.app='flow' AND t.project_id=? ORDER BY t.id,f.user_id",
        "SELECT CAST(m.user_id AS CHAR),m.role FROM flow_project_members m WHERE m.project_id=? ORDER BY m.user_id",
    ]) {
        *rows = sqlx::query_as(sql).bind(p).fetch_all(db).await.unwrap();
    }
    result
}

async fn people(db: &MySqlPool) {
    sqlx::raw_sql("DELETE a FROM flow_task_activity a JOIN flow_tasks t ON t.id=a.task_id WHERE t.business_id=8811;
        DELETE FROM flow_task_field_values WHERE business_id=8811;
        DELETE FROM flow_custom_fields WHERE business_id=8811;
        DELETE FROM flow_task_dependencies WHERE business_id=8811;
        DELETE FROM flow_labels WHERE business_id=8811;
        DELETE FROM flow_tasks WHERE business_id=8811;
        DELETE FROM flow_statuses WHERE business_id=8811;
        DELETE m FROM flow_project_members m JOIN flow_projects p ON p.id=m.project_id WHERE p.business_id=8811;
        DELETE FROM flow_projects WHERE business_id=8811;
        DELETE FROM hub_notifications WHERE business_id=8811;
        DELETE FROM hub_notification_follows WHERE business_id=8811;
        DELETE FROM hub_notification_keywords WHERE business_id=8811;
        DELETE FROM authorization_business_members WHERE business_id=8811;
        DELETE FROM user_provisioning_states WHERE user_id BETWEEN 881001 AND 881004;
        DELETE FROM users WHERE id BETWEEN 881001 AND 881004;
        DELETE FROM businesses WHERE id=8811;
        INSERT INTO businesses(id,name,owner_id) VALUES(8811,'Import',881001);
        INSERT INTO users(id,email,full_name,password_hash) VALUES(881001,'1@import.test','One','x'),(881002,'2@import.test','Two','x'),(881003,'3@import.test','Three','x'),(881004,'4@import.test','Four','x');
        INSERT INTO user_provisioning_states(user_id,business_id,mode,state) VALUES(881001,8811,'invitation','active'),(881002,8811,'invitation','active'),(881003,8811,'invitation','active'),(881004,8811,'invitation','suspended');
        INSERT INTO authorization_business_members(business_id,user_id,member_type,status) VALUES(8811,881002,'admin','active'),(8811,881003,'admin','active'),(8811,881004,'member','active');
        INSERT INTO hub_notification_keywords(business_id,user_id,keyword) VALUES(8811,881002,'launch');")
        .execute(db).await.unwrap();
}

/// A new project and its second column.
async fn project(db: &MySqlPool) -> (i64, i64) {
    let id = sqlx::query("INSERT INTO flow_projects(workspace_id,owner_id,business_id,name,color,created_by) VALUES(0,881001,8811,'Board','#4583C4',881001)")
            .execute(db).await.unwrap().last_insert_id() as i64;
    sqlx::query("INSERT INTO flow_statuses(business_id,project_id,name,bucket,legacy_status,color,sort_order,created_by) VALUES(8811,?,'To do','backlog','todo','#fff',1,881001),(8811,?,'Doing','active','in_progress','#fff',2,881001)")
            .bind(id).bind(id).execute(db).await.unwrap();
    sqlx::query("INSERT INTO flow_custom_fields(business_id,project_id,name,type,required,default_value,sort_order,created_by) VALUES(8811,?,'Team','text',0,JSON_OBJECT('value','Ops'),1,881001)")
            .bind(id).execute(db).await.unwrap();
    let column: i64 =
        sqlx::query_scalar("SELECT id FROM flow_statuses WHERE project_id=? AND name='Doing'")
            .bind(id)
            .fetch_one(db)
            .await
            .unwrap();
    (id, column)
}

#[tokio::test]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn importing_together_stores_what_creating_one_by_one_stores() {
    let url = std::env::var("ONION_TEST_DATABASE_URL").expect("ONION_TEST_DATABASE_URL");
    let db = MySqlPool::connect(&url).await.unwrap();
    let s = workspaces(&db);
    people(&db).await;
    for case in ["all good", "bad subtask", "refused person"] {
        let mut kept = Vec::new();
        for together in [false, true] {
            let (id, column) = project(&db).await;
            let mut rows = rows(id, column, case == "bad subtask");
            if case == "refused person" {
                rows[2].task.assignee_id = Some(881004);
            }
            let result = if together {
                s.import_rows(CALLER, rows).await.map(|ids| ids.len())
            } else {
                one_by_one(&s, rows).await
            };
            kept.push((result, stored(&db, id).await));
        }
        let expected = match case {
            "all good" => (Ok(5), 11),
            "bad subtask" => (Err(4), 8),
            _ => (Err(2), 4),
        };
        assert_eq!((kept[0].0, kept[0].1[0].len()), expected, "{case}");
        assert!(kept[0].1.iter().all(|rows| !rows.is_empty()), "{case}");
        assert_eq!(kept[0], kept[1], "{case}");
    }
}

#[tokio::test]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn a_large_import_keeps_subtasks_under_their_task() {
    let url = std::env::var("ONION_TEST_DATABASE_URL").expect("ONION_TEST_DATABASE_URL");
    let db = MySqlPool::connect(&url).await.unwrap();
    let s = workspaces(&db);
    people(&db).await;
    let (project_id, _) = project(&db).await;
    let mut expected = Vec::new();
    let rows = (0..450).map(|n| {
        let task = CreateTaskRequest {
            project_id,
            title: format!("Row {n}"),
            ..Default::default()
        };
        expected.push((task.title.clone(), None));
        let subtasks: Vec<_> = (0..n % 4).map(|k| format!("Row {n} step {k}")).collect();
        expected.extend(
            subtasks
                .iter()
                .map(|t| (t.clone(), Some(task.title.clone()))),
        );
        ImportRow { task, subtasks }
    });
    let ids = s.import_rows(CALLER, rows.collect()).await.unwrap();
    let saved: Vec<(String, Option<String>)> = sqlx::query_as(
        "SELECT t.title,p.title FROM flow_tasks t LEFT JOIN flow_tasks p ON p.id=t.parent_task_id WHERE t.project_id=? ORDER BY t.id",
    )
    .bind(project_id)
    .fetch_all(&db)
    .await
    .unwrap();
    assert_eq!(saved, expected);
    let last: String = sqlx::query_scalar("SELECT title FROM flow_tasks WHERE id=?")
        .bind(ids[449])
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!((ids.len(), last.as_str()), (450, "Row 449"));
}

/// Tasks with subtasks to duplicate. The last subtask's assignee has since lost access.
async fn original(db: &MySqlPool, p: i64, kind: &str, labels: &str) -> i64 {
    let id = sqlx::query("INSERT INTO flow_tasks(project_id,workspace_id,owner_id,business_id,title,description,priority,assignee_id,reporter_id,status,labels,task_type,epic_color) VALUES(?,0,881001,8811,'Launch','All of it','high',881002,881001,'done',JSON_ARRAY(),?,IF(?='epic','#fff',NULL))")
        .bind(p).bind(kind).bind(kind).execute(db).await.unwrap().last_insert_id() as i64;
    let (parent, epic) = match kind {
        "epic" => (None, Some(id)),
        _ => (Some(id), None),
    };
    for (order, (title, assignee, labels)) in [
        ("Launch poster", Some(881003_i64), "[]"),
        ("Venue", Some(881002), labels),
        ("Mine", Some(881001), "[]"),
        ("Nobody", None, "[]"),
        ("Catering", Some(881002), "[]"),
        ("Refused", Some(881004), "[]"),
    ]
    .into_iter()
    .enumerate()
    {
        sqlx::query("INSERT INTO flow_tasks(project_id,workspace_id,owner_id,business_id,parent_task_id,epic_id,title,description,priority,assignee_id,reporter_id,status,labels,due_date,start_date,estimated_hours,effort_minutes,sort_order) VALUES(?,0,881001,8811,?,?,?,NULLIF(?,'Mine'),'low',?,881001,'in_progress',CAST(? AS JSON),'2031-05-06','2031-05-01',1.5,?,?)")
            .bind(p).bind(parent).bind(epic).bind(title).bind(title).bind(assignee).bind(labels).bind((order as i64) * 30).bind(order as i64)
            .execute(db).await.unwrap();
    }
    id
}

#[tokio::test]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn duplicating_copies_subtasks_together_as_it_did_one_by_one() {
    let url = std::env::var("ONION_TEST_DATABASE_URL").expect("ONION_TEST_DATABASE_URL");
    let db = MySqlPool::connect(&url).await.unwrap();
    let s = workspaces(&db);
    people(&db).await;
    let label = sqlx::query("INSERT INTO flow_labels(workspace_id,business_id,name,color) VALUES(0,8811,'Print','#fff')")
        .execute(&db).await.unwrap().last_insert_id();
    let good = format!("[{label}]");
    for (kind, labels, copied, notified) in [
        ("task", good.as_str(), 5, 5),
        ("epic", good.as_str(), 5, 5),
        // The label was deleted, so that subtask cannot be copied but the others are.
        ("task", "[999999999]", 4, 4),
    ] {
        let mut kept = Vec::new();
        for together in [false, true] {
            let (p, _) = project(&db).await;
            let id = original(&db, p, kind, labels).await;
            if together {
                let copy = s.duplicate_task(CALLER, id, "", true).await.unwrap();
                assert_eq!(
                    (copy.title.as_str(), copy.assignee_name.as_str()),
                    ("Launch", "Two")
                );
            } else {
                let tasks = s.store.detail_tasks(8811, 881001, id).await.unwrap();
                let copy = s
                    .create_task(CALLER, 0, copy_input(&tasks[0], true, None))
                    .await;
                let copy = copy.unwrap().id;
                for child in &tasks[1..] {
                    let _ = s
                        .create_task(CALLER, 0, copy_input(child, true, Some(copy)))
                        .await;
                }
            }
            kept.push(stored(&db, p).await);
        }
        let [tasks, _, _, notifications, ..] = &kept[0];
        // The original and its six subtasks, then the copy and its own.
        assert_eq!(tasks.len(), 7 + 1 + copied, "{kind} {labels}");
        assert_eq!(notifications.len(), notified, "{kind} {labels}");
        assert_eq!(kept[0], kept[1], "{kind} {labels}");
    }
}
