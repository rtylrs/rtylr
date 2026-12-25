use super::Users;
#[cfg(test)]
mod tests;
use crate::{
    application::compare,
    domain::{
        history::{self, Till},
        Failure, Lockout, Operator,
    },
};
use chrono::Utc;
use onion_platform::pos_history;
use sqlx::{MySql, Row, Transaction};
use voxie_contracts::contracts::pos::user::v1::types::VerifyPOSUserPINResponse;

impl From<sqlx::Error> for Failure {
    fn from(_: sqlx::Error) -> Self {
        Self::Storage
    }
}
enum Attempt<'a> {
    Open(Transaction<'a, MySql>),
    Locked(Lockout),
}
const ASSIGNED:&str="SELECT CAST(COALESCE(can_manage_pos_users,FALSE) AS SIGNED) FROM pos_member_locations WHERE business_id=? AND user_id=? AND location_id=? LIMIT 1";
impl Users {
    pub async fn assignment(&self, k: Operator) -> Result<Option<bool>, Failure> {
        Ok(sqlx::query_scalar::<_, i64>(ASSIGNED)
            .bind(k.business)
            .bind(k.user)
            .bind(k.location)
            .fetch_optional(&self.0)
            .await?
            .map(|v| v != 0))
    }
    pub async fn clear_attempts(&self, k: Operator) {
        if sqlx::query(
            "DELETE FROM pos_user_pin_attempts WHERE business_id=? AND location_id=? AND user_id=?",
        )
        .bind(k.business)
        .bind(k.location)
        .bind(k.user)
        .execute(&self.0)
        .await
        .is_err()
        {
            eprintln!("failed to reset POS PIN attempts")
        }
    }
    pub async fn write_pin(
        &self,
        k: Operator,
        value: Option<(String, String)>,
        till: Till,
    ) -> Result<(), Failure> {
        let mut tx = self.0.begin().await?;
        let manager =
            sqlx::query_scalar::<_, i64>(sqlx::AssertSqlSafe(format!("{ASSIGNED} FOR UPDATE")))
                .bind(k.business)
                .bind(k.user)
                .bind(k.location)
                .fetch_optional(&mut *tx)
                .await?
                .ok_or(Failure::NotAssigned)?
                != 0;
        let existing=sqlx::query_as::<_,(i64,Option<String>,String)>("SELECT id,pin_hash,name FROM pos_users WHERE business_id=? AND user_id=? AND location_id=? LIMIT 1 FOR UPDATE")
            .bind(k.business).bind(k.user).bind(k.location).fetch_optional(&mut *tx).await?;
        if let Some((id, current, name)) = existing {
            let had_pin = current.is_some_and(|v| !v.trim().is_empty());
            if value.is_some() && had_pin {
                return Err(Failure::AlreadySet);
            }
            if had_pin {
                pos_history::write(&mut tx, &history::pin_reset(k, till, id, name)).await?;
            }
            sqlx::query("UPDATE pos_users SET pin_hash=? WHERE business_id=? AND id=?")
                .bind(value.map(|(_, hash)| hash))
                .bind(k.business)
                .bind(id)
                .execute(&mut *tx)
                .await?;
        } else if let Some((name, hash)) = value {
            let roster = crate::domain::Cashier {
                user: k.user,
                location: k.location,
                name,
                hourly_rate: 0.0,
            };
            Self::insert(&mut tx, k.business, k.user, roster, hash, manager).await?;
        }
        tx.commit().await?;
        self.clear_attempts(k).await;
        Ok(())
    }
    async fn attempt(&self, k: Operator) -> sqlx::Result<Attempt<'_>> {
        let mut tx = self.0.begin().await?;
        // Lock even the first attempt so concurrent guesses share one budget.
        sqlx::query("INSERT INTO pos_user_pin_attempts(business_id,location_id,user_id,failures,last_failure_at) VALUES(?,?,?,0,0)
            ON DUPLICATE KEY UPDATE failures=failures").bind(k.business).bind(k.location).bind(k.user).execute(&mut *tx).await?;
        let (count,last)=sqlx::query_as::<_,(i32,i64)>("SELECT failures,last_failure_at FROM pos_user_pin_attempts WHERE business_id=? AND location_id=? AND user_id=? FOR UPDATE")
            .bind(k.business).bind(k.location).bind(k.user).fetch_one(&mut *tx).await?;
        if Operator::locked(count, last, Utc::now().timestamp()) {
            return Ok(Attempt::Locked(Lockout {
                failures: count,
                last_failure: last,
            }));
        }
        Ok(Attempt::Open(tx))
    }
    pub async fn verify(
        &self,
        k: Operator,
        pin: String,
    ) -> Result<(VerifyPOSUserPINResponse, bool), Failure> {
        let mut tx = match self.attempt(k).await {
            Ok(Attempt::Open(tx)) => tx,
            refused => {
                compare(pin, None).await?;
                return Err(match refused {
                    Ok(Attempt::Locked(lockout)) => Failure::Locked(lockout),
                    _ => Failure::Credentials,
                });
            }
        };
        let row=sqlx::query("SELECT id,name,role,pin_hash,can_void,can_refund,can_open_drawer,can_apply_discount,CAST(max_discount_pct AS CHAR) discount
            FROM pos_users WHERE business_id=? AND location_id=? AND user_id=? AND is_active=TRUE LIMIT 1 FOR SHARE")
            .bind(k.business).bind(k.location).bind(k.user).fetch_optional(&mut *tx).await?;
        let hash = row
            .as_ref()
            .map(|r| r.try_get::<Option<String>, _>("pin_hash"))
            .transpose()?
            .flatten();
        if !compare(pin, hash).await? {
            let recorded=sqlx::query("UPDATE pos_user_pin_attempts SET failures=failures+1,last_failure_at=? WHERE business_id=? AND location_id=? AND user_id=?")
                .bind(Utc::now().timestamp()).bind(k.business).bind(k.location).bind(k.user).execute(&mut *tx).await;
            if recorded.is_err() || tx.commit().await.is_err() {
                eprintln!("failed to record POS PIN failure")
            }
            return Err(Failure::WrongPin);
        }
        let row = row.ok_or(Failure::Credentials)?;
        let (authorization_version,owner)=sqlx::query_as::<_,(i64,i64)>("SELECT CAST(COALESCE(m.authorization_version,1) AS SIGNED),CAST(b.owner_id=? AS SIGNED) FROM businesses b
            LEFT JOIN authorization_business_members m ON m.business_id=b.id AND m.user_id=? AND m.status='active'
            WHERE b.id=? AND b.is_active=TRUE AND (b.owner_id=? OR m.user_id IS NOT NULL)")
            .bind(k.user).bind(k.user).bind(k.business).bind(k.user).fetch_one(&mut *tx).await?;
        let flag = |key: &str| {
            row.try_get::<Option<bool>, _>(key)
                .map(Option::unwrap_or_default)
        };
        let verified = VerifyPOSUserPINResponse {
            user_id: k.user,
            pos_user_id: row.try_get("id")?,
            location_id: k.location,
            display_name: row.try_get("name")?,
            role: row
                .try_get::<Option<String>, _>("role")?
                .unwrap_or_default(),
            authorization_version,
            can_void: flag("can_void")?,
            can_refund: flag("can_refund")?,
            can_open_drawer: flag("can_open_drawer")?,
            can_apply_discount: flag("can_apply_discount")?,
            max_discount_pct: row
                .try_get::<Option<String>, _>("discount")?
                .and_then(|v| v.parse().ok())
                .unwrap_or_default(),
            ..Default::default()
        };
        // A roster row outlives a removed Team assignment. The right PIN there is
        // not a failed attempt: the caller decides by role, and nothing is recorded.
        let here = owner != 0
            || onion_pos_access::infrastructure::may_run_till_at(
                &mut *tx, k.business, k.user, k.location,
            )
            .await?;
        if !here {
            return Ok((verified, false));
        }
        let cleared = sqlx::query(
            "DELETE FROM pos_user_pin_attempts WHERE business_id=? AND location_id=? AND user_id=?",
        )
        .bind(k.business)
        .bind(k.location)
        .bind(k.user)
        .execute(&mut *tx)
        .await;
        if cleared.is_err() || tx.commit().await.is_err() {
            eprintln!("failed to clear POS PIN attempts after verification");
        }
        Ok((verified, true))
    }
}
