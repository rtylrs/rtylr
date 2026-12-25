use crate::domain::{
    history::{self, Till},
    Cashier, Operator,
};
use onion_platform::pos_history;
use sqlx::{MySqlPool, Row};
use voxie_contracts::contracts::pos::user::v1::types::POSUser;

pub struct Users(pub MySqlPool);
mod people;
mod pin;
impl Users {
    pub async fn staff(
        &self,
        b: i64,
        location: i64,
        limit: i64,
        offset: i64,
    ) -> sqlx::Result<Vec<(i64, i64, String)>> {
        sqlx::query_as("SELECT id,user_id,name FROM pos_users WHERE business_id=? AND location_id=? AND is_active=TRUE ORDER BY name,id LIMIT ? OFFSET ?")
            .bind(b).bind(location).bind(limit+1).bind(offset).fetch_all(&self.0).await
    }
    pub async fn list(&self, b: i64, location: i64) -> sqlx::Result<Vec<POSUser>> {
        let mut query=sqlx::QueryBuilder::new("SELECT id,business_id,location_id,name,role,is_active,CAST(max_discount_pct AS CHAR) discount,
            can_void,can_refund,can_open_drawer,can_apply_discount FROM pos_users WHERE business_id=");
        query.push_bind(b);
        if location > 0 {
            query
                .push(" AND location_id=")
                .push_bind(location)
                .push(" AND is_active=TRUE ORDER BY name ASC");
        } else {
            query.push(" ORDER BY name ASC LIMIT 100");
        }
        query
            .build()
            .fetch_all(&self.0)
            .await?
            .into_iter()
            .map(|r| {
                let flag = |k: &str| {
                    r.try_get::<Option<bool>, _>(k)
                        .map(Option::unwrap_or_default)
                };
                Ok(POSUser {
                    id: r.try_get("id")?,
                    business_id: r.try_get("business_id")?,
                    location_id: r.try_get("location_id")?,
                    name: r.try_get("name")?,
                    role: r.try_get::<Option<String>, _>("role")?.unwrap_or_default(),
                    is_active: flag("is_active")?,
                    max_discount_pct: r
                        .try_get::<Option<String>, _>("discount")?
                        .and_then(|v| v.parse().ok())
                        .unwrap_or_default(),
                    can_void: flag("can_void")?,
                    can_refund: flag("can_refund")?,
                    can_open_drawer: flag("can_open_drawer")?,
                    can_apply_discount: flag("can_apply_discount")?,
                    role_management: None,
                })
            })
            .collect()
    }
    pub async fn create(&self, b: i64, actor: i64, c: Cashier, pin: String) -> sqlx::Result<i64> {
        let mut conn = self.0.acquire().await?;
        Self::insert(&mut conn, b, actor, c, pin, false).await
    }
    async fn insert(
        conn: &mut sqlx::MySqlConnection,
        b: i64,
        actor: i64,
        c: Cashier,
        pin: String,
        manager: bool,
    ) -> sqlx::Result<i64> {
        let result=sqlx::query("INSERT INTO pos_users(owner_id,business_id,user_id,location_id,name,pin_hash,role,hourly_rate,max_discount_pct,
            can_void,can_refund,can_open_drawer,can_apply_discount,created_by) VALUES(?,?,?,?,?,?,?,?,?,?,?,TRUE,TRUE,?)")
            .bind(b).bind(b).bind(c.user).bind(c.location).bind(c.name).bind(pin).bind(if manager{"manager"}else{"cashier"})
            .bind(format!("{:.2}",c.hourly_rate)).bind(if manager{100}else{15}).bind(manager).bind(manager).bind(actor).execute(conn).await?;
        i64::try_from(result.last_insert_id()).map_err(|e| sqlx::Error::Decode(e.into()))
    }
    #[allow(clippy::too_many_arguments)]
    pub async fn update(
        &self,
        b: i64,
        account: i64,
        id: i64,
        name: &str,
        active: bool,
        rate: f64,
        pin: Option<&str>,
    ) -> sqlx::Result<()> {
        let mut tx = self.0.begin().await?;
        if pin.is_some() {
            let row = sqlx::query_as::<_, (i64, i64)>(
                "SELECT user_id,location_id FROM pos_users
                 WHERE business_id=? AND id=? AND pin_hash>'' FOR UPDATE",
            )
            .bind(b)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?;
            if let Some((user, location)) = row {
                let key = Operator {
                    business: b,
                    location,
                    user,
                };
                let till = Till {
                    account,
                    terminal: None,
                };
                let line = history::pin_reset(key, till, id, name.to_owned());
                pos_history::write(&mut tx, &line).await?;
            }
        }
        sqlx::query("UPDATE pos_users SET name=?,is_active=?,hourly_rate=?,pin_hash=COALESCE(?,pin_hash) WHERE business_id=? AND id=?")
            .bind(name).bind(active).bind(format!("{rate:.2}")).bind(pin).bind(b).bind(id).execute(&mut *tx).await?;
        tx.commit().await?;
        if pin.is_some()&&sqlx::query("DELETE a FROM pos_user_pin_attempts a JOIN pos_users p ON p.business_id=a.business_id
            AND p.user_id=a.user_id AND p.location_id=a.location_id WHERE p.business_id=? AND p.id=?")
            .bind(b).bind(id).execute(&self.0).await.is_err(){eprintln!("failed to clear POS PIN attempts after rotation")}
        Ok(())
    }
    pub async fn deactivate(&self, b: i64, id: i64) -> sqlx::Result<()> {
        sqlx::query("UPDATE pos_users SET is_active=FALSE WHERE business_id=? AND id=?")
            .bind(b)
            .bind(id)
            .execute(&self.0)
            .await?;
        Ok(())
    }
}
