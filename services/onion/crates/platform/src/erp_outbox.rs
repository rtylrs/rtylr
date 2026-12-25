use serde_json::{json, Value};
pub struct Mutation<'a> {
    pub business_id: i64,
    pub entity: &'a str,
    pub entity_id: i64,
    pub actor_id: i64,
    pub ip: &'a str,
    pub action: &'a str,
    pub old: Value,
    pub new: Value,
}
impl Mutation<'_> {
    pub async fn append(self, conn: &mut sqlx::MySqlConnection) -> sqlx::Result<()> {
        self.record(conn, "erp", "").await
    }
    pub async fn append_flow(
        self,
        conn: &mut sqlx::MySqlConnection,
        description: &str,
    ) -> sqlx::Result<()> {
        self.record(conn, "flow", description).await
    }
    async fn record(
        self,
        conn: &mut sqlx::MySqlConnection,
        app: &str,
        description: &str,
    ) -> sqlx::Result<()> {
        if self.business_id <= 0 || self.entity_id <= 0 {
            return Err(sqlx::Error::Protocol(
                "eventbus: incomplete fact \"entity_mutated\"".into(),
            ));
        }
        let payload = json!({"app":app,"actor_id":self.actor_id,"action":self.action,"description":description,"old_values":self.old,"new_values":self.new,"ip_address":self.ip});
        let bytes = crate::json::encode_go_json(&payload)
            .map_err(|e| sqlx::Error::Protocol(e.to_string()))?;
        let text = std::str::from_utf8(&bytes).map_err(|e| sqlx::Error::Protocol(e.to_string()))?;
        let table = if app == "flow" {
            "flow_outbox"
        } else {
            "erp_outbox"
        };
        sqlx::query(sqlx::AssertSqlSafe(format!("INSERT INTO {table}(business_id,event_type,subject_type,subject_id,payload,dedupe_key,occurred_at) VALUES(?,'entity_mutated',?,?,?,?,?) ON DUPLICATE KEY UPDATE id=id")))
        .bind(self.business_id).bind(self.entity).bind(self.entity_id).bind(text.trim_end()).bind(format!("mutation:{}",uuid::Uuid::new_v4())).bind(chrono::Utc::now().naive_utc()).execute(conn).await?;
        Ok(())
    }
}
