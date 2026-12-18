use crate::{
    domain::{Change, Page},
    infrastructure::Store,
    wire::*,
};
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
