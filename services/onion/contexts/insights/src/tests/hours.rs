use crate::infrastructure::Store;

#[tokio::test]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn hours_logged_counts_every_line_once_per_business() -> sqlx::Result<()> {
    let url = std::env::var("ONION_TEST_DATABASE_URL").expect("ONION_TEST_DATABASE_URL");
    let db = sqlx::MySqlPool::connect(&url).await?;
    let clean = "DELETE l FROM flow_time_logs l JOIN flow_tasks t ON t.id=l.task_id WHERE t.business_id IN (8861,8862);
        DELETE FROM flow_tasks WHERE business_id IN (8861,8862); DELETE FROM flow_projects WHERE business_id IN (8861,8862);
        DELETE FROM hr_time_entries WHERE business_id IN (8861,8862);";
    sqlx::raw_sql(clean).execute(&db).await?;
    // Each figure is a different power of two, so a wrong total says which row it got wrong.
    sqlx::raw_sql("INSERT INTO flow_projects(id,owner_id,business_id,workspace_id,created_by,name,visibility,status) VALUES
        (886101,8861,8861,1,1,'Launch','public','active'),(886102,8861,8861,1,1,'Secret','private','active'),(886201,8862,8862,1,1,'Other','public','active');
        INSERT INTO flow_tasks(id,owner_id,business_id,workspace_id,reporter_id,project_id,title) VALUES(886101,8861,8861,1,1,886101,'Plan'),(886201,8862,8862,1,1,886201,'Other');
        INSERT INTO flow_time_logs(owner_id,business_id,task_id,time_entry_id,user_id,duration_minutes,logged_at) VALUES
        (8861,8861,886101,NULL,7,1,'2026-03-10 09:00:00'),(8861,8861,886101,886109,7,2,'2026-03-10 09:00:00'),
        (8861,8861,886101,NULL,7,4,'2026-02-10 09:00:00'),(8862,8862,886201,NULL,9,8,'2026-03-10 09:00:00');
        INSERT INTO hr_time_entries(id,owner_id,business_id,employee_id,project_id,task_id,date,duration_minutes,status,source) VALUES
        (886109,8861,8861,7,886101,886101,'2026-03-10',2,'draft','flow'),
        (886110,8861,8861,7,886101,NULL,'2026-03-11',16,'approved','flow'),
        (886111,8861,8861,3,NULL,886101,'2026-03-01',32,'draft','manual'),
        (886112,8861,8861,3,886102,NULL,'2026-03-11',64,'submitted','timer'),
        (886113,8861,8861,3,NULL,NULL,'2026-03-11',128,'draft','manual'),
        (886114,8861,8861,3,886199,NULL,'2026-03-11',256,'draft','manual'),
        (886115,8861,8861,3,886101,NULL,'2026-03-11',512,'rejected','manual'),
        (886116,8861,8861,3,886101,NULL,'2026-03-20',1024,'draft','manual'),
        (886117,8861,8861,3,886101,NULL,'2026-02-01',2048,'draft','manual'),
        (886210,8862,8862,3,886101,886101,'2026-03-11',4096,'draft','manual')")
        .execute(&db).await?;
    let s = Store(db.clone());
    let now = "2026-03-15T12:00:00".parse().unwrap();

    let hours = s.hours(8861, now).await?;
    let launch = 1 + 2 + 16 + 32;
    // Time without a project, or on a private or deleted one, only shows in the total.
    assert_eq!(hours.logged.unwrap().value, launch + 64 + 128 + 256);
    assert_eq!(hours.prior_minutes, 4 + 2048);
    assert_eq!(hours.projects.len(), 1);
    assert_eq!(
        (hours.projects[0].project_id, hours.projects[0].minutes),
        (886101, launch)
    );
    let project = s
        .project_dashboard(8861, 8861, 886101, true, false, now)
        .await?
        .unwrap()
        .hours
        .unwrap();
    assert_eq!(project.this_month.unwrap().value, launch);
    assert_eq!(project.prior_minutes, 4 + 2048);
    assert_eq!(project.all_time_minutes, launch + 4 + 2048);

    let other = s.hours(8862, now).await?;
    assert_eq!(other.logged.unwrap().value, 8 + 4096);
    assert_eq!(other.projects.len(), 1);
    assert_eq!(other.projects[0].minutes, 8);
    sqlx::raw_sql(clean).execute(&db).await?;
    Ok(())
}
