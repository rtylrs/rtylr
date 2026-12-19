use std::sync::Arc;

use async_trait::async_trait;
use chrono::NaiveDateTime;
use sqlx::mysql::MySqlPool;
use sqlx::Row;

use crate::application::MemberLocationRepository;
use crate::domain::{MemberLocation, MyLocation, RosterEntry};

#[async_trait]
pub trait MemberLocationsIdentityReader: Send + Sync {
    async fn business_user_name(&self, business_id: i64, user_id: i64) -> Result<String, String>;
    async fn is_business_user(&self, business_id: i64, user_id: i64) -> Result<bool, String>;
}

#[derive(Clone)]
pub struct SqlxMemberLocationRepository {
    pool: MySqlPool,
    identity_reader: Option<Arc<dyn MemberLocationsIdentityReader>>,
}

impl SqlxMemberLocationRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self {
            pool,
            identity_reader: None,
        }
    }

    pub fn with_identity_reader(mut self, reader: Arc<dyn MemberLocationsIdentityReader>) -> Self {
        self.identity_reader = Some(reader);
        self
    }

    async fn business_user_name(&self, business_id: i64, user_id: i64) -> Result<String, String> {
        if let Some(reader) = &self.identity_reader {
            return reader.business_user_name(business_id, user_id).await;
        }
        let row = sqlx::query(
            "SELECT u.full_name FROM users u \
             WHERE u.id = ? AND EXISTS ( \
               SELECT 1 FROM businesses b WHERE b.id = ? \
                 AND (b.owner_id = u.id OR EXISTS ( \
                   SELECT 1 FROM authorization_business_members m \
                   WHERE m.business_id = b.id AND m.user_id = u.id \
                 )) \
             ) LIMIT 1",
        )
        .bind(user_id)
        .bind(business_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        match row {
            Some(row) => Ok(row
                .try_get::<Option<String>, _>(0)
                .map_err(|error| error.to_string())?
                .unwrap_or_default()),
            None => Ok(String::new()),
        }
    }

    async fn is_business_user(&self, business_id: i64, user_id: i64) -> Result<bool, String> {
        if let Some(reader) = &self.identity_reader {
            return reader.is_business_user(business_id, user_id).await;
        }
        if user_id <= 0 {
            return Ok(false);
        }
        let resolved_business_id = if business_id <= 0 {
            let row =
                sqlx::query("SELECT CAST(business_id AS SIGNED) FROM users WHERE id = ? LIMIT 1")
                    .bind(user_id)
                    .fetch_optional(&self.pool)
                    .await
                    .map_err(|error| error.to_string())?;
            match row {
                Some(row) => row
                    .try_get::<Option<i64>, _>(0)
                    .map_err(|error| error.to_string())?
                    .unwrap_or(0),
                None => 0,
            }
        } else {
            business_id
        };
        if resolved_business_id <= 0 {
            return Ok(false);
        }
        let row = sqlx::query(
            "SELECT CAST(EXISTS(SELECT 1 FROM businesses b \
               WHERE b.id = ? AND COALESCE(b.is_active, TRUE) = TRUE \
                 AND (b.owner_id = ? OR EXISTS ( \
                   SELECT 1 FROM authorization_business_members abm \
                   WHERE abm.user_id = ? AND abm.business_id = b.id AND abm.status = 'active' \
                 ))) AS SIGNED)",
        )
        .bind(resolved_business_id)
        .bind(user_id)
        .bind(user_id)
        .fetch_one(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        let present = row
            .try_get::<i64, _>(0)
            .map_err(|error| error.to_string())?;
        Ok(present != 0)
    }
}

#[async_trait]
impl MemberLocationRepository for SqlxMemberLocationRepository {
    async fn erase_user_data(&self, user_id: i64) -> Result<(), String> {
        sqlx::query("DELETE FROM pos_member_locations WHERE user_id = ?")
            .bind(user_id)
            .execute(&self.pool)
            .await
            .map_err(|error| error.to_string())?;
        Ok(())
    }

    async fn list_for_user(
        &self,
        business_id: i64,
        user_id: i64,
    ) -> Result<Vec<MemberLocation>, String> {
        let rows = sqlx::query(
            "SELECT CAST(id AS SIGNED), CAST(business_id AS SIGNED), CAST(user_id AS SIGNED), \
                    CAST(location_id AS SIGNED), CAST(can_manage_pos_users AS SIGNED), \
                    CAST(can_manage_terminals AS SIGNED), CAST(can_view_reports AS SIGNED), \
                    CAST(created_at AS DATETIME) AS created_at \
             FROM pos_member_locations WHERE business_id = ? AND user_id = ?",
        )
        .bind(business_id)
        .bind(user_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        let mut items = Vec::with_capacity(rows.len());
        for row in rows {
            items.push(MemberLocation {
                id: row.try_get::<i64, _>(0).map_err(|e| e.to_string())?,
                business_id: row.try_get::<i64, _>(1).map_err(|e| e.to_string())?,
                user_id: row.try_get::<i64, _>(2).map_err(|e| e.to_string())?,
                location_id: row.try_get::<i64, _>(3).map_err(|e| e.to_string())?,
                can_manage_pos_users: row
                    .try_get::<Option<i64>, _>(4)
                    .map_err(|e| e.to_string())?
                    .map(|value| value != 0)
                    .unwrap_or(false),
                can_manage_terminals: row
                    .try_get::<Option<i64>, _>(5)
                    .map_err(|e| e.to_string())?
                    .map(|value| value != 0)
                    .unwrap_or(false),
                can_view_reports: row
                    .try_get::<Option<i64>, _>(6)
                    .map_err(|e| e.to_string())?
                    .map(|value| value != 0)
                    .unwrap_or(false),
                created_at: row
                    .try_get::<Option<NaiveDateTime>, _>(7)
                    .map_err(|e| e.to_string())?,
            });
        }
        Ok(items)
    }

    async fn get_my_locations(
        &self,
        business_id: i64,
        user_id: i64,
    ) -> Result<Vec<MyLocation>, String> {
        let rows = sqlx::query(
            "SELECT CAST(ml.location_id AS SIGNED), l.name, l.address, l.phone \
             FROM pos_member_locations ml \
             JOIN pos_locations l ON l.id = ml.location_id AND l.business_id = ml.business_id \
             WHERE ml.business_id = ? AND ml.user_id = ? \
             ORDER BY l.name ASC",
        )
        .bind(business_id)
        .bind(user_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        let mut items = Vec::with_capacity(rows.len());
        for row in rows {
            items.push(MyLocation {
                location_id: row.try_get::<i64, _>(0).map_err(|e| e.to_string())?,
                name: row.try_get::<String, _>(1).map_err(|e| e.to_string())?,
                address: row
                    .try_get::<Option<String>, _>(2)
                    .map_err(|e| e.to_string())?
                    .unwrap_or_default(),
                phone: row
                    .try_get::<Option<String>, _>(3)
                    .map_err(|e| e.to_string())?
                    .unwrap_or_default(),
            });
        }
        Ok(items)
    }

    async fn get_business_locations(&self, business_id: i64) -> Result<Vec<MyLocation>, String> {
        let rows = sqlx::query(
            "SELECT CAST(l.id AS SIGNED) AS location_id, l.name, l.address, l.phone \
             FROM pos_locations l \
             WHERE l.business_id = ? AND l.is_active = TRUE \
             ORDER BY l.name ASC",
        )
        .bind(business_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        let mut items = Vec::with_capacity(rows.len());
        for row in rows {
            items.push(MyLocation {
                location_id: row.try_get::<i64, _>(0).map_err(|e| e.to_string())?,
                name: row.try_get::<String, _>(1).map_err(|e| e.to_string())?,
                address: row
                    .try_get::<Option<String>, _>(2)
                    .map_err(|e| e.to_string())?
                    .unwrap_or_default(),
                phone: row
                    .try_get::<Option<String>, _>(3)
                    .map_err(|e| e.to_string())?
                    .unwrap_or_default(),
            });
        }
        Ok(items)
    }

    async fn get_location_roster(
        &self,
        business_id: i64,
        location_id: i64,
    ) -> Result<Vec<RosterEntry>, String> {
        let rows = sqlx::query(
            "SELECT CAST(ml.user_id AS SIGNED), \
                    CAST(ml.can_manage_pos_users AS SIGNED), \
                    CAST((pu.id IS NOT NULL AND COALESCE(pu.pin_hash, '') != '') AS SIGNED) AS has_pin, \
                    COALESCE(pu.role, '') AS pos_role \
             FROM pos_member_locations ml \
             LEFT JOIN pos_users pu \
                    ON pu.user_id = ml.user_id \
                   AND pu.location_id = ml.location_id \
                   AND pu.business_id = ml.business_id \
                   AND pu.is_active = TRUE \
             WHERE ml.business_id = ? AND ml.location_id = ? \
             ORDER BY ml.user_id ASC",
        )
        .bind(business_id)
        .bind(location_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        let mut out = Vec::with_capacity(rows.len());
        for row in rows {
            let user_id = row.try_get::<i64, _>(0).map_err(|e| e.to_string())?;
            let can_manage_pos_users = row
                .try_get::<Option<i64>, _>(1)
                .map_err(|e| e.to_string())?
                .map(|value| value != 0)
                .unwrap_or(false);
            let has_pin = row
                .try_get::<Option<i64>, _>(2)
                .map_err(|e| e.to_string())?
                .map(|value| value != 0)
                .unwrap_or(false);
            let pos_role = row
                .try_get::<Option<String>, _>(3)
                .map_err(|e| e.to_string())?
                .unwrap_or_default();
            let name = self.business_user_name(business_id, user_id).await?;
            out.push(RosterEntry {
                user_id,
                name,
                has_pin,
                is_manager: can_manage_pos_users,
                pos_role,
            });
        }
        out.sort_by(|left, right| left.name.to_lowercase().cmp(&right.name.to_lowercase()));
        Ok(out)
    }

    async fn is_assigned_to_location(
        &self,
        business_id: i64,
        user_id: i64,
        location_id: i64,
    ) -> Result<bool, String> {
        let row = sqlx::query(
            "SELECT CAST(EXISTS( \
               SELECT 1 FROM pos_member_locations \
               WHERE business_id = ? AND user_id = ? AND location_id = ? \
             ) AS SIGNED)",
        )
        .bind(business_id)
        .bind(user_id)
        .bind(location_id)
        .fetch_one(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(row.try_get::<i64, _>(0).map_err(|e| e.to_string())? != 0)
    }

    async fn user_belongs_to_business(
        &self,
        business_id: i64,
        user_id: i64,
    ) -> Result<bool, String> {
        self.is_business_user(business_id, user_id).await
    }

    async fn location_belongs_to_business(
        &self,
        business_id: i64,
        location_id: i64,
    ) -> Result<bool, String> {
        let row = sqlx::query(
            "SELECT CAST(EXISTS( \
               SELECT 1 FROM pos_locations l \
               WHERE l.business_id = ? AND l.id = ? \
             ) AS SIGNED)",
        )
        .bind(business_id)
        .bind(location_id)
        .fetch_one(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(row.try_get::<i64, _>(0).map_err(|e| e.to_string())? != 0)
    }

    async fn assign(
        &self,
        business_id: i64,
        user_id: i64,
        location_id: i64,
        can_manage_pos_users: bool,
        can_manage_terminals: bool,
        can_view_reports: bool,
    ) -> Result<i64, String> {
        let result = sqlx::query(
            "INSERT INTO pos_member_locations \
               (business_id, user_id, location_id, \
                can_manage_pos_users, can_manage_terminals, can_view_reports) \
             VALUES (?, ?, ?, ?, ?, ?) \
             ON DUPLICATE KEY UPDATE \
               id = LAST_INSERT_ID(id), \
               can_manage_pos_users = VALUES(can_manage_pos_users), \
               can_manage_terminals = VALUES(can_manage_terminals), \
               can_view_reports = VALUES(can_view_reports)",
        )
        .bind(business_id)
        .bind(user_id)
        .bind(location_id)
        .bind(can_manage_pos_users)
        .bind(can_manage_terminals)
        .bind(can_view_reports)
        .execute(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(result.last_insert_id() as i64)
    }

    async fn remove(&self, business_id: i64, id: i64) -> Result<(), String> {
        sqlx::query("DELETE FROM pos_member_locations WHERE business_id = ? AND id = ?")
            .bind(business_id)
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|error| error.to_string())?;
        Ok(())
    }
}
