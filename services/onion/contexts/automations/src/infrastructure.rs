use crate::{
    application::Repository,
    domain::{Automation, Definition},
};
use sqlx::{MySqlPool, Row};
pub struct SqlAutomations(pub MySqlPool);
pub mod runs;
#[async_trait::async_trait]
impl Repository for SqlAutomations {
    async fn list(&self, b: i64) -> sqlx::Result<Vec<Automation>> {
        sqlx::query("SELECT id,owner_id,name,trigger_type,trigger_config,actions,is_active,DATE_FORMAT(last_run_at,'%Y-%m-%dT%H:%i:%sZ') last_run,COALESCE(run_count,0) runs,
        COALESCE(DATE_FORMAT(created_at,'%Y-%m-%dT%H:%i:%sZ'),'0001-01-01T00:00:00Z') created,COALESCE(DATE_FORMAT(updated_at,'%Y-%m-%dT%H:%i:%sZ'),'0001-01-01T00:00:00Z') updated
        FROM crm_automations WHERE business_id=? ORDER BY created_at DESC LIMIT 100").bind(b).fetch_all(&self.0).await?.into_iter().map(|r|Ok(Automation{
            id:r.try_get("id")?,owner_id:r.try_get("owner_id")?,name:r.try_get("name")?,trigger_type:r.try_get("trigger_type")?,
            trigger_config:r.try_get::<Option<serde_json::Value>,_>("trigger_config")?.unwrap_or_default(),actions:r.try_get::<Option<serde_json::Value>,_>("actions")?.unwrap_or_default(),
            is_active:r.try_get::<Option<bool>,_>("is_active")?.unwrap_or_default(),last_run_at:r.try_get("last_run")?,run_count:r.try_get("runs")?,created_at:r.try_get("created")?,updated_at:r.try_get("updated")?
        })).collect()
    }
    async fn create(&self, b: i64, actor: i64, f: Definition) -> sqlx::Result<i64> {
        let r=sqlx::query("INSERT INTO crm_automations(owner_id,business_id,name,trigger_type,trigger_config,actions,is_active) VALUES(?,?,?,?,?,?,?)")
            .bind(actor).bind(b).bind(f.name).bind(f.trigger_type).bind(f.trigger_config).bind(f.actions).bind(f.is_active).execute(&self.0).await?;
        r.last_insert_id()
            .try_into()
            .map_err(|e| sqlx::Error::Decode(Box::new(e)))
    }
    async fn update(&self, b: i64, id: i64, f: Definition) -> sqlx::Result<bool> {
        let r=sqlx::query("UPDATE crm_automations SET name=?,trigger_type=?,trigger_config=?,actions=?,is_active=? WHERE business_id=? AND id=? AND NOT(BINARY name<=>? AND BINARY trigger_type<=>? AND trigger_config<=>CAST(? AS JSON) AND actions<=>CAST(? AS JSON) AND is_active<=>?)")
            .bind(&f.name).bind(&f.trigger_type).bind(&f.trigger_config).bind(&f.actions).bind(f.is_active).bind(b).bind(id)
            .bind(&f.name).bind(&f.trigger_type).bind(&f.trigger_config).bind(&f.actions).bind(f.is_active).execute(&self.0).await?;
        Ok(r.rows_affected() > 0)
    }
    async fn delete(&self, b: i64, id: i64) -> sqlx::Result<bool> {
        Ok(
            sqlx::query("DELETE FROM crm_automations WHERE business_id=? AND id=?")
                .bind(b)
                .bind(id)
                .execute(&self.0)
                .await?
                .rows_affected()
                > 0,
        )
    }
}

pub struct AutomationsSubscriber {
    pool: MySqlPool,
}

impl AutomationsSubscriber {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }
}

#[async_trait::async_trait]
impl onion_platform::eventbus::EventSubscriber for AutomationsSubscriber {
    async fn dispatch_event(&self, event: &onion_platform::eventbus::Event) -> Result<(), String> {
        runs::dispatch(&self.pool, event.business_id, event.id, &event.event_type)
            .await
            .map_err(|error| error.to_string())
    }
}
