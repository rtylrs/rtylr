use crate::{
    domain::{Change, Page},
    infrastructure::Store,
    wire::*,
};
#[tokio::test]
#[ignore = "isolated Flow schema"]
async fn project_purge_requires_archived_owned_board() -> sqlx::Result<()> {
    use crate::domain::{statuses::Error, Caller};
    use voxie_contracts::contracts::flow::project::v2::types::{
        CreateProjectRequest, UpdateProjectBody,
    };
    let s = Store(sqlx::MySqlPool::connect("mysql://root:fixture@127.0.0.1:33306/flowtest").await?);
    let c = Caller {
        user: 21,
        business: 127,
        team: false,
        admin: false,
    };
    let id = s
        .create_project(
            c,
            0,
            &CreateProjectRequest {
                name: "Board".into(),
                visibility: "private".into(),
                ..Default::default()
            },
        )
        .await?;
    assert_eq!(s.project(127, id).await?.member_count, 1);
    use voxie_contracts::contracts::flow::task::v2::types::CreateTaskRequest;
    let mut request = CreateTaskRequest {
        project_id: id,
        title: "Roadmap".into(),
        task_type: "epic".into(),
        ..Default::default()
    };
    crate::domain::hierarchy::prepare(&mut request).unwrap();
    let epic = s.insert_task(c, 0, &request, vec![]).await.unwrap().0;
    request.task_type = "task".into();
    request.title = "Ship".into();
    request.status = "done".into();
    request.effort_minutes = Some(45);
    request.parent_task_id = Some(epic);
    let child = s.insert_task(c, 0, &request, vec![]).await.unwrap().0;
    request.parent_task_id = Some(child);
    request.title = "Verify".into();
    request.status = "todo".into();
    request.effort_minutes = None;
    let sub = s.insert_task(c, 0, &request, vec![]).await.unwrap().0;
    let pair = crate::domain::cycles::dates("2030-01-01", "").unwrap();
    let launch = s
        .create_cycle(c, 0, Some(id), "Launch".into(), "Ship".into(), pair)
        .await
        .unwrap();
    assert_eq!(launch.end_date, "2030-01-15");
    let cycle = launch.id;
    let mut created = s.detail_tasks(127, 21, child).await?.remove(0);
    assert_eq!(created.epic_id, Some(epic));
    assert!(created.completed_at.is_some());
    s.attach_new_task(127, &mut created, None, Some(cycle), Some(8))
        .await;
    let placed = s.task_page(127, 21, &[child]).await?.remove(0);
    let report = s
        .project_cycles(127, id, Some(cycle), &Page::new(1, 1))
        .await?
        .0
        .remove(0);
    assert_eq!(
        (
            report.scope,
            report.completed,
            report.completed_points,
            report.estimate_minutes
        ),
        (1, 1, 8, 45)
    );
    assert_eq!(
        s.project_cycles(128, id, None, &Page::new(1, 1)).await?.1,
        0
    );
    assert_eq!(
        (placed.plan_rank, placed.story_points),
        (Some(1024), Some(8))
    );
    use voxie_contracts::contracts::flow::task::v2::types::UpdateTaskBody;
    let edit = UpdateTaskBody {
        description: Some("Test".into()),
        due_date: Some("2026-11-27".into()),
        focus_pin: Some(true),
        assignee_id: Some(31),
        ..Default::default()
    };
    s.edit_task(c, child, id, &edit, false).await.unwrap();
    let edited = s.task_page(127, 21, &[child]).await?.remove(0);
    assert_eq!(edited.due_date.as_deref(), Some("2026-11-27"));
    assert!(edited.focus_pin);
    assert!(
        s.legacy_project_member(Caller { user: 31, ..c }, id)
            .await?
    );
    let copy = crate::domain::hierarchy::copy_input(&edited, false, None);
    assert_eq!(copy.assignee_id, None);
    assert_eq!(copy.parent_task_id, Some(epic));
    let clear = UpdateTaskBody {
        due_date: Some("-".into()),
        assignee_id: Some(0),
        story_points: Some(0),
        cycle_id: Some(0),
        ..Default::default()
    };
    s.edit_task(c, child, id, &clear, false).await.unwrap();
    s.edit_memberships(127, child, id, &clear).await?;
    let cleared = s.task_page(127, 31, &[child]).await?.remove(0);
    assert_eq!(cleared.description, "Test");
    assert!(!cleared.focus_pin);
    assert_eq!(
        (
            cleared.assignee_id,
            cleared.due_date,
            cleared.cycle_id,
            cleared.story_points
        ),
        (None, None, None, None)
    );
    sqlx::query("INSERT INTO flow_time_logs(owner_id,business_id,task_id,user_id,duration_minutes) VALUES(21,127,?,21,7),(21,127,?,21,14)").bind(child).bind(sub).execute(&s.0).await?;
    let rollups = s.epic_rollups(127, id).await?;
    let page = Page::new(1, 1);
    assert_eq!(s.subtasks(127, epic, &page).await?.0[0].title, "Ship");
    assert_eq!(s.subtasks(127, child, &page).await?.0[0].title, "Verify");
    assert_eq!(
        (
            rollups[0].total_tasks,
            rollups[0].done_estimate_minutes,
            rollups[0].logged_minutes
        ),
        (1, 45, 21)
    );
    assert!(s.epic_rollups(128, id).await?.is_empty());
    assert!(matches!(
        s.move_under(c, child, Some(sub)).await,
        Err(crate::domain::statuses::Error::Invalid(_))
    ));
    assert!(s.move_under(c, epic, Some(child)).await.is_err());
    let foreign = Caller { business: 128, ..c };
    assert!(s.move_under(foreign, sub, None).await.is_err());
    s.move_under(c, sub, Some(epic)).await.unwrap();
    assert_eq!(s.subtasks(127, epic, &page).await?.1, 2);
    s.move_under(c, sub, Some(0)).await.unwrap();
    assert_eq!(s.subtasks(127, epic, &page).await?.1, 1);
    s.move_under(c, sub, Some(child)).await.unwrap();
    assert_eq!(s.subtasks(127, child, &page).await?.1, 1);
    assert_eq!(s.delete_task(128, epic).await?, 0);
    assert_eq!(s.delete_task(127, epic).await?, 1);
    assert_eq!(s.delete_task(127, epic).await?, 0);
    assert_eq!(s.subtasks(127, child, &page).await?.1, 1);
    let template = s
        .save_task_template(c, id, "bug", " Steps ")
        .await?
        .unwrap();
    assert_eq!(template.body, " Steps ");
    assert_eq!(
        s.save_task_template(c, id, "bug", "Reproduce")
            .await?
            .unwrap()
            .id,
        template.id
    );
    assert!(s.task_templates(128, id).await?.is_empty());
    assert!(s.save_task_template(c, id, "bug", "  ").await?.is_none());
    assert!(s.task_templates(127, id).await?.is_empty());
    assert!(matches!(
        s.purge_project(c, id).await,
        Err(Error::Conflict(_))
    ));
    s.update_project(
        127,
        id,
        &UpdateProjectBody {
            name: "Renamed".into(),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(
        s.workspace_projects(127, 0, &Page::new(1, 5)).await?.0[0].name,
        "Renamed"
    );
    s.archive_project(127, id, false).await.unwrap();
    assert!(matches!(
        s.purge_project(Caller { user: 22, ..c }, id).await,
        Err(Error::Denied)
    ));
    assert_eq!(s.purge_project(c, id).await.unwrap(), 0);
    assert!(matches!(
        s.project(127, id).await,
        Err(sqlx::Error::RowNotFound)
    ));
    let w = s.personal(c.business, c.user).await?;
    let (first, second) = tokio::join!(s.my_board(c, w), s.my_board(c, w));
    let (first, second) = (first?, second?);
    assert_eq!(first.0, second.0);
    assert_ne!(first.1, second.1);
    sqlx::query("UPDATE flow_projects SET name='Inbox' WHERE id=?")
        .bind(first.0)
        .execute(&s.0)
        .await?;
    assert_eq!(s.my_board(c, w).await?, (first.0, true));
    Ok(())
}
#[tokio::test]
#[ignore = "isolated Flow schema"]
async fn dashboard_keeps_counts_separate_from_assigned_work() -> sqlx::Result<()> {
    let s = Store(sqlx::MySqlPool::connect("mysql://root:fixture@127.0.0.1:33306/flowtest").await?);
    sqlx::query("INSERT INTO flow_tasks(business_id,workspace_id,project_id,owner_id,reporter_id,assignee_id,title,status,due_date,completed_at) VALUES
    (97,701,0,4,4,4,'Assigned','todo','2020-01-02',NULL),
    (97,701,0,4,4,5,'Other','todo',NULL,NULL),
    (97,701,0,4,4,4,'Recent','done',NULL,UTC_TIMESTAMP()),
    (97,701,0,4,4,4,'Old','done',NULL,'2020-01-02'),
    (97,702,0,4,4,4,'Elsewhere','in_progress',NULL,NULL),
    (98,701,0,4,4,4,'Foreign','todo',NULL,NULL)").execute(&s.0).await?;
    let stats = s.dashboard(97, 4, Some(701)).await?;
    assert_eq!(
        (
            stats.open_tasks,
            stats.in_progress_tasks,
            stats.overdue_tasks
        ),
        (2, 0, 1)
    );
    assert_eq!(
        stats
            .my_tasks
            .iter()
            .map(|t| t.title.as_str())
            .collect::<Vec<_>>(),
        ["Assigned", "Recent"]
    );
    assert_eq!(
        stats.my_tasks[0].due_date.as_deref(),
        Some("2020-01-02T00:00:00Z")
    );
    let business = s.dashboard(97, 4, None).await?;
    assert_eq!(
        (business.in_progress_tasks, business.my_tasks.len()),
        (1, 3)
    );
    Ok(())
}
#[tokio::test]
#[ignore = "isolated Flow schema"]
async fn custom_fields_preserve_retained_values_and_clear_removed_options() {
    use crate::domain::{
        fields::{normalize, Error, Field, FieldOption},
        Caller,
    };
    let s = Store(
        sqlx::MySqlPool::connect("mysql://root:fixture@127.0.0.1:33306/flowtest")
            .await
            .unwrap(),
    );
    let c = Caller {
        business: 95,
        user: 22,
        team: false,
        admin: false,
    };
    let p=sqlx::query("INSERT INTO flow_projects(workspace_id,business_id,owner_id,created_by,name) VALUES(0,95,22,22,'Fields')").execute(&s.0).await.unwrap().last_insert_id() as i64;
    let mut f = Field {
        project_id: p,
        name: "Tags".into(),
        r#type: "multi_select".into(),
        options: ["Alpha", "Beta"]
            .map(|label| FieldOption {
                label: label.into(),
                ..Default::default()
            })
            .to_vec(),
        default_values: vec!["alpha".into(), " Alpha ".into()],
        ..Default::default()
    };
    normalize(&mut f, &[]).unwrap();
    let mut saved = s.save_field(c, &f, &[]).await.unwrap();
    let a = saved.options[0].id.clone();
    let b = saved.options[1].id.clone();
    assert_eq!(saved.default_values, vec![a.clone()]);
    assert!(matches!(
        s.save_field(c, &f, &[]).await,
        Err(Error::Conflict(_))
    ));
    assert!(matches!(s.field(96, saved.id).await, Err(Error::Missing)));
    for values in [vec![a.clone()], vec![a, b.clone()]] {
        let task=sqlx::query("INSERT INTO flow_tasks(project_id,workspace_id,owner_id,business_id,title,reporter_id) VALUES(?,0,22,95,'Tagged',22)").bind(p).execute(&s.0).await.unwrap().last_insert_id() as i64;
        let input = voxie_contracts::contracts::flow::task::v2::types::TaskFieldValueInput {
            field_id: Some(saved.id),
            values: values.clone(),
            ..Default::default()
        };
        let result = s
            .write_values(95, p, task, vec![(&saved, input)])
            .await
            .unwrap();
        assert_eq!(result[&saved.id.to_string()].values, values);
        assert!(matches!(
            s.write_values(96, p, task, vec![]).await,
            Err(Error::Denied)
        ));
    }
    assert_eq!(s.fields(c, p).await.unwrap()[0].value_count, 2);
    let clauses =
        serde_json::json!([{"field_id":saved.id.to_string(),"op":"any","values":[b.clone()]}]);
    let mut query =
        crate::domain::task_query::Query::parse("task", &clauses.to_string(), "").unwrap();
    query.resolve(std::slice::from_ref(&saved)).unwrap();
    let filter = voxie_contracts::contracts::flow::task::v2::types::ListTasksRequest {
        project_id: Some(p),
        ..Default::default()
    };
    let (tasks, count) = s
        .business_tasks(c, false, &filter, &query, &Page::new(1, 10))
        .await
        .unwrap();
    assert_eq!(count, 1);
    assert_eq!(tasks[0].field_values[&saved.id.to_string()].values.len(), 2);
    assert_eq!(
        s.business_tasks(
            Caller { user: 23, ..c },
            false,
            &filter,
            &query,
            &Page::new(1, 10)
        )
        .await
        .unwrap()
        .1,
        0
    );
    let previous = saved.options.clone();
    saved.options.remove(0);
    saved.options[0].label = "Renamed".into();
    saved.default_values.clear();
    let removed = normalize(&mut saved, &previous).unwrap();
    s.save_field(c, &saved, &removed).await.unwrap();
    let values = sqlx::query_scalar::<_, sqlx::types::Json<Vec<String>>>(
        "SELECT value_json FROM flow_task_field_values WHERE field_id=?",
    )
    .bind(saved.id)
    .fetch_all(&s.0)
    .await
    .unwrap();
    assert_eq!(values.len(), 1);
    assert_eq!(values[0].0, vec![b]);
    assert!(matches!(
        s.reorder_fields(95, p, &[saved.id, saved.id]).await,
        Err(Error::Invalid(_))
    ));
    assert_eq!(s.delete_field(95, saved.id).await.unwrap(), 1);
    assert!(s.fields(c, p).await.unwrap().is_empty());
}
#[tokio::test]
#[ignore = "isolated Flow schema"]
async fn milestones_scope_dates_and_archived_tasks() -> sqlx::Result<()> {
    use crate::domain::Caller;
    use voxie_contracts::contracts::flow::milestone::v2::types::Milestone;
    let s = Store(sqlx::MySqlPool::connect("mysql://root:fixture@127.0.0.1:33306/flowtest").await?);
    let c = Caller {
        business: 93,
        user: 18,
        admin: false,
        team: false,
    };
    let p=sqlx::query("INSERT INTO flow_projects(workspace_id,business_id,owner_id,created_by,name) VALUES(930,93,18,18,'Release')").execute(&s.0).await?.last_insert_id() as i64;
    sqlx::query("INSERT INTO flow_project_members(project_id,user_id,role) VALUES(?,19,'member'),(?,20,'viewer')").bind(p).bind(p).execute(&s.0).await?;
    assert!(s.project_writer(Caller { user: 19, ..c }, p, false).await?);
    assert!(!s.project_writer(Caller { user: 19, ..c }, p, true).await?);
    assert!(!s.project_writer(Caller { user: 20, ..c }, p, false).await?);
    let mut m = Milestone {
        project_id: p,
        name: "Launch".into(),
        target_date: "2020-03-01".into(),
        ..Default::default()
    };
    m.id = s.create_milestone(c, Some(930), &m).await?;
    for archived in [true, false] {
        let task=sqlx::query("INSERT INTO flow_tasks(project_id,workspace_id,owner_id,business_id,title,reporter_id,archived,status,due_date) VALUES(?,930,18,93,'Task',18,?,?,'2020-02-01')").bind(p).bind(archived).bind(if archived{"done"}else{"todo"}).execute(&s.0).await?.last_insert_id();
        sqlx::query("INSERT INTO flow_milestone_tasks VALUES(?,?)")
            .bind(m.id)
            .bind(task)
            .execute(&s.0)
            .await?;
    }
    let page = Page::new(1, 10);
    let (legacy, total) = s.milestones(c, Some(930), None, &page).await?;
    assert_eq!(
        (total, legacy[0].progress, legacy[0].status.as_str()),
        (1, 50, "at_risk")
    );
    let (modern, _) = s.milestones(c, None, None, &page).await?;
    assert_eq!(
        (
            modern[0].task_count,
            modern[0].overdue_count,
            modern[0].target_date.as_str()
        ),
        (1, 1, "")
    );
    assert!(s
        .milestones(Caller { user: 21, ..c }, None, None, &page)
        .await?
        .0
        .is_empty());
    assert_eq!(s.milestone_project(94, m.id).await?, 0);
    m.target_date = "2030-04-02".into();
    assert!(s.update_milestone(93, &m, true).await?);
    assert_eq!(
        s.milestones(c, None, None, &page).await?.0[0].target_date,
        m.target_date
    );
    assert_eq!(
        s.milestones(c, Some(930), None, &page).await?.0[0].target_date,
        "2020-03-01"
    );
    assert!(s.delete_milestone(93, p, m.id).await?);
    assert!(
        sqlx::query("SELECT 1 FROM flow_milestone_tasks WHERE milestone_id=?")
            .bind(m.id)
            .fetch_optional(&s.0)
            .await?
            .is_none()
    );
    Ok(())
}
#[tokio::test]
#[ignore = "isolated Flow schema"]
async fn project_statuses_keep_existing_boards_and_validate_reorders() {
    use crate::{
        domain::{
            statuses::{template, Error},
            Caller,
        },
        status::StatusTemplateItem as Item,
    };
    let s = Store(
        sqlx::MySqlPool::connect("mysql://root:fixture@127.0.0.1:33306/flowtest")
            .await
            .unwrap(),
    );
    let caller = Caller {
        user: 8,
        business: 81,
        admin: false,
        team: false,
    };
    let project=sqlx::query("INSERT INTO flow_projects(workspace_id,business_id,owner_id,created_by,name) VALUES(0,81,8,8,'Project')").execute(&s.0).await.unwrap().last_insert_id() as i64;
    let seeded = s.statuses(caller, project).await.unwrap();
    assert_eq!(seeded.iter().filter(|s| s.is_default).count(), 1);
    let mut items = vec![Item {
        name: " Complete ".into(),
        bucket: "done".into(),
        ..Default::default()
    }];
    template(&mut items).unwrap();
    s.replace_template(81, &items).await.unwrap();
    assert_eq!(s.status_template(81).await.unwrap()[0].name, "Complete");
    assert_eq!(s.statuses(caller, project).await.unwrap(), seeded);
    let column = voxie_contracts::contracts::flow::project::v1::types::ProjectColumn {
        project_id: project,
        name: " Review queue ".into(),
        ..Default::default()
    };
    assert!(matches!(
        s.create_column(caller, column.clone(), true).await,
        Err(Error::Invalid(_))
    ));
    let col = s.create_column(caller, column, false).await.unwrap();
    assert_eq!(col.name, "Review queue");
    assert_eq!(col.color, "#6b7280");
    assert!(matches!(
        s.delete_column(
            Caller {
                business: 82,
                ..caller
            },
            col.id
        )
        .await,
        Err(Error::Denied)
    ));
    s.update_column(caller, col.id, "Review", "", -1)
        .await
        .unwrap();
    let (cols, total) = s.columns(caller, project, 1, 0).await.unwrap();
    assert_eq!(total, seeded.len() as i64 + 1);
    assert_eq!(cols[0].name, "Review");
    assert_eq!(cols[0].color, col.color);
    s.delete_column(caller, col.id).await.unwrap();
    assert!(matches!(
        s.save_status(
            Caller { user: 9, ..caller },
            project,
            None,
            items[0].clone(),
            true
        )
        .await,
        Err(Error::Denied)
    ));
    let saved = s
        .save_status(caller, project, None, items[0].clone(), true)
        .await
        .unwrap();
    assert!(matches!(
        s.save_status(caller, project, None, items[0].clone(), true)
            .await,
        Err(Error::Duplicate)
    ));
    assert!(matches!(
        s.reorder(caller, project, &[saved.id, saved.id]).await,
        Err(Error::Invalid(_))
    ));
    let mut ids = vec![saved.id];
    ids.extend(seeded.iter().map(|v| v.id));
    let rows = s.reorder(caller, project, &ids).await.unwrap();
    assert!(rows[0].is_default);
    assert_eq!(rows[0].id, saved.id);
    assert!(rows[1..].iter().all(|v| !v.is_default));
    let todo = rows.iter().find(|v| v.legacy_status == "todo").unwrap();
    let blocker=sqlx::query("INSERT INTO flow_tasks(project_id,workspace_id,owner_id,business_id,title,reporter_id,status_id) VALUES(?,0,8,81,'Blocker',8,?)").bind(project).bind(todo.id).execute(&s.0).await.unwrap().last_insert_id() as i64;
    let dependent=sqlx::query("INSERT INTO flow_tasks(project_id,workspace_id,owner_id,business_id,title,reporter_id,status_id,assignee_id) VALUES(?,0,8,81,'Dependent',8,?,9)").bind(project).bind(todo.id).execute(&s.0).await.unwrap().last_insert_id() as i64;
    use crate::domain::relations::Edge;
    let edge = Edge::new(blocker, dependent, "blocks".into(), "outward").unwrap();
    s.add_edge(caller, &edge, true).await.unwrap();
    s.add_edge(caller, &edge, true).await.unwrap();
    let reverse = Edge::new(blocker, dependent, "blocks".into(), "inward").unwrap();
    assert!(matches!(
        s.add_edge(caller, &reverse, false).await,
        Err(Error::Conflict(_))
    ));
    let pair = Edge::new(dependent, blocker, "relates".into(), "").unwrap();
    let relation = s.add_edge(caller, &pair, false).await.unwrap();
    assert!(matches!(
        s.add_edge(caller, &pair, false).await,
        Err(Error::Duplicate)
    ));
    assert_eq!(s.relations(81, dependent).await.unwrap().len(), 2);
    assert!(matches!(
        s.remove_edge(82, dependent, relation).await,
        Err(Error::Missing)
    ));
    s.remove_edge(81, dependent, relation).await.unwrap();
    assert!(matches!(
        s.delete_status(caller, todo.id, 0).await,
        Err(Error::Conflict(_))
    ));
    assert!(matches!(
        s.set_status(
            Caller {
                business: 82,
                ..caller
            },
            blocker,
            saved.id
        )
        .await,
        Err(Error::Denied)
    ));
    assert_eq!(
        s.set_status(caller, blocker, saved.id).await.unwrap(),
        ("done".into(), true, true)
    );
    assert_eq!(
        s.unblocked_ids(81, vec![blocker]).await.unwrap(),
        vec![dependent]
    );
    assert_eq!(
        s.set_status(caller, blocker, saved.id).await.unwrap(),
        ("done".into(), false, false)
    );
    let (_, moved, _) = s.delete_status(caller, saved.id, todo.id).await.unwrap();
    assert_eq!(moved, 1);
    let history = sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM flow_task_activity WHERE task_id=? AND action='status_changed'",
    )
    .bind(blocker)
    .fetch_one(&s.0)
    .await
    .unwrap();
    assert_eq!(history, 2);
    assert!(matches!(
        s.move_card(caller, blocker, todo.id, &[blocker, blocker])
            .await,
        Err(Error::Invalid(_))
    ));
    assert!(matches!(
        s.move_card(caller, blocker, todo.id, &[blocker, i64::MAX])
            .await,
        Err(Error::Invalid(_))
    ));
    s.move_card(caller, blocker, todo.id, &[dependent, blocker])
        .await
        .unwrap();
    assert_eq!(
        sqlx::query_scalar::<_, i32>("SELECT sort_order FROM flow_tasks WHERE id=?")
            .bind(blocker)
            .fetch_one(&s.0)
            .await
            .unwrap(),
        2
    );
    let activity = s.task_history(81, blocker).await.unwrap();
    assert_eq!(activity[0].new_value, todo.name);
    assert_eq!(activity[1].new_value, saved.name);
    use crate::domain::ProjectSetting::*;
    let board = s.project(81, project).await.unwrap();
    assert_eq!((board.task_count, board.completed_count), (2, 0));
    assert!(s.project_visible(caller, &board).await.unwrap());
    sqlx::raw_sql("CREATE TABLE hr_staff(id BIGINT,business_id BIGINT,user_id BIGINT,department_id BIGINT,manager_staff_id BIGINT,status VARCHAR(20));
        CREATE TABLE hr_departments(id BIGINT,business_id BIGINT,manager_staff_id BIGINT);
        INSERT INTO hr_staff VALUES(1,81,8,NULL,2,'active'),(2,81,12,NULL,NULL,'active')").execute(&s.0).await.unwrap();
    let manager = Caller { user: 12, ..caller };
    let page = Page::new(1, 10);
    let rel = s
        .manual_release(caller, project, "v2.1", &[dependent, dependent, i64::MAX])
        .await
        .unwrap()
        .unwrap();
    assert_eq!(rel.tasks.len(), 1);
    assert!(rel.named_after_version);
    sqlx::query("UPDATE flow_tasks SET story_points=5 WHERE id=?")
        .bind(dependent)
        .execute(&s.0)
        .await
        .unwrap();
    let (assigned, total) = s.assigned_ids(81, 9, &page).await.unwrap();
    let filter = voxie_contracts::contracts::flow::task::v1::types::ListTasksRequest {
        project_id: Some(project),
        assignee_id: Some(9),
        ..Default::default()
    };
    assert!(s.legacy_project_member(caller, project).await.unwrap());
    assert_eq!(
        s.legacy_task_ids(81, 0, &filter, &page).await.unwrap(),
        (vec![dependent], 1)
    );
    assert_eq!(s.legacy_task_ids(82, 0, &filter, &page).await.unwrap().1, 0);
    assert_eq!(total, 1);
    let tasks = s.task_page(81, 9, &assigned).await.unwrap();
    assert_eq!(tasks[0].story_points, Some(5));
    assert_eq!(tasks[0].released_version.as_deref(), Some("v2.1"));
    assert!(tasks[0].blocked);
    assert!(s.legacy_status(caller, blocker, "done").await.unwrap().2);
    let finished = s.task_page(81, 9, &[blocker]).await.unwrap();
    assert!(finished[0].completed_at.is_some());
    assert!(!s.legacy_status(caller, blocker, "done").await.unwrap().1);
    s.legacy_status(caller, blocker, "todo").await.unwrap();
    let reopened = s.task_page(81, 9, &[blocker]).await.unwrap();
    assert!(reopened[0].completed_at.is_none());
    assert_eq!(reopened[0].section_id, Some(todo.id));
    let detail = s.detail_tasks(81, 9, dependent).await.unwrap();
    assert_eq!(detail[0].dependencies, vec![blocker]);
    assert!(matches!(
        s.detail_tasks(82, 9, dependent).await,
        Err(sqlx::Error::RowNotFound)
    ));
    let (hits, total) = s.search_tasks(caller, None, "Depend", &page).await.unwrap();
    assert_eq!(total, 1);
    assert_eq!(hits[0].id, dependent);
    assert!(s
        .manual_release(caller, project, "v2.2", &[dependent])
        .await
        .unwrap()
        .is_none());
    s.save_changelog(81, rel.id, "Team", "Clients", "en")
        .await
        .unwrap();
    assert_eq!(
        s.changelog(81, rel.id, false)
            .await
            .unwrap()
            .changelog_internal,
        ""
    );
    assert_eq!(
        s.changelog(81, rel.id, true)
            .await
            .unwrap()
            .changelog_internal,
        "Team"
    );
    s.release_internal(81, rel.id, dependent, true)
        .await
        .unwrap();
    assert!(s.undo_release(82, rel.id).await.is_err());
    let (releases, total) = s.releases(81, project, &page).await.unwrap();
    assert_eq!(total, 1);
    assert!(releases[0].tasks[0].internal_only);
    assert_eq!(s.undo_release(81, rel.id).await.unwrap(), vec![dependent]);
    let (reports, total) = s
        .projects(manager, Some(Default::default()), &page)
        .await
        .unwrap();
    assert_eq!(total, 1);
    assert!(reports[0].visible_via_report);
    let admin = Caller {
        user: 13,
        admin: true,
        team: true,
        ..caller
    };
    assert!(s
        .projects(admin, Some(Default::default()), &page)
        .await
        .unwrap()
        .0
        .is_empty());
    assert!(s.project_visible(admin, &board).await.unwrap());
    assert!(s
        .search_tasks(admin, None, "Depend", &page)
        .await
        .unwrap()
        .0
        .is_empty());
    assert_eq!(s.project_assignees(81, project).await.unwrap(), vec![9]);
    s.archive_project(82, project, false).await.unwrap();
    assert!(s.project(81, project).await.unwrap().archived_at.is_none());
    s.archive_project(81, project, false).await.unwrap();
    let (bin, total) = s.projects(admin, None, &page).await.unwrap();
    assert_eq!(total, 1);
    assert!(bin[0].archived_at.is_some() && bin[0].purge_at.is_some());
    assert_eq!(s.projects(manager, None, &page).await.unwrap().1, 0);
    s.archive_project(81, project, true).await.unwrap();
    assert!(s.project(81, project).await.unwrap().purge_at.is_none());
    assert!(matches!(
        s.project(82, project).await,
        Err(sqlx::Error::RowNotFound)
    ));
    let board = s
        .apply_setting(caller, &board, Developer(true), "")
        .await
        .unwrap();
    assert!(board.developer_mode);
    let board = s
        .apply_setting(caller, &board, Points("linear".into()), "")
        .await
        .unwrap();
    assert_eq!(board.points_scale, "linear");
    let count=sqlx::query_scalar::<_,i64>("SELECT COUNT(*) FROM flow_outbox WHERE business_id=81 AND subject_id=? AND JSON_UNQUOTE(payload->'$.app')='flow'").bind(project).fetch_one(&s.0).await.unwrap();
    assert_eq!(count, 2);
    let foreign = Caller {
        business: 82,
        ..caller
    };
    assert!(!s
        .change_project_member(foreign, project, 9, Some("admin"), true)
        .await
        .unwrap());
    assert!(s
        .change_project_member(caller, project, 9, Some("member"), true)
        .await
        .unwrap());
    assert!(s
        .change_project_member(caller, project, 9, Some("viewer"), false)
        .await
        .unwrap());
    let (roster, total) = s
        .project_roster(caller, project, &page, false)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(total, 1);
    assert_eq!(roster[0].role, "viewer");
    assert!(!s.transfer_project(foreign, project, 9).await.unwrap());
    assert!(s
        .change_project_member(caller, project, 9, None, false)
        .await
        .unwrap());
    assert!(!s
        .change_project_member(caller, project, 9, None, false)
        .await
        .unwrap());
    assert!(s.task_history(82, blocker).await.unwrap().is_empty());
    let last = rows
        .iter()
        .find(|r| r.bucket == "done" && r.id != saved.id)
        .unwrap();
    assert!(matches!(
        s.delete_status(caller, last.id, todo.id).await,
        Err(Error::Conflict(_))
    ));
    sqlx::raw_sql("CREATE TABLE hub_notification_follows(business_id BIGINT,app VARCHAR(16),subject_type VARCHAR(32),subject_id BIGINT,user_id BIGINT,following BOOLEAN,reason VARCHAR(16),PRIMARY KEY(business_id,app,subject_type,subject_id,user_id));
        CREATE TABLE hub_notification_levels(business_id BIGINT,app VARCHAR(16),scope_type VARCHAR(32),scope_id BIGINT,user_id BIGINT,level VARCHAR(16));").execute(&s.0).await.unwrap();
    for (user, following) in [(9, true), (9, false), (10, true)] {
        s.follow_task(Caller { user, ..caller }, dependent, following)
            .await
            .unwrap()
    }
    sqlx::query("INSERT INTO hub_notification_levels VALUES(81,'flow','project',?,10,'mute'),(81,'flow','project',?,11,'all')").bind(project).bind(project).execute(&s.0).await.unwrap();
    let notice = s.task_notice(81, dependent).await.unwrap();
    s.auto_follow(81, dependent, &[9], "mentioned").await;
    assert_eq!(
        s.task_followers(81, &notice, true).await.unwrap(),
        vec![8, 11]
    );
    assert_eq!(
        s.task_followers(81, &notice, false).await.unwrap(),
        vec![8, 10, 11]
    );
}
#[tokio::test]
#[ignore = "isolated Flow schema"]
async fn saved_views_filter_private_rows_and_scope_replacements() -> sqlx::Result<()> {
    use voxie_contracts::contracts::flow::view::v2::types::View;
    let s = Store(sqlx::MySqlPool::connect("mysql://root:fixture@127.0.0.1:33306/flowtest").await?);
    let w = s.personal(63, 17).await?;
    let page = Page::new(1, 50);
    let private = View {
        name: "Private".into(),
        visibility: "private".into(),
        filters: r#"{"priority":1}"#.into(),
        ..Default::default()
    };
    let created = s.create_view(63, 17, Some(w), private).await?;
    let mut shared = s
        .create_view(
            63,
            17,
            None,
            View {
                name: "Team".into(),
                filters: "null".into(),
                ..Default::default()
            },
        )
        .await?;
    let (visible, total) = s.views(63, 18, Some(w), &page).await?;
    assert!(visible.is_empty());
    assert_eq!(total, 1);
    let (views, total) = s.views(63, 18, None, &page).await?;
    assert_eq!(total, 1);
    assert_eq!(views[0].id, shared.id);
    assert_eq!(views[0].sort_dir, "asc");
    assert_eq!(s.views(63, 17, None, &page).await?.1, 2);
    assert!(!s.delete_view(64, 17, created.id).await?);
    shared.name = "Renamed".into();
    assert!(!s.update_view(63, 18, shared.clone()).await?);
    assert!(s.update_view(63, 17, shared.clone()).await?);
    assert!(!s.update_view(63, 17, shared).await?);
    assert!(s.delete_view(63, 17, created.id).await?);
    Ok(())
}
#[tokio::test]
#[ignore = "isolated Flow schema"]
async fn work_type_hierarchy_and_archival() {
    use crate::domain::TypeError;
    use voxie_contracts::contracts::flow::time::v2::types::WorkType;
    let s = Store(
        sqlx::MySqlPool::connect("mysql://root:fixture@127.0.0.1:33306/flowtest")
            .await
            .unwrap(),
    );
    let node = |name: &str, parent_id| WorkType {
        name: name.into(),
        parent_id,
        ..Default::default()
    };
    let root = s.save_type(51, node("Client", None)).await.unwrap();
    let child = s
        .save_type(51, node("Design", Some(root.id)))
        .await
        .unwrap();
    assert!(matches!(
        s.save_type(52, node("Other", Some(root.id))).await,
        Err(TypeError::MissingParent)
    ));
    assert!(matches!(
        s.save_type(51, node("Nested", Some(child.id))).await,
        Err(TypeError::TooDeep)
    ));
    assert!(!s.archive_type(52, child.id).await.unwrap());
    assert!(s.archive_type(51, child.id).await.unwrap());
    assert!(!s.archive_type(51, child.id).await.unwrap());
    assert_eq!(s.work_types(51, false).await.unwrap().len(), 1);
    let all = s.work_types(51, true).await.unwrap();
    assert!(all
        .iter()
        .any(|t| t.id == child.id && t.archived && t.parent_id == Some(root.id)));
}
#[tokio::test]
#[ignore = "isolated Flow schema"]
async fn directory_permission_and_leave_override_work_mode() -> sqlx::Result<()> {
    let s = Store(sqlx::MySqlPool::connect("mysql://root:fixture@127.0.0.1:33306/flowtest").await?);
    sqlx::raw_sql(r#"CREATE TABLE hr_employees(id BIGINT,business_id BIGINT,user_id BIGINT,first_name VARCHAR(24),last_name VARCHAR(24),status VARCHAR(24),created_at DATETIME,location_id BIGINT);
        INSERT INTO hr_employees VALUES(1,41,7,'Alex','A','active','2024-01-01',NULL),(2,41,8,'Sam','B','probation','2024-01-02',NULL),(3,42,9,'Other','C','active','2024-01-03',NULL);
        CREATE TABLE hr_roles(id BIGINT,business_id BIGINT,permissions JSON);
        CREATE TABLE hr_employee_roles(employee_id BIGINT,business_id BIGINT,role_id BIGINT);
        INSERT INTO hr_roles VALUES(1,41,'{"view_directory":true}');
        INSERT INTO hr_employee_roles VALUES(1,41,1);
        CREATE TABLE hr_leave_requests(id BIGINT,owner_id BIGINT,business_id BIGINT,employee_id BIGINT,leave_type_id BIGINT,start_date DATE,end_date DATE,total_days DECIMAL(10,2),notes TEXT,status VARCHAR(32),current_approval_level INT,rejection_reason TEXT,created_at DATETIME,updated_at DATETIME);
        INSERT INTO hr_leave_requests VALUES(1,41,41,2,1,'2024-01-01','2024-01-03',3,'','approved',1,'',NULL,NULL);
        INSERT INTO flow_work_days(business_id,employee_id,date,timezone,work_mode) VALUES(41,2,'2024-01-02','UTC','remote');
        INSERT INTO flow_projects(workspace_id,owner_id,business_id,name,created_by,visibility) VALUES(0,7,41,'Public',7,'public'),(0,7,41,'Private',7,'private'),(0,7,42,'Other',7,'public')"#).execute(&s.0).await?;
    assert!(s.presence(41, 8, "2024-01-02").await?.is_none());
    let entries = s.presence(41, 7, "2024-01-02").await?.unwrap().presence;
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].status, "on_leave");
    assert_eq!(entries[1].status, "not_started");
    let projects = s.public_projects(41, 7).await?;
    assert_eq!(projects.len(), 1);
    assert_eq!(projects[0].name, "Public");
    work_days(&s).await?;
    sqlx::raw_sql("ALTER TABLE hr_employees ADD hourly_rate DECIMAL(14,2);
        UPDATE hr_employees SET hourly_rate=10.00 WHERE id=1;
        INSERT INTO hr_time_entries(owner_id,business_id,employee_id,project_id,date,duration_minutes,is_billable) VALUES
        (7,41,1,981,'2025-01-01',1,1),(7,41,1,981,'2025-01-02',1,1),
        (7,41,2,981,'2025-01-01',20,1),(7,41,2,981,'2025-01-02',10,1),
        (7,41,1,981,'2025-01-03',60,0),(7,41,3,981,'2025-01-01',60,1)").execute(&s.0).await?;
    let hr = onion_hr_timesheets::infrastructure::SqlxTimesheetRepository::new(s.0.clone());
    let cost = hr.project_cost(41, 981).await?;
    assert_eq!(
        (
            cost.cents,
            cost.costed_minutes,
            cost.uncosted_minutes,
            cost.uncosted_employees
        ),
        (34, 2, 30, 1)
    );
    assert_eq!(hr.project_cost(42, 981).await?.cents, 0);
    let from = chrono::NaiveDate::from_ymd_opt(2024, 1, 1).unwrap();
    let to = chrono::NaiveDate::from_ymd_opt(2024, 1, 3).unwrap();
    let leave = s.approved_leave_dates(41, &[8], from, to).await?;
    assert_eq!(leave.get(&8).map(|days| days.len()), Some(3));
    assert!(s
        .approved_leave_dates(41, &[99], from, to)
        .await?
        .is_empty());
    Ok(())
}

async fn work_days(s: &Store) -> sqlx::Result<()> {
    use crate::{
        domain::{Caller, DayError, LineChange},
        time::*,
    };
    let caller = Caller {
        business: 41,
        user: 7,
        admin: true,
        team: true,
    };
    let date = "2024-01-02".parse::<chrono::NaiveDate>().unwrap();
    let input = UpsertWorkDayRequest {
        date: date.to_string(),
        timezone: "UTC".into(),
        work_mode: "onsite".into(),
        start_time: Some("22:00".into()),
        end_time: Some("06:00".into()),
        break_minutes: 60,
        ..Default::default()
    };
    let d = s.save_day(41, 7, date, input.clone()).await?.unwrap();
    assert_eq!(d.clocked_minutes, 420);
    assert!(s.work_day(42, 7, date).await?.0.is_none());
    sqlx::raw_sql("CREATE TABLE businesses(id BIGINT,owner_id BIGINT);
        CREATE TABLE authorization_business_members(business_id BIGINT,user_id BIGINT,status VARCHAR(32));
        CREATE TABLE users(id BIGINT,full_name VARCHAR(64));
        INSERT INTO businesses VALUES(41,7);
        INSERT INTO users VALUES(7,'Alex A');
        INSERT INTO flow_projects(id,workspace_id,owner_id,created_by,business_id,name) VALUES(9001,0,7,7,41,'Work');
        INSERT INTO flow_tasks(id,project_id,workspace_id,owner_id,business_id,reporter_id,title,assignee_id,start_date,due_date,effort_minutes,status) VALUES(9002,9001,0,7,41,7,'Estimate',7,'2024-01-02','2024-01-04',121,'todo')").execute(&s.0).await?;
    let fields = UpdateWorkDayLineRequest {
        project_id: Some(9001),
        task_id: Some(9002),
        duration_minutes: Some(90),
        description: "Example".into(),
        ..Default::default()
    };
    let add = || LineChange::Create(d.id, "retry".into(), fields.clone());
    assert!(matches!(
        s.write_line(Caller { user: 8, ..caller }, add()).await,
        Err(DayError::Missing)
    ));
    let saved = s.write_line(caller, add()).await.unwrap().0.unwrap();
    assert_eq!(
        s.write_line(caller, add()).await.unwrap().0.unwrap().id,
        saved.id
    );
    s.recalculate(caller, 9002).await?;
    let hours = "SELECT CAST(actual_hours AS CHAR) FROM flow_tasks WHERE id=9002";
    let before = sqlx::query_scalar::<_, Option<String>>(hours)
        .fetch_one(&s.0)
        .await?;
    assert!(before.is_none());
    let workspace = s.personal(41, 7).await?;
    sqlx::query("UPDATE flow_tasks SET workspace_id=? WHERE id=9002")
        .bind(workspace)
        .execute(&s.0)
        .await?;
    s.recalculate(caller, 9002).await?;
    assert_eq!(
        sqlx::query_scalar::<_, String>(hours)
            .fetch_one(&s.0)
            .await?,
        "1.50"
    );
    assert!(s.task_writer(caller, 9002, false).await?);
    assert!(s.task_member(caller, 9002).await?);
    let comment = s.add_comment(caller, 9002, "Original").await?;
    assert!(s
        .task_comments(caller.business, 9002)
        .await?
        .iter()
        .any(|item| item.id == comment && item.content == "Original"));
    assert_eq!(s.task_history(41, 9002).await?[0].new_value, "Original");
    assert!(
        !s.change_comment(Caller { user: 8, ..caller }, comment, None)
            .await?
    );
    assert!(
        !s.change_comment(
            Caller {
                business: 42,
                ..caller
            },
            comment,
            Some("Foreign")
        )
        .await?
    );
    assert!(s.change_comment(caller, comment, Some("Revised")).await?);
    assert!(!s.change_comment(caller, comment, Some("Revised")).await?);
    let revised = s.comment(caller, comment).await?;
    assert!(revised.is_edited);
    assert_eq!(revised.content, "Revised");
    assert!(s.change_comment(caller, comment, None).await?);
    let files = onion_cdn::file_links::FileLinks {
        base: "https://cdn.example.test".into(),
        secret: "fixture".into(),
    };
    let file_id = "3aa4c222-2a2f-436b-90d1-088b82f116f5";
    sqlx::query("CREATE TABLE cdn_files(file_uuid CHAR(36) PRIMARY KEY,business_id BIGINT,is_public BOOLEAN)").execute(&s.0).await?;
    sqlx::query("INSERT INTO cdn_files VALUES(?,41,FALSE)")
        .bind(file_id)
        .execute(&s.0)
        .await?;
    let raw = format!("/files/{file_id}?sig=expired");
    assert!(files.owned(&s.0, 42, &raw).await?.is_none());
    let canonical = files.owned(&s.0, 41, &raw).await?.unwrap();
    assert_eq!(canonical, format!("{}/files/{file_id}", files.base));
    assert_eq!(files.sign_for_business(&s.0, 42, &canonical).await?, "");
    let url = files.sign_for_business(&s.0, 41, &canonical).await?;
    assert!(url.starts_with(&format!("{canonical}?expires=")) && url.contains("&sig="));
    let attachment = s
        .add_attachment(
            caller,
            voxie_contracts::contracts::flow::task::v2::types::CreateAttachmentRequest {
                task_id: 9002,
                name: "Notes".into(),
                url: canonical.clone(),
                size: Some(1024),
            },
        )
        .await?;
    assert_eq!(s.attachments(9002).await?[0].url, canonical);
    assert!(
        !s.remove_attachment(
            Caller {
                business: 42,
                ..caller
            },
            attachment
        )
        .await?
    );
    assert!(s.remove_attachment(caller, attachment).await?);
    assert!(s.attachments(9002).await?.is_empty());
    let (mut link, _) =
        crate::domain::links::classify("https://github.com/example/repo/issues/8").unwrap();
    link.task_id = 9002;
    let stored = s.add_link(caller, link).await?.unwrap();
    assert_eq!(stored.r#ref, "example/repo#8");
    assert!(s.links(42, Some(9002), None, None).await?.is_empty());
    assert_eq!(
        s.links(41, Some(9002), None, Some(&stored.url)).await?[0].id,
        stored.id
    );
    s.delete_link(caller, &stored).await?;
    assert!(s.links(41, Some(9002), None, None).await?.is_empty());
    let events = s.task_history(41, 9002).await?;
    assert_eq!(events[0].old_value, stored.r#ref);
    assert_eq!(events[1].new_value, stored.r#ref);
    let log = s.add_log(caller, 9002, 30, "Investigation").await?;
    let logs = s.time_logs(9002).await?;
    assert_eq!(logs[0].id, log);
    assert_eq!(logs[0].duration_minutes, 30);
    assert_eq!(
        sqlx::query_scalar::<_, String>(hours)
            .fetch_one(&s.0)
            .await?,
        "2.00"
    );
    assert!(
        !s.remove_log(
            Caller {
                user: 8,
                admin: true,
                ..caller
            },
            log
        )
        .await?
    );
    assert!(
        !s.remove_log(
            Caller {
                business: 42,
                ..caller
            },
            log
        )
        .await?
    );
    assert!(s.remove_log(caller, log).await?);
    assert!(s.time_logs(9002).await?.is_empty());
    assert_eq!(
        sqlx::query_scalar::<_, String>(hours)
            .fetch_one(&s.0)
            .await?,
        "1.50"
    );
    let (day, lines) = s.work_day(41, 7, date).await?;
    assert_eq!(lines.len(), 1);
    assert_eq!(day.unwrap().gap_minutes, 330);
    let page = Page::new(1, 20);
    assert_eq!(
        s.days(41, 7, date, date, &page).await?.0[0].logged_minutes,
        90
    );
    let (team, total) = s.team_days(caller, None, date, date, &page).await?;
    assert_eq!(total, 2);
    assert_eq!(team[0].user_id, Some(8));
    assert_eq!(team[1].user_id, Some(7));
    let limited = Caller {
        admin: false,
        team: false,
        ..caller
    };
    let (projects, people) = s.managed_roster(limited, true).await?;
    assert_eq!(people, vec![7]);
    let mut tasks = s.planned_tasks(limited, projects, date, date).await?;
    let days = crate::domain::planning::distribute(
        &mut tasks,
        date,
        date,
        crate::domain::planning::weekdays("").unwrap(),
    );
    assert_eq!(days[0].planned_minutes, 41);
    assert_eq!(tasks[0].assignee_name, "Alex A");
    let edited = s
        .write_line(
            caller,
            LineChange::Edit(
                saved.id,
                UpdateWorkDayLineRequest {
                    duration_minutes: Some(45),
                    ..fields.clone()
                },
            ),
        )
        .await
        .unwrap();
    assert_eq!(edited.0.unwrap().duration_minutes, 45);
    s.write_line(caller, LineChange::Remove(saved.id))
        .await
        .unwrap();
    assert!(s.work_day(41, 7, date).await?.1.is_empty());
    sqlx::query("UPDATE flow_work_days SET status='approved' WHERE id=?")
        .bind(d.id)
        .execute(&s.0)
        .await?;
    assert!(s.save_day(41, 7, date, input).await?.is_none());
    assert!(matches!(
        s.write_line(caller, add()).await,
        Err(DayError::Locked)
    ));
    Ok(())
}
#[tokio::test]
#[ignore = "isolated Flow schema"]
async fn labels_enforce_task_roles_and_allow_retaining_deleted_labels() -> sqlx::Result<()> {
    use crate::domain::LabelChange::*;
    let s = Store(sqlx::MySqlPool::connect("mysql://root:fixture@127.0.0.1:33306/flowtest").await?);
    let w = s.personal(21, 27).await?;
    assert_eq!(s.personal(21, 27).await?, w);
    let legacy = s.create_label(21, w, "Legacy".into(), "red".into()).await?;
    let shared = s
        .create_label(21, 0, "Shared".into(), "blue".into())
        .await?;
    let foreign = s.create_label(22, 0, "Other".into(), "blue".into()).await?;
    assert_eq!(s.labels(21, Some(w), &Page::new(1, 10)).await?.1, 1);
    assert_eq!(s.labels(21, None, &Page::new(1, 10)).await?.1, 2);
    assert!(!s.mutate_label(21, 27, foreign.id, None).await?);
    sqlx::raw_sql("INSERT INTO flow_projects(id,workspace_id,owner_id,business_id,name,created_by) VALUES(101,0,27,21,'Example',27);
        INSERT INTO flow_project_members(project_id,user_id,role) VALUES (101,28,'viewer'),(101,29,'member');
        INSERT INTO flow_tasks(id,project_id,workspace_id,owner_id,business_id,title,reporter_id,assignee_id) VALUES(102,101,0,27,21,'Task',27,29)").execute(&s.0).await?;
    assert_eq!(
        s.set_labels(21, 28, 102, false, &[shared.id]).await?,
        Denied
    );
    assert_eq!(
        s.set_labels(22, 27, 102, true, &[foreign.id]).await?,
        Denied
    );
    assert_eq!(
        s.set_labels(21, 29, 102, false, &[foreign.id]).await?,
        Unknown
    );
    assert_eq!(
        s.set_labels(21, 29, 102, false, &[shared.id]).await?,
        Updated(Some(29))
    );
    assert!(s.mutate_label(21, 27, shared.id, None).await?);
    let ids = [shared.id, legacy.id];
    assert_eq!(
        s.set_labels(21, 27, 102, false, &ids).await?,
        Updated(Some(29))
    );
    assert_eq!(s.set_labels(21, 27, 102, false, &ids).await?, Unchanged);
    Ok(())
}
#[tokio::test]
#[ignore = "isolated Flow schema"]
async fn workspace_membership_and_default_are_tenant_scoped() -> sqlx::Result<()> {
    let s = Store(sqlx::MySqlPool::connect("mysql://root:fixture@127.0.0.1:33306/flowtest").await?);
    let input = |name: &str| CreateWorkspaceRequest {
        name: name.into(),
        description: "Example".into(),
        icon: "X".into(),
        color: "#4583C4".into(),
    };
    let w = s.create(11, 7, input("First")).await?;
    assert!(w.is_default);
    assert!(!s.create(11, 7, input("Second")).await?.is_default);
    assert!(s.create(12, 7, input("Other")).await?.is_default);
    assert!(s.admin(11, w.id, 7, false).await?);
    assert!(!s.admin(12, w.id, 7, true).await?);
    assert!(s.change(w.id, 9, Change::Add("viewer")).await?);
    assert!(!s.admin(11, w.id, 9, false).await?);
    assert!(s.change(w.id, 9, Change::Update("admin")).await?);
    assert!(s.change(w.id, 9, Change::Update("admin")).await?);
    assert!(s.admin(11, w.id, 9, false).await?);
    assert!(s.change(w.id, 9, Change::Remove).await?);
    assert!(!s.change(w.id, 9, Change::Remove).await?);
    assert!(!s.admin(11, w.id, 9, false).await?);
    s.delete(12, w.id).await?;
    sqlx::query("UPDATE flow_workspaces SET updated_at=NULL,icon=NULL WHERE id=?")
        .bind(w.id)
        .execute(&s.0)
        .await?;
    let result = s.list(11, Page::new(1, 1)).await?;
    assert!(result.pagination.unwrap().has_next);
    assert_eq!(result.workspaces[0].name, "First");
    assert_eq!(result.workspaces[0].updated_at, "0001-01-01T00:00:00Z");
    assert!(result.workspaces[0].icon.is_empty());
    Ok(())
}
#[tokio::test]
#[ignore = "isolated Flow schema"]
async fn cycles_plan_move_complete_capacity_and_delete() -> sqlx::Result<()> {
    use crate::domain::{
        cycles::{self, Decision, Error as CycleError},
        Caller,
    };
    let s = Store(sqlx::MySqlPool::connect("mysql://root:fixture@127.0.0.1:33306/flowtest").await?);
    let caller = Caller {
        business: 144,
        user: 41,
        admin: false,
        team: false,
    };
    let pid=sqlx::query("INSERT INTO flow_projects(workspace_id,business_id,owner_id,created_by,name) VALUES(0,144,41,41,'Cycle Board')").execute(&s.0).await?.last_insert_id() as i64;
    s.statuses(caller, pid).await.unwrap();
    sqlx::query("INSERT INTO flow_project_members(project_id,user_id,role) VALUES(?,42,'member')")
        .bind(pid)
        .execute(&s.0)
        .await?;
    let mut ids = Vec::new();
    for (title, assignee, status, effort, points) in [
        ("One", Some(42i64), "todo", Some(60i32), Some(5i32)),
        ("Two", Some(42), "in_progress", Some(90), Some(8)),
        ("Three", None, "todo", Some(30), Some(3)),
    ] {
        let id = sqlx::query("INSERT INTO flow_tasks(project_id,workspace_id,owner_id,business_id,title,reporter_id,assignee_id,status,effort_minutes,story_points) VALUES(?,0,41,144,?,41,?,?,?,?)")
            .bind(pid)
            .bind(title)
            .bind(assignee)
            .bind(status)
            .bind(effort)
            .bind(points)
            .execute(&s.0)
            .await?
            .last_insert_id() as i64;
        ids.push(id);
    }
    let child = sqlx::query("INSERT INTO flow_tasks(project_id,workspace_id,owner_id,business_id,title,reporter_id,parent_task_id,status) VALUES(?,0,41,144,'Child',41,?,'todo')")
        .bind(pid)
        .bind(ids[1])
        .execute(&s.0)
        .await?
        .last_insert_id() as i64;
    let cycle1 = s
        .create_cycle(
            caller,
            0,
            Some(pid),
            "Sprint".into(),
            "Goal".into(),
            cycles::dates("2030-01-01", "2030-01-15").unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(
        (
            cycle1.status.as_str(),
            cycle1.start_date.as_str(),
            cycle1.end_date.as_str()
        ),
        ("upcoming", "2030-01-01", "2030-01-15")
    );
    assert_eq!(
        cycle1
            .totals
            .as_ref()
            .map(|t| (t.backlog, t.active, t.done, t.cancelled)),
        Some((0, 0, 0, 0))
    );
    s.update_cycle_v2(caller, cycle1.id, None, None, "Renamed", Some(""))
        .await
        .unwrap();
    let renamed = s.cycle_by_id(144, cycle1.id).await?.unwrap();
    assert_eq!(renamed.name, "Renamed");
    assert!(renamed.goal.is_empty());
    s.update_cycle_v2(caller, cycle1.id, None, None, "Sprint", Some("Goal"))
        .await
        .unwrap();
    let cycle2 = s
        .create_cycle(
            caller,
            0,
            Some(pid),
            "Second".into(),
            String::new(),
            cycles::dates("2030-02-01", "2030-02-15").unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(
        s.move_cycle_task(caller, ids[0], cycle1.id, 0, 0)
            .await
            .unwrap(),
        (pid, 1024)
    );
    assert_eq!(
        s.move_cycle_task(caller, ids[1], cycle1.id, 0, 0)
            .await
            .unwrap()
            .1,
        2048
    );
    assert_eq!(
        s.move_cycle_task(caller, ids[2], cycle1.id, ids[1], 0)
            .await
            .unwrap()
            .1,
        1536
    );
    assert_eq!(
        s.move_cycle_task(caller, child, cycle1.id, 0, 0)
            .await
            .unwrap()
            .1,
        3072
    );
    assert!(matches!(
        s.move_cycle_task(caller, ids[0], cycle1.id, ids[1], ids[2])
            .await,
        Err(CycleError::InvalidMove)
    ));
    assert!(matches!(
        s.move_cycle_task(caller, ids[0], cycle1.id, 999999, 0)
            .await,
        Err(CycleError::RankAnchor)
    ));
    assert!(matches!(
        s.move_cycle_task(caller, ids[0], 999999, 0, 0).await,
        Err(CycleError::NotFound)
    ));
    let moved = s.task_page(144, 41, &[ids[2]]).await?.remove(0);
    assert_eq!(
        (moved.cycle_id, moved.cycle_name.as_str(), moved.plan_rank),
        (Some(cycle1.id), "Sprint", Some(1536))
    );
    assert_eq!(
        s.move_cycle_task(caller, ids[0], 0, 0, 0).await.unwrap().1,
        1024
    );
    let backlog = s.task_page(144, 41, &[ids[0]]).await?.remove(0);
    assert_eq!((backlog.cycle_id, backlog.plan_rank), (None, Some(1024)));
    assert_eq!(
        s.move_cycle_task(caller, ids[0], cycle1.id, 0, 0)
            .await
            .unwrap()
            .1,
        4096
    );
    let (unfinished, total) = s
        .unfinished_tasks(144, cycle1.id, &Page::new(1, 10))
        .await
        .unwrap();
    assert_eq!(total, 4);
    assert_eq!(
        unfinished.iter().map(|t| t.task_id).collect::<Vec<_>>(),
        vec![ids[2], ids[1], child, ids[0]]
    );
    assert_eq!(
        unfinished
            .iter()
            .find(|t| t.task_id == child)
            .unwrap()
            .parent_title,
        "Two"
    );
    let data = s.capacity_data(caller, cycle1.id).await.unwrap();
    assert_eq!(data.project_members, vec![42]);
    assert_eq!(
        (data.start_date, data.end_date),
        (
            chrono::NaiveDate::from_ymd_opt(2030, 1, 1),
            chrono::NaiveDate::from_ymd_opt(2030, 1, 15)
        )
    );
    let load42 = data.loads.iter().find(|l| l.user_id == 42).unwrap();
    assert_eq!((load42.minutes, load42.task_count), (150, 2));
    let load0 = data.loads.iter().find(|l| l.user_id == 0).unwrap();
    assert_eq!((load0.minutes, load0.task_count), (30, 2));
    assert!(matches!(
        s.capacity_data(
            Caller {
                business: 145,
                ..caller
            },
            cycle1.id
        )
        .await,
        Err(CycleError::NotFound)
    ));
    let started = s
        .start_cycle(
            caller,
            cycle1.id,
            Some(chrono::NaiveDate::from_ymd_opt(2030, 1, 1).unwrap()),
            7,
            Some("New goal".into()),
        )
        .await
        .unwrap();
    assert_eq!(
        (
            started.status.as_str(),
            started.start_date.as_str(),
            started.end_date.as_str(),
            started.goal.as_str()
        ),
        ("active", "2030-01-01", "2030-01-08", "New goal")
    );
    assert!(!started.started_at.is_empty());
    assert!(started.completed_at.is_empty());
    assert!(matches!(
        s.start_cycle(caller, cycle1.id, None, 0, None).await,
        Err(CycleError::NotUpcoming)
    ));
    assert!(matches!(
        s.start_cycle(caller, cycle2.id, None, 0, None).await,
        Err(CycleError::AlreadyActive)
    ));
    assert!(matches!(
        s.complete_cycle(caller, cycle1.id, vec![]).await,
        Err(CycleError::Undecided(4))
    ));
    let unknown = vec![Decision {
        task_id: 999999,
        decision: "cancel".into(),
        to_cycle_id: 0,
    }];
    assert!(matches!(
        s.complete_cycle(caller, cycle1.id, unknown).await,
        Err(CycleError::Decision { outdated: true, .. })
    ));
    let no_target = vec![Decision {
        task_id: ids[0],
        decision: "move".into(),
        to_cycle_id: 0,
    }];
    assert!(matches!(
        s.complete_cycle(caller, cycle1.id, no_target).await,
        Err(CycleError::Decision {
            outdated: false,
            ..
        })
    ));
    let decisions = vec![
        Decision {
            task_id: ids[0],
            decision: "move".into(),
            to_cycle_id: cycle2.id,
        },
        Decision {
            task_id: ids[1],
            decision: "cancel".into(),
            to_cycle_id: 0,
        },
        Decision {
            task_id: ids[2],
            decision: "backlog".into(),
            to_cycle_id: 0,
        },
        Decision {
            task_id: child,
            decision: "backlog".into(),
            to_cycle_id: 0,
        },
    ];
    let completed = s
        .complete_cycle(caller, cycle1.id, decisions.clone())
        .await
        .unwrap();
    assert_eq!(completed.status, "completed");
    assert!(!completed.completed_at.is_empty());
    assert!(matches!(
        s.complete_cycle(caller, cycle1.id, vec![]).await,
        Err(CycleError::Completed)
    ));
    let moved = s.task_page(144, 41, &[ids[0]]).await?.remove(0);
    assert_eq!(
        (moved.cycle_id, moved.plan_rank),
        (Some(cycle2.id), Some(1024))
    );
    let cancelled = s.task_page(144, 41, &[ids[1]]).await?.remove(0);
    assert_eq!(
        (cancelled.status.as_str(), cancelled.cycle_id),
        ("cancelled", Some(cycle1.id))
    );
    assert!(cancelled.status_id.is_some());
    assert_eq!(cancelled.section_id, cancelled.status_id);
    assert!(cancelled.completed_at.is_none());
    let child_backlog = s.task_page(144, 41, &[child]).await?.remove(0);
    assert_eq!(
        (child_backlog.cycle_id, child_backlog.plan_rank),
        (None, Some(1024))
    );
    let t3_backlog = s.task_page(144, 41, &[ids[2]]).await?.remove(0);
    assert_eq!((t3_backlog.cycle_id, t3_backlog.plan_rank), (None, Some(0)));
    let history=sqlx::query_as::<_,(String,String,String)>("SELECT action,COALESCE(old_value,''),COALESCE(new_value,'') FROM flow_task_activity WHERE task_id=? ORDER BY id")
        .bind(ids[1]).fetch_all(&s.0).await?;
    assert!(history
        .iter()
        .any(|h| { h.0 == "status_changed" && h.1 == "In Progress" && h.2 == "Cancelled" }));
    let history=sqlx::query_as::<_,(String,String,String)>("SELECT action,COALESCE(old_value,''),COALESCE(new_value,'') FROM flow_task_activity WHERE task_id=? ORDER BY id")
        .bind(ids[0]).fetch_all(&s.0).await?;
    assert!(history
        .iter()
        .any(|h| h.0 == "cycle_changed" && h.1 == "Sprint" && h.2 == "Second"));
    let history=sqlx::query_as::<_,(String,String,String)>("SELECT action,COALESCE(old_value,''),COALESCE(new_value,'') FROM flow_task_activity WHERE task_id=? ORDER BY id")
        .bind(child).fetch_all(&s.0).await?;
    assert!(history
        .iter()
        .any(|h| h.0 == "cycle_changed" && h.1 == "Sprint" && h.2.is_empty()));
    let carry: (Option<i64>, String, Option<i64>)=sqlx::query_as("SELECT to_cycle_id,decision,created_by FROM flow_cycle_carryovers WHERE business_id=144 AND cycle_id=? AND task_id=?")
        .bind(cycle1.id).bind(ids[0]).fetch_one(&s.0).await?;
    assert_eq!(carry, (Some(cycle2.id), "move".into(), Some(41)));
    let carried_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM flow_cycle_carryovers WHERE business_id=144 AND cycle_id=?",
    )
    .bind(cycle1.id)
    .fetch_one(&s.0)
    .await?;
    assert_eq!(carried_count, 4);
    let report2 = s
        .project_cycles(144, pid, Some(cycle2.id), &Page::new(1, 1))
        .await?
        .0
        .remove(0);
    assert_eq!(
        (
            report2.scope,
            report2.committed_points,
            report2.estimate_minutes
        ),
        (1, 5, 60)
    );
    assert_eq!(report2.carried_over.len(), 1);
    assert_eq!(report2.carried_over[0].from_cycle_id, cycle1.id);
    assert_eq!(report2.carried_over[0].from_cycle_name, "Sprint");
    assert_eq!(report2.carried_over[0].task_ids, vec![ids[0]]);
    let started2 = s
        .start_cycle(caller, cycle2.id, None, 0, None)
        .await
        .unwrap();
    assert_eq!(started2.status, "active");
    assert!(matches!(
        s.complete_cycle(caller,cycle2.id,vec![Decision{task_id:ids[0],decision:"move".into(),to_cycle_id:cycle1.id}]).await,
        Err(CycleError::Decision{outdated:true,reason}) if reason=="the target cycle is completed"
    ));
    let completed2 = s
        .complete_cycle(
            caller,
            cycle2.id,
            vec![Decision {
                task_id: ids[0],
                decision: "cancel".into(),
                to_cycle_id: 0,
            }],
        )
        .await
        .unwrap();
    assert_eq!(completed2.status, "completed");
    s.delete_cycle(caller, cycle2.id).await.unwrap();
    assert!(s.cycle_by_id(144, cycle2.id).await?.is_none());
    let carried: Option<i64>=sqlx::query_scalar("SELECT to_cycle_id FROM flow_cycle_carryovers WHERE business_id=144 AND cycle_id=? AND task_id=?")
        .bind(cycle1.id).bind(ids[0]).fetch_one(&s.0).await?;
    assert_eq!(carried, None);
    let removed: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM flow_cycle_carryovers WHERE business_id=144 AND cycle_id=?",
    )
    .bind(cycle2.id)
    .fetch_one(&s.0)
    .await?;
    assert_eq!(removed, 0);
    let after_delete = s.task_page(144, 41, &[ids[0]]).await?.remove(0);
    assert_eq!(
        (
            after_delete.cycle_id,
            after_delete.plan_rank,
            after_delete.status.as_str()
        ),
        (None, Some(1024), "cancelled")
    );
    assert!(matches!(
        s.delete_cycle(
            Caller {
                business: 145,
                ..caller
            },
            cycle1.id
        )
        .await,
        Err(CycleError::NotFound)
    ));
    Ok(())
}
#[tokio::test]
#[ignore = "isolated Flow schema"]
async fn github_installations_repositories_links_and_pull_requests() -> sqlx::Result<()> {
    use crate::domain::github::Error as GitHubError;
    let s = Store(sqlx::MySqlPool::connect("mysql://root:fixture@127.0.0.1:33306/flowtest").await?);
    let pid = sqlx::query(
        "INSERT INTO flow_projects(workspace_id,business_id,owner_id,created_by,name) VALUES(0,147,41,41,'GitHub Board')",
    )
    .execute(&s.0)
    .await?
    .last_insert_id() as i64;
    s.create_github_installation(147, 5001, "acme", "Organization", 41)
        .await
        .unwrap();
    assert!(matches!(
        s.create_github_installation(148, 5001, "other", "User", 41)
            .await,
        Err(GitHubError::InstallationClaimed)
    ));
    let installation = s.github_installation(147).await.unwrap().unwrap();
    assert_eq!(
        (
            installation.business_id,
            installation.installation_id,
            installation.account_login.as_str(),
            installation.account_type.as_str(),
            installation.installed_by,
            installation.suspended
        ),
        (147, 5001, "acme", "Organization", 41, false)
    );
    assert!(s.github_installation(149).await.unwrap().is_none());
    s.update_github_installation_account(147, 5001, "acme-renamed", "User")
        .await
        .unwrap();
    let installation = s.github_installation(147).await.unwrap().unwrap();
    assert_eq!(
        (
            installation.account_login.as_str(),
            installation.account_type.as_str()
        ),
        ("acme-renamed", "User")
    );
    s.replace_project_repositories(
        147,
        pid,
        5001,
        41,
        &[
            (10, "acme/zeta".into(), false),
            (11, "acme/alpha".into(), true),
        ],
    )
    .await
    .unwrap();
    let repositories = s.list_project_repositories(147, pid).await.unwrap();
    assert_eq!(
        repositories
            .iter()
            .map(|repo| (repo.repository_id, repo.full_name.as_str(), repo.private))
            .collect::<Vec<_>>(),
        vec![(11, "acme/alpha", true), (10, "acme/zeta", false)]
    );
    assert!(repositories[0].created_at.ends_with('Z'));
    let other = sqlx::query(
        "INSERT INTO flow_projects(workspace_id,business_id,owner_id,created_by,name) VALUES(0,148,41,41,'Other GitHub Board')",
    )
    .execute(&s.0)
    .await?
    .last_insert_id() as i64;
    s.replace_project_repositories(148, other, 5001, 41, &[(10, "acme/zeta".into(), false)])
        .await
        .unwrap();
    assert_eq!(
        s.list_project_repositories(147, pid).await.unwrap().len(),
        2
    );
    assert_eq!(
        s.list_project_repositories(148, other).await.unwrap().len(),
        1
    );

    s.replace_github_user_link(147, 41, 583231, "octocat", "https://avatars/a")
        .await
        .unwrap();
    assert!(matches!(
        s.replace_github_user_link(147, 42, 583231, "other", "")
            .await,
        Err(GitHubError::AccountLinkedElsewhere)
    ));
    s.replace_github_user_link(147, 41, 583232, "octocat2", "https://avatars/b")
        .await
        .unwrap();
    let link = s.github_user_link(147, 41).await.unwrap().unwrap();
    assert_eq!(
        (
            link.github_user_id,
            link.login.as_str(),
            link.avatar_url.as_str()
        ),
        (583232, "octocat2", "https://avatars/b")
    );
    assert!(link.created_at.ends_with('Z'));
    assert!(s.github_user_link(147, 42).await.unwrap().is_none());
    s.delete_github_user_link(147, 41).await.unwrap();
    assert!(s.github_user_link(147, 41).await.unwrap().is_none());

    let task = sqlx::query(
        "INSERT INTO flow_tasks(project_id,workspace_id,owner_id,business_id,title,reporter_id) VALUES(?,0,41,147,'Tracked',41)",
    )
    .bind(pid)
    .execute(&s.0)
    .await?
    .last_insert_id() as i64;
    sqlx::query("INSERT INTO flow_task_links(task_id,business_id,url,kind,ref,title,state,added_by) VALUES(?,147,'https://github.com/acme/repo/pull/7','github_pr','acme/repo#7','Tracked','open',41),(?,147,'https://github.com/acme/repo/pull/8','github_pr','acme/repo#8','Pending','open',41)")
        .bind(task)
        .bind(task)
        .execute(&s.0)
        .await?;
    sqlx::query("INSERT INTO flow_github_pull_requests(business_id,repository_id,repo_full_name,number,title,state,head_sha) VALUES(147,10,'acme/repo',7,'Live PR','open','abc123')")
        .execute(&s.0)
        .await?;
    sqlx::query("INSERT INTO flow_github_checks(business_id,repository_id,head_sha,external_id,name,status,conclusion,details_url,updated_at) VALUES(147,10,'abc123','1','build','completed','success','', '2026-01-01 00:00:00'),(147,10,'abc123','2','build','completed','failure','', '2026-01-02 00:00:00'),(147,10,'abc123','3','test','in_progress','', 'https://checks/3', '2026-01-02 00:00:00')")
        .execute(&s.0)
        .await?;
    sqlx::query("INSERT INTO flow_github_deployments(business_id,repository_id,external_id,source,sha,pr_number,environment,production,state,url,log_url,updated_at) VALUES(147,10,'deploy:1','deployment','abc123',7,'preview','0','building','https://old','https://old/log','2026-01-01 00:00:00'),(147,10,'deploy:2','deployment','abc123',7,'preview','0','ready','https://new','https://new/log','2026-01-02 00:00:00'),(147,10,'deploy:3','deployment','abc123',7,'production','1','ready','https://prod','','2026-01-03 00:00:00'),(147,10,'comment:1:preview','comment','',7,'pr-7','0','ready','https://bot','','2026-01-04 00:00:00'),(147,10,'comment:2:preview','comment','',7,'pr-7','0','ready','https://bot2','','2026-01-05 00:00:00')")
        .execute(&s.0)
        .await?;
    let prs = s.github_task_pull_requests(147, task, true).await.unwrap();
    assert_eq!(prs.len(), 2);
    assert_eq!(
        (
            prs[0].reference.as_str(),
            prs[0].title.as_str(),
            prs[0].known,
            prs[0].checks_state.as_str(),
            prs[0].checks.len()
        ),
        ("acme/repo#7", "Live PR", true, "failing", 2)
    );
    let build = prs[0].checks.iter().find(|c| c.name == "build").unwrap();
    assert_eq!(
        (
            build.status.as_str(),
            build.conclusion.as_str(),
            build.updated_at.as_str()
        ),
        ("completed", "failure", "2026-01-02T00:00:00Z")
    );
    assert_eq!(
        prs[0]
            .previews
            .iter()
            .map(|preview| (
                preview.environment.as_str(),
                preview.url.as_str(),
                preview.source.as_str()
            ))
            .collect::<Vec<_>>(),
        vec![
            ("pr-7", "https://bot2", "comment"),
            ("pr-7", "https://bot", "comment"),
            ("preview", "https://new", "deployment")
        ]
    );
    assert_eq!(
        (
            prs[1].reference.as_str(),
            prs[1].title.as_str(),
            prs[1].known,
            prs[1].checks_state.as_str()
        ),
        ("acme/repo#8", "Pending", false, "none")
    );
    let without_previews = s.github_task_pull_requests(147, task, false).await.unwrap();
    assert!(without_previews[0].previews.is_empty());
    s.delete_github_installation(147).await.unwrap();
    assert!(s.github_installation(147).await.unwrap().is_none());
    assert!(s
        .list_project_repositories(147, pid)
        .await
        .unwrap()
        .is_empty());
    Ok(())
}
#[tokio::test]
#[ignore = "isolated Flow schema"]
async fn github_webhook_persists_delivery_effects_and_releases() -> sqlx::Result<()> {
    use crate::domain::github_webhook::{
        CheckUpdate, CommentDeletion, DeploymentUpdate, PullRequestUpdate, ReleaseUpdate,
        WebhookEffect,
    };
    use chrono::{Duration, NaiveDate};
    let s = Store(sqlx::MySqlPool::connect("mysql://root:fixture@127.0.0.1:33306/flowtest").await?);
    let business = 982001i64;
    let other_business = 982002i64;
    let installation_id = 98200101i64;
    let repository_id = 9820011i64;
    for business_id in [business, other_business] {
        sqlx::query("DELETE FROM flow_github_webhook_deliveries WHERE delivery_id LIKE ?")
            .bind(format!("test-rs-{business_id}-%"))
            .execute(&s.0)
            .await?;
        for statement in [
            "DELETE rt FROM flow_release_tasks rt JOIN flow_releases r ON r.id=rt.release_id WHERE r.business_id=?",
            "DELETE FROM flow_releases WHERE business_id=?",
            "DELETE FROM flow_github_deployments WHERE business_id=?",
            "DELETE FROM flow_github_checks WHERE business_id=?",
            "DELETE FROM flow_github_pull_requests WHERE business_id=?",
            "DELETE FROM flow_github_user_links WHERE business_id=?",
            "DELETE FROM flow_task_links WHERE business_id=?",
            "DELETE FROM flow_tasks WHERE business_id=?",
            "DELETE FROM flow_project_repositories WHERE business_id=?",
            "DELETE FROM flow_github_installations WHERE business_id=?",
            "DELETE FROM flow_projects WHERE business_id=?",
        ] {
            sqlx::query(statement)
                .bind(business_id)
                .execute(&s.0)
                .await?;
        }
    }
    s.create_github_installation(business, installation_id, "acme", "Organization", 41)
        .await
        .unwrap();
    let project_id = sqlx::query(
        "INSERT INTO flow_projects(workspace_id,business_id,owner_id,created_by,name) VALUES(0,?,41,41,'GitHub Webhook')",
    )
    .bind(business)
    .execute(&s.0)
    .await?
    .last_insert_id() as i64;
    sqlx::query(
        "INSERT INTO flow_project_repositories (business_id,project_id,installation_id,repository_id,full_name,added_by) VALUES (?, ?, ?, ?, 'acme/web', 41)",
    )
    .bind(business)
    .bind(project_id)
    .bind(installation_id)
    .bind(repository_id)
    .execute(&s.0)
    .await?;
    let task_id = sqlx::query(
        "INSERT INTO flow_tasks(project_id,workspace_id,owner_id,business_id,title,reporter_id) VALUES(?,0,41,?,'Webhook Task',41)",
    )
    .bind(project_id)
    .bind(business)
    .execute(&s.0)
    .await?
    .last_insert_id() as i64;
    sqlx::query(
        "INSERT INTO flow_task_links(task_id,business_id,url,kind,ref,title,state,added_by) VALUES(?,?,'https://github.com/acme/web/pull/7','github_pr','acme/web#7','Webhook Task','open',41)",
    )
    .bind(task_id)
    .bind(business)
    .execute(&s.0)
    .await?;
    sqlx::query(
        "INSERT INTO flow_github_webhook_deliveries (delivery_id,business_id,event,received_at) VALUES (?,?,'push','2020-01-01 00:00:00')",
    )
    .bind(format!("test-rs-{business}-old"))
    .bind(business)
    .execute(&s.0)
    .await?;
    sqlx::query(
        "INSERT INTO flow_github_deployments (business_id,repository_id,external_id,source,sha,environment,state,url,updated_at) VALUES (?,?,'deployment:old','deployment','old','Preview','ready','https://old','2020-01-01 00:00:00')",
    )
    .bind(business)
    .bind(repository_id)
    .execute(&s.0)
    .await?;

    let installed = s
        .github_installation_by_installation_id(installation_id)
        .await?
        .expect("installation");
    assert_eq!(
        (installed.business_id, installed.installation_id),
        (business, installation_id)
    );
    assert_eq!(
        s.list_installation_project_repository_ids(business, installation_id)
            .await?,
        vec![repository_id]
    );

    let t0 = NaiveDate::from_ymd_opt(2026, 12, 1)
        .and_then(|date| date.and_hms_opt(10, 0, 0))
        .unwrap();
    let t1 = t0 + Duration::hours(1);
    let t2 = t0 + Duration::hours(2);
    let delivery1 = format!("test-rs-{business}-1");
    let mut effect = WebhookEffect {
        delivery_id: delivery1.clone(),
        event: "pull_request".into(),
        business_id: business,
        installation_id,
        received_at: t0,
        pull_requests: vec![PullRequestUpdate {
            repository_id,
            repo_full_name: "acme/web".into(),
            number: 7,
            title: "Login".into(),
            state: "merged".into(),
            head_sha: "head1".into(),
            head_ref: "fix/7".into(),
            html_url: "https://github.com/acme/web/pull/7".into(),
            merged_at: Some(t0),
            merge_commit_sha: "m7".into(),
        }],
        checks: vec![CheckUpdate {
            repository_id,
            head_sha: "head1".into(),
            external_id: "run:11".into(),
            name: "build".into(),
            status: "completed".into(),
            conclusion: "failure".into(),
            details_url: "https://ci.example/run/11".into(),
        }],
        deployments: vec![DeploymentUpdate {
            repository_id,
            external_id: "deployment:31".into(),
            source: "deployment".into(),
            sha: "head1".into(),
            reference: "main".into(),
            pr_number: 0,
            environment: "Preview".into(),
            production: false,
            state: "ready".into(),
            url: "https://preview.example".into(),
            log_url: "https://preview.example/log".into(),
            source_updated_at: None,
        }],
        deleted_comments: vec![CommentDeletion {
            repository_id,
            comment_id: 880,
            pr_number: 7,
        }],
        ..Default::default()
    };
    assert!(!s.apply_github_webhook(&effect).await?);
    let old_delivery: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM flow_github_webhook_deliveries WHERE delivery_id = ?",
    )
    .bind(format!("test-rs-{business}-old"))
    .fetch_one(&s.0)
    .await?;
    assert_eq!(old_delivery, 0);
    let old_deployment: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM flow_github_deployments WHERE business_id = ? AND external_id = 'deployment:old'",
    )
    .bind(business)
    .fetch_one(&s.0)
    .await?;
    assert_eq!(old_deployment, 0);
    let pr_row: (String, String, String, String, String, String) = sqlx::query_as(
        "SELECT title,state,head_sha,head_ref,COALESCE(DATE_FORMAT(merged_at,'%Y-%m-%dT%H:%i:%sZ'),''),merge_commit_sha FROM flow_github_pull_requests WHERE business_id = ? AND repository_id = ? AND number = 7",
    )
    .bind(business)
    .bind(repository_id)
    .fetch_one(&s.0)
    .await?;
    assert_eq!(
        pr_row,
        (
            "Login".into(),
            "merged".into(),
            "head1".into(),
            "fix/7".into(),
            "2026-12-01T10:00:00Z".into(),
            "m7".into()
        )
    );
    let link_state: String = sqlx::query_scalar(
        "SELECT state FROM flow_task_links WHERE business_id = ? AND task_id = ?",
    )
    .bind(business)
    .bind(task_id)
    .fetch_one(&s.0)
    .await?;
    assert_eq!(link_state, "merged");
    let check_row: (String, String, String) = sqlx::query_as(
        "SELECT status,conclusion,details_url FROM flow_github_checks WHERE business_id = ? AND repository_id = ? AND head_sha = 'head1' AND external_id = 'run:11'",
    )
    .bind(business)
    .bind(repository_id)
    .fetch_one(&s.0)
    .await?;
    assert_eq!(
        check_row,
        (
            "completed".into(),
            "failure".into(),
            "https://ci.example/run/11".into()
        )
    );
    let deployment_row: (String, String, String, String, bool) = sqlx::query_as(
        "SELECT state,url,source,ref,production FROM flow_github_deployments WHERE business_id = ? AND repository_id = ? AND external_id = 'deployment:31'",
    )
    .bind(business)
    .bind(repository_id)
    .fetch_one(&s.0)
    .await?;
    assert_eq!(
        deployment_row,
        (
            "ready".into(),
            "https://preview.example".into(),
            "deployment".into(),
            "main".into(),
            false
        )
    );
    let installation = s.github_installation(business).await.unwrap().unwrap();
    assert_eq!(installation.last_webhook_event, "pull_request");
    assert!(installation.last_webhook_at.is_some());
    let candidates = s
        .unreleased_merged_pull_requests(business, repository_id, t0, 50)
        .await?;
    assert_eq!(candidates.len(), 1);
    assert_eq!(
        (
            candidates[0].number,
            candidates[0].merge_commit_sha.as_str()
        ),
        (7, "m7")
    );
    assert!(s
        .unreleased_merged_pull_requests(other_business, repository_id, t0, 50)
        .await?
        .is_empty());
    let changed = s.tasks_linked_to_github_change(&effect).await?;
    assert!(changed
        .iter()
        .any(|task| task.id == task_id && task.project_id == project_id));

    effect.pull_requests[0].title = "Changed".into();
    assert!(s.apply_github_webhook(&effect).await?);
    let unchanged_title: String = sqlx::query_scalar(
        "SELECT title FROM flow_github_pull_requests WHERE business_id = ? AND repository_id = ? AND number = 7",
    )
    .bind(business)
    .bind(repository_id)
    .fetch_one(&s.0)
    .await?;
    assert_eq!(unchanged_title, "Login");

    let effect2 = WebhookEffect {
        delivery_id: format!("test-rs-{business}-2"),
        event: "deployment_status".into(),
        business_id: business,
        installation_id,
        received_at: t1,
        checks: vec![CheckUpdate {
            repository_id,
            head_sha: "head1".into(),
            external_id: "run:11".into(),
            name: "build".into(),
            status: "in_progress".into(),
            conclusion: String::new(),
            details_url: String::new(),
        }],
        deployments: vec![DeploymentUpdate {
            repository_id,
            external_id: "deployment:31".into(),
            source: "deployment".into(),
            sha: String::new(),
            reference: String::new(),
            pr_number: 0,
            environment: "Preview".into(),
            production: false,
            state: "building".into(),
            url: String::new(),
            log_url: String::new(),
            source_updated_at: None,
        }],
        releases: vec![ReleaseUpdate {
            repository_id,
            external_id: "deployment:31".into(),
            source: "deployment".into(),
            version: "v1.4".into(),
            environment: "Preview".into(),
            url: "https://preview.example".into(),
            released_at: t1,
            pr_numbers: vec![7],
        }],
        ..Default::default()
    };
    assert!(!s.apply_github_webhook(&effect2).await?);
    let check_row: (String, String, String) = sqlx::query_as(
        "SELECT status,conclusion,details_url FROM flow_github_checks WHERE business_id = ? AND repository_id = ? AND head_sha = 'head1' AND external_id = 'run:11'",
    )
    .bind(business)
    .bind(repository_id)
    .fetch_one(&s.0)
    .await?;
    assert_eq!(
        check_row,
        (
            "completed".into(),
            "failure".into(),
            "https://ci.example/run/11".into()
        )
    );
    let deployment_state: (String, String) = sqlx::query_as(
        "SELECT state,url FROM flow_github_deployments WHERE business_id = ? AND repository_id = ? AND external_id = 'deployment:31'",
    )
    .bind(business)
    .bind(repository_id)
    .fetch_one(&s.0)
    .await?;
    assert_eq!(
        deployment_state,
        ("ready".into(), "https://preview.example".into())
    );
    let release_row: (String, String, String, String) = sqlx::query_as(
        "SELECT version,source,environment,url FROM flow_releases WHERE business_id = ? AND project_id = ? AND external_id = 'deployment:31'",
    )
    .bind(business)
    .bind(project_id)
    .fetch_one(&s.0)
    .await?;
    assert_eq!(
        release_row,
        (
            "v1.4".into(),
            "deployment".into(),
            "Preview".into(),
            "https://preview.example".into()
        )
    );
    let released_tasks: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM flow_release_tasks rt JOIN flow_releases r ON r.id = rt.release_id WHERE r.business_id = ? AND r.external_id = 'deployment:31' AND rt.task_id = ?",
    )
    .bind(business)
    .bind(task_id)
    .fetch_one(&s.0)
    .await?;
    assert_eq!(released_tasks, 1);
    assert!(s
        .unreleased_merged_pull_requests(business, repository_id, t0, 50)
        .await?
        .is_empty());

    let effect3 = WebhookEffect {
        delivery_id: format!("test-rs-{business}-3"),
        event: "deployment_status".into(),
        business_id: business,
        installation_id,
        received_at: t2,
        releases: vec![ReleaseUpdate {
            repository_id,
            external_id: "deployment:31".into(),
            source: "deployment".into(),
            version: "v9".into(),
            environment: "Preview".into(),
            url: String::new(),
            released_at: t2,
            pr_numbers: vec![7],
        }],
        ..Default::default()
    };
    assert!(!s.apply_github_webhook(&effect3).await?);
    let release_rows: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM flow_releases WHERE business_id = ? AND project_id = ? AND external_id = 'deployment:31'",
    )
    .bind(business)
    .bind(project_id)
    .fetch_one(&s.0)
    .await?;
    assert_eq!(release_rows, 1);

    let suspend = WebhookEffect {
        delivery_id: format!("test-rs-{business}-4"),
        event: "installation".into(),
        business_id: business,
        installation_id,
        received_at: t2,
        set_suspended: true,
        suspended_at: Some(t1),
        ..Default::default()
    };
    assert!(!s.apply_github_webhook(&suspend).await?);
    assert!(
        s.github_installation(business)
            .await
            .unwrap()
            .unwrap()
            .suspended
    );
    let unsuspend = WebhookEffect {
        delivery_id: format!("test-rs-{business}-5"),
        event: "installation".into(),
        business_id: business,
        installation_id,
        received_at: t2,
        set_suspended: true,
        suspended_at: None,
        ..Default::default()
    };
    assert!(!s.apply_github_webhook(&unsuspend).await?);
    assert!(
        !s.github_installation(business)
            .await
            .unwrap()
            .unwrap()
            .suspended
    );

    s.replace_github_user_link(business, 41, 770099, "octocat", "")
        .await
        .unwrap();
    let revoke = WebhookEffect {
        delivery_id: format!("test-rs-{business}-6"),
        event: "github_app_authorization".into(),
        received_at: t2,
        revoke_github_user_id: 770099,
        ..Default::default()
    };
    assert!(!s.apply_github_webhook(&revoke).await?);
    assert!(s.github_user_link(business, 41).await.unwrap().is_none());

    let delete = WebhookEffect {
        delivery_id: format!("test-rs-{business}-7"),
        event: "installation".into(),
        business_id: business,
        installation_id,
        received_at: t2,
        delete_installation: true,
        ..Default::default()
    };
    assert!(!s.apply_github_webhook(&delete).await?);
    assert!(s.github_installation(business).await.unwrap().is_none());
    assert!(s
        .list_project_repositories(business, project_id)
        .await
        .unwrap()
        .is_empty());
    let surviving_links: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM flow_task_links WHERE business_id = ? AND task_id = ?",
    )
    .bind(business)
    .bind(task_id)
    .fetch_one(&s.0)
    .await?;
    assert_eq!(surviving_links, 1);
    Ok(())
}
#[tokio::test]
#[ignore = "isolated Flow schema"]
async fn github_webhook_links_fill_their_columns_and_one_more_fails_the_delivery(
) -> sqlx::Result<()> {
    use crate::domain::github_webhook::{
        CheckUpdate, PullRequestUpdate, ReleaseUpdate, WebhookEffect, MAX_CHECK_URL_LENGTH,
    };
    use crate::domain::links::web_url_within;
    use crate::domain::releases::MAX_RELEASE_URL_LENGTH;
    use chrono::{Duration, NaiveDate};
    let s = Store(sqlx::MySqlPool::connect("mysql://root:fixture@127.0.0.1:33306/flowtest").await?);
    let business = 982101i64;
    let installation_id = 98210101i64;
    let repository_id = 9821011i64;
    sqlx::query("DELETE FROM flow_github_webhook_deliveries WHERE delivery_id LIKE ?")
        .bind(format!("test-rs-{business}-%"))
        .execute(&s.0)
        .await?;
    for statement in [
        "DELETE rt FROM flow_release_tasks rt JOIN flow_releases r ON r.id=rt.release_id WHERE r.business_id=?",
        "DELETE FROM flow_releases WHERE business_id=?",
        "DELETE FROM flow_github_checks WHERE business_id=?",
        "DELETE FROM flow_github_pull_requests WHERE business_id=?",
        "DELETE FROM flow_task_links WHERE business_id=?",
        "DELETE FROM flow_tasks WHERE business_id=?",
        "DELETE FROM flow_project_repositories WHERE business_id=?",
        "DELETE FROM flow_github_installations WHERE business_id=?",
        "DELETE FROM flow_projects WHERE business_id=?",
    ] {
        sqlx::query(statement).bind(business).execute(&s.0).await?;
    }
    s.create_github_installation(business, installation_id, "acme", "Organization", 41)
        .await
        .unwrap();
    let project_id = sqlx::query(
        "INSERT INTO flow_projects(workspace_id,business_id,owner_id,created_by,name) VALUES(0,?,41,41,'Release Links')",
    )
    .bind(business)
    .execute(&s.0)
    .await?
    .last_insert_id() as i64;
    sqlx::query(
        "INSERT INTO flow_project_repositories (business_id,project_id,installation_id,repository_id,full_name,added_by) VALUES (?, ?, ?, ?, 'acme/web', 41)",
    )
    .bind(business)
    .bind(project_id)
    .bind(installation_id)
    .bind(repository_id)
    .execute(&s.0)
    .await?;
    let t0 = NaiveDate::from_ymd_opt(2026, 12, 1)
        .and_then(|date| date.and_hms_opt(10, 0, 0))
        .unwrap();
    let t1 = t0 + Duration::hours(1);
    let mut pull_requests = Vec::new();
    for number in [21i64, 22] {
        let task_id = sqlx::query(
            "INSERT INTO flow_tasks(project_id,workspace_id,owner_id,business_id,title,reporter_id) VALUES(?,0,41,?,'Release Link Task',41)",
        )
        .bind(project_id)
        .bind(business)
        .execute(&s.0)
        .await?
        .last_insert_id() as i64;
        sqlx::query(
            "INSERT INTO flow_task_links(task_id,business_id,url,kind,ref,title,state,added_by) VALUES(?,?,?,'github_pr',?,'Release Link Task','merged',41)",
        )
        .bind(task_id)
        .bind(business)
        .bind(format!("https://github.com/acme/web/pull/{number}"))
        .bind(format!("acme/web#{number}"))
        .execute(&s.0)
        .await?;
        pull_requests.push(PullRequestUpdate {
            repository_id,
            repo_full_name: "acme/web".into(),
            number,
            title: "Release Link Task".into(),
            state: "merged".into(),
            head_sha: format!("head{number}"),
            head_ref: "main".into(),
            html_url: format!("https://github.com/acme/web/pull/{number}"),
            merged_at: Some(t0),
            merge_commit_sha: format!("m{number}"),
        });
    }
    assert!(
        !s.apply_github_webhook(&WebhookEffect {
            delivery_id: format!("test-rs-{business}-1"),
            event: "pull_request".into(),
            business_id: business,
            installation_id,
            received_at: t0,
            pull_requests,
            ..Default::default()
        })
        .await?
    );

    let base = "https://acme.example/";
    let link = |length: usize| format!("{base}{}", "a".repeat(length - base.len()));
    let release = |delivery: &str, number: i64, url: String| WebhookEffect {
        delivery_id: format!("test-rs-{business}-{delivery}"),
        event: "deployment_status".into(),
        business_id: business,
        installation_id,
        received_at: t1,
        releases: vec![ReleaseUpdate {
            repository_id,
            external_id: format!("deployment:{number}"),
            source: "deployment".into(),
            version: format!("v{number}"),
            environment: "production".into(),
            url,
            released_at: t1,
            pr_numbers: vec![number],
        }],
        ..Default::default()
    };
    let check = |delivery: &str, url: String| WebhookEffect {
        delivery_id: format!("test-rs-{business}-{delivery}"),
        event: "check_run".into(),
        business_id: business,
        installation_id,
        received_at: t1,
        checks: vec![CheckUpdate {
            repository_id,
            head_sha: "head21".into(),
            external_id: "run:1".into(),
            name: "build".into(),
            status: "completed".into(),
            conclusion: "success".into(),
            details_url: url,
        }],
        ..Default::default()
    };
    let release_url = |number: i64| {
        sqlx::query_scalar::<_, String>(
            "SELECT url FROM flow_releases WHERE business_id = ? AND external_id = ?",
        )
        .bind(business)
        .bind(format!("deployment:{number}"))
        .fetch_optional(&s.0)
    };

    // A link as long as the column ships with its release and its check.
    let fits = link(MAX_RELEASE_URL_LENGTH);
    assert!(
        !s.apply_github_webhook(&release("2", 21, fits.clone()))
            .await?
    );
    assert_eq!(release_url(21).await?, Some(fits));
    let fits = link(MAX_CHECK_URL_LENGTH);
    assert!(!s.apply_github_webhook(&check("3", fits.clone())).await?);
    let stored: String = sqlx::query_scalar(
        "SELECT details_url FROM flow_github_checks WHERE business_id = ? AND external_id = 'run:1'",
    )
    .bind(business)
    .fetch_one(&s.0)
    .await?;
    assert_eq!(stored, fits);

    // One character more fails the whole delivery, and every redelivery of
    // it, which is why the webhook leaves such a link out.
    let too_long = link(MAX_RELEASE_URL_LENGTH + 1);
    assert!(s
        .apply_github_webhook(&release("4", 22, too_long.clone()))
        .await
        .is_err());
    assert!(s
        .apply_github_webhook(&check("5", link(MAX_CHECK_URL_LENGTH + 1)))
        .await
        .is_err());
    assert_eq!(release_url(22).await?, None);

    // Left out, the release ships without it.
    let left_out = web_url_within(&too_long, MAX_RELEASE_URL_LENGTH).unwrap_or_default();
    assert!(!s.apply_github_webhook(&release("4", 22, left_out)).await?);
    assert_eq!(release_url(22).await?, Some(String::new()));
    let released: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM flow_release_tasks rt JOIN flow_releases r ON r.id = rt.release_id WHERE r.business_id = ?",
    )
    .bind(business)
    .fetch_one(&s.0)
    .await?;
    assert_eq!(released, 2);
    Ok(())
}
/// Flow on a migrated database, with no Redis or GitHub.
pub(crate) fn workspaces(db: &sqlx::MySqlPool) -> crate::application::Workspaces {
    use crate::application::Workspaces;
    use onion_identity::{application::IdentityService, infrastructure::IdentityRepository};
    use std::{sync::Arc, time::Duration};
    let identity = Arc::new(IdentityService::new(
        IdentityRepository::new(db.clone()),
        "test",
        Duration::from_secs(60),
    ));
    let backplane = Arc::new(onion_platform::backplane::Backplane::from_env().unwrap());
    Workspaces {
        files: onion_cdn::file_links::FileLinks {
            base: "https://files.test".into(),
            secret: String::new(),
        },
        inbox: onion_notifications::application::Inbox::new(
            Arc::new(onion_notifications::infrastructure::SqlxInbox(db.clone())),
            identity.clone(),
            backplane.clone(),
        ),
        identity,
        store: Store(db.clone()),
        backplane,
        github: None,
    }
}
#[tokio::test]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn batched_readers_and_contacts_match_identity_for_each_person() {
    use crate::domain::Caller;
    use std::collections::HashSet;
    let url = std::env::var("ONION_TEST_DATABASE_URL").expect("ONION_TEST_DATABASE_URL");
    let db = sqlx::MySqlPool::connect(&url).await.unwrap();
    let s = workspaces(&db);
    // Business 8801 is owned by 880001. Everyone else has one reason, or none, to see its tasks.
    sqlx::raw_sql("DELETE FROM authorization_business_members WHERE business_id IN (8801,8802);
        DELETE FROM user_provisioning_states WHERE user_id BETWEEN 880001 AND 880020;
        DELETE FROM authorization_role_assignments WHERE business_id=8801;
        DELETE FROM authorization_license_assignments WHERE business_id=8801;
        DELETE FROM authorization_role_permissions WHERE role_id IN (880101,880102,880103);
        DELETE FROM authorization_roles WHERE id IN (880101,880102,880103);
        DELETE FROM user_groups WHERE id=8801;
        DELETE FROM user_group_members WHERE group_id=8801;
        DELETE FROM hr_staff WHERE business_id=8801;
        DELETE FROM hr_departments WHERE business_id=8801;
        DELETE FROM flow_tasks WHERE id BETWEEN 880200 AND 880220;
        DELETE FROM flow_projects WHERE id BETWEEN 880300 AND 880310;
        DELETE FROM flow_project_members WHERE project_id BETWEEN 880300 AND 880310;
        DELETE FROM flow_workspaces WHERE id=880400;
        DELETE FROM flow_workspace_members WHERE workspace_id=880400;
        DELETE FROM users WHERE id BETWEEN 880001 AND 880020;
        DELETE FROM businesses WHERE id IN (8801,8802);
        INSERT INTO businesses(id,name,owner_id) VALUES(8801,'Main',880001),(8802,'Other',880020);
        INSERT INTO authorization_roles(id,business_id,app_id,role_key,display_name,parent_role_id) VALUES
            (880101,8801,'flow','lead','Lead',NULL),(880102,8801,'flow','head','Head',880101),(880103,8801,'flow','guest','Guest',NULL);
        INSERT INTO authorization_role_permissions(role_id,permission_key) VALUES(880101,'flow:team:manage');
        INSERT INTO user_groups(id,business_id,name) VALUES(8801,8801,'Leads');
        INSERT INTO user_group_members(group_id,user_id,business_id) VALUES(8801,880007,8801);
        INSERT INTO flow_workspaces(id,owner_id,business_id,name,created_by) VALUES(880400,880013,8801,'Space',880013);
        INSERT INTO flow_workspace_members(workspace_id,user_id,role) VALUES(880400,880009,'member');
        INSERT INTO flow_projects(id,workspace_id,owner_id,created_by,business_id,name,is_personal) VALUES
            (880300,880400,880010,880011,8801,'Shared',0),(880301,0,880010,880010,8801,'Mine',1),(880302,0,880020,880020,8802,'Foreign',0),(880303,0,880010,880010,0,'Unstamped',0);
        INSERT INTO flow_project_members(project_id,user_id,role) VALUES(880300,880008,'viewer'),(880301,880008,'member'),(880303,880008,'member');
        INSERT INTO flow_tasks(id,project_id,workspace_id,owner_id,business_id,title,reporter_id) VALUES
            (880200,880300,0,880010,8801,'Shared',880010),(880201,880301,0,880010,8801,'Personal',880010),(880202,880302,0,880020,8802,'Foreign',880020),
            (880203,880303,0,880010,8801,'Stamped',880010),(880204,880303,0,880010,0,'Unstamped',880010),(880205,0,880400,880010,8801,'Space',880010),
            (880206,0,0,880010,8801,'Loose',880010),(880207,0,0,880010,0,'Loose unstamped',880010),(880208,889999,0,880010,8801,'Lost project',880010),(880209,0,889999,880010,8801,'Lost space',880010);
        INSERT INTO hr_departments(id,business_id,owner_id,name,manager_staff_id) VALUES(880501,8801,8801,'Design',880014);")
        .execute(&db).await.unwrap();
    for user in 880001..=880020_i64 {
        let state = match user {
            880016 => "suspended",
            880017 => "pending_invitation",
            _ => "active",
        };
        sqlx::query("INSERT INTO users(id,email,full_name,password_hash) VALUES(?,?,?,'x')")
            .bind(user)
            .bind(format!("{user}@reader.test"))
            .bind(format!("User {user}"))
            .execute(&db)
            .await
            .unwrap();
        if user != 880018 {
            sqlx::query("INSERT INTO user_provisioning_states(user_id,business_id,mode,state) VALUES(?,8801,'invitation',?)")
                .bind(user).bind(state).execute(&db).await.unwrap();
        }
        if user != 880001 && user != 880020 {
            sqlx::query("INSERT INTO authorization_business_members(business_id,user_id,member_type,status) VALUES(8801,?,?,?)")
                .bind(user)
                .bind(if matches!(user, 880002 | 880016 | 880019) { "admin" } else { "member" })
                .bind(if matches!(user, 880003 | 880019) { "suspended" } else { "active" })
                .execute(&db).await.unwrap();
        }
    }
    for (user, group, role, app, status) in [
        (Some(880004_i64), None, 880101_i64, "flow", "active"),
        (Some(880005), None, 880102, "flow", "active"),
        (Some(880006), None, 880103, "flow", "active"),
        (None, Some(8801_i64), 880101, "flow", "active"),
        (Some(880012), None, 880101, "flow", "revoked"),
    ] {
        sqlx::query("INSERT INTO authorization_role_assignments(business_id,user_id,group_id,source,role_id,app_id,status) VALUES(8801,?,?,?,?,?,?)")
            .bind(user).bind(group).bind(if group.is_some() { "group" } else { "explicit" }).bind(role).bind(app).bind(status).execute(&db).await.unwrap();
    }
    sqlx::raw_sql("INSERT INTO authorization_license_assignments(business_id,user_id,group_id,app_id,source) VALUES
        (8801,880004,NULL,'flow','explicit'),(8801,880005,NULL,'flow','explicit'),(8801,880006,NULL,'flow','explicit'),(8801,NULL,8801,'flow','group'),(8801,880012,NULL,'flow','explicit')")
        .execute(&db).await.unwrap();
    // 880014 manages the department of project member 880008; 880015 is 880009's direct manager.
    for (user, department, manager) in [
        (880008_i64, Some(880501_i64), None),
        (880009, None, Some(880015_i64)),
        (880014, None, None),
        (880015, None, None),
    ] {
        sqlx::query("INSERT INTO hr_staff(id,owner_id,business_id,user_id,first_name,last_name,email,role,start_date,department_id,manager_staff_id,status) VALUES(?,8801,8801,?,'A','B',?,'Staff','2026-01-01',?,?,'active')")
            .bind(user).bind(user).bind(format!("{user}@reader.test")).bind(department).bind(manager).execute(&db).await.unwrap();
    }
    let everyone = (880001..=880021_i64).collect::<Vec<_>>();
    let contacts = s.store.contacts(8801, everyone.clone()).await.unwrap();
    for user in &everyone {
        assert_eq!(
            contacts.get(user).cloned(),
            s.identity.member_contact(8801, *user).await.unwrap(),
            "contact {user}"
        );
    }
    assert!(!contacts.contains_key(&880016) && contacts.contains_key(&880003));
    let caller = Caller {
        business: 8801,
        user: 880010,
        admin: false,
        team: false,
    };
    let mut seen = HashSet::new();
    for task in 880200..=880210_i64 {
        let readers = s.readers(caller, everyone.clone(), task).await;
        let mut expected = HashSet::new();
        for &user in &everyone {
            let person = if user == caller.user {
                caller
            } else {
                let Ok(access) = s.identity.effective_access(8801, user).await else {
                    continue;
                };
                let admin = access.is_owner || access.is_admin;
                let team = admin
                    || access.apps.iter().any(|a| {
                        a.app_id == "flow" && a.permissions.iter().any(|p| p == "flow:team:manage")
                    });
                Caller {
                    business: 8801,
                    user,
                    admin,
                    team,
                }
            };
            if s.store.task_visible(person, task).await {
                expected.insert(user);
            }
        }
        assert_eq!(readers, expected, "task {task}");
        seen.extend(readers.into_iter().map(|user| (task, user)));
    }
    let shared = |user| seen.contains(&(880200, user));
    for user in [
        880001, 880002, 880004, 880005, 880007, 880008, 880009, 880010, 880011, 880014, 880015,
    ] {
        assert!(shared(user), "{user} should see the shared task");
    }
    for user in [
        880003, 880006, 880012, 880013, 880016, 880017, 880018, 880019, 880020,
    ] {
        assert!(!shared(user), "{user} should not see the shared task");
    }
}
mod create_once;
mod cycles;
mod import;
mod own_rows;
mod parent_access;
