use super::Store;

/// What a Flow link points at.
#[derive(Clone, Copy)]
pub enum Item {
    Project,
    Task,
}

impl Store {
    /// The business holding an item, by id and name. The caller's access is not checked here.
    pub async fn item_business(&self, item: Item, id: i64) -> sqlx::Result<Option<(i64, String)>> {
        let sql = match item {
            Item::Project => {
                "SELECT b.id,b.name FROM flow_projects i JOIN businesses b ON b.id=i.business_id WHERE i.id=?"
            }
            Item::Task => {
                "SELECT b.id,b.name FROM flow_tasks i JOIN businesses b ON b.id=i.business_id WHERE i.id=?"
            }
        };
        sqlx::query_as(sql).bind(id).fetch_optional(&self.0).await
    }
}
