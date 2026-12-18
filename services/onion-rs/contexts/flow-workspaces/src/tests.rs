use crate::{
    domain::{Change, Page},
    infrastructure::Store,
    wire::*,
};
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
