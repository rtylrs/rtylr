use async_trait::async_trait;
use chrono::NaiveDateTime;
use sqlx::mysql::MySqlPool;
use sqlx::{MySql, QueryBuilder, Row};

use crate::application::TerminalRepository;
use crate::domain::{
    register_lines, Branches, Place, Terminal, TerminalError, TerminalInput, TerminalUpdateInput,
};
use onion_platform::pos_history;

#[derive(Clone)]
pub struct SqlxTerminalRepository {
    pool: MySqlPool,
}

impl SqlxTerminalRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }

    async fn location_found(&self, business_id: i64, id: i64) -> Result<bool, String> {
        if business_id <= 0 || id <= 0 {
            return Ok(false);
        }
        let row = sqlx::query(
            "SELECT CAST(EXISTS( \
               SELECT 1 FROM pos_locations WHERE business_id = ? AND id = ? \
             ) AS SIGNED)",
        )
        .bind(business_id)
        .bind(id)
        .fetch_one(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(row
            .try_get::<i64, _>(0)
            .map_err(|error| error.to_string())?
            != 0)
    }
}

fn other(error: sqlx::Error) -> TerminalError {
    TerminalError::Other(error.to_string())
}

#[async_trait]
impl TerminalRepository for SqlxTerminalRepository {
    async fn list(
        &self,
        business_id: i64,
        branches: &Branches,
    ) -> Result<Vec<Terminal>, TerminalError> {
        let mut query = QueryBuilder::<MySql>::new(
            "SELECT CAST(id AS SIGNED), CAST(business_id AS SIGNED), CAST(branch_id AS SIGNED), \
                    name, device_id, CAST(is_active AS SIGNED), CAST(last_seen_at AS DATETIME) AS last_seen_at, CAST(created_at AS DATETIME) AS created_at \
             FROM pos_terminals WHERE business_id = ",
        );
        query.push_bind(business_id);
        if let Branches::Only(ids) = branches {
            if ids.is_empty() {
                return Ok(Vec::new());
            }
            query.push(" AND branch_id IN (");
            let mut list = query.separated(",");
            for id in ids {
                list.push_bind(*id);
            }
            query.push(")");
        }
        query.push(" ORDER BY name");
        let rows = query
            .build()
            .fetch_all(&self.pool)
            .await
            .map_err(|error| TerminalError::Other(error.to_string()))?;
        let mut terminals = Vec::with_capacity(rows.len());
        for row in rows {
            terminals.push(Terminal {
                id: row
                    .try_get::<i64, _>(0)
                    .map_err(|e| TerminalError::Other(e.to_string()))?,
                business_id: row
                    .try_get::<i64, _>(1)
                    .map_err(|e| TerminalError::Other(e.to_string()))?,
                branch_id: row
                    .try_get::<i64, _>(2)
                    .map_err(|e| TerminalError::Other(e.to_string()))?,
                name: row
                    .try_get::<String, _>(3)
                    .map_err(|e| TerminalError::Other(e.to_string()))?,
                device_id: row
                    .try_get::<Option<String>, _>(4)
                    .map_err(|e| TerminalError::Other(e.to_string()))?,
                is_active: row
                    .try_get::<Option<i64>, _>(5)
                    .map_err(|e| TerminalError::Other(e.to_string()))?
                    .map(|value| value != 0)
                    .unwrap_or(false),
                last_seen_at: row
                    .try_get::<Option<NaiveDateTime>, _>(6)
                    .map_err(|e| TerminalError::Other(e.to_string()))?,
                created_at: row
                    .try_get::<Option<NaiveDateTime>, _>(7)
                    .map_err(|e| TerminalError::Other(e.to_string()))?,
            });
        }
        Ok(terminals)
    }

    async fn create(&self, input: &TerminalInput) -> Result<i64, TerminalError> {
        if input.branch_id > 0 {
            let exists = self
                .location_found(input.business_id, input.branch_id)
                .await
                .map_err(TerminalError::Other)?;
            if !exists {
                return Err(TerminalError::LocationNotFound);
            }
        }
        let mut tx = self.pool.begin().await.map_err(other)?;
        let result = sqlx::query(
            "INSERT INTO pos_terminals (business_id, branch_id, name, device_id, is_active) \
             VALUES (?, ?, ?, ?, TRUE)",
        )
        .bind(input.business_id)
        .bind(input.branch_id)
        .bind(&input.name)
        .bind(input.device_id.as_deref())
        .execute(&mut *tx)
        .await
        .map_err(other)?;
        let id = result.last_insert_id() as i64;
        let after = Place {
            location: input.branch_id,
            name: input.name.clone(),
            active: true,
        };
        for line in register_lines(input.business_id, input.account, id, None, &after) {
            pos_history::write(&mut tx, &line).await.map_err(other)?;
        }
        tx.commit().await.map_err(other)?;
        Ok(id)
    }

    async fn update(&self, input: &TerminalUpdateInput) -> Result<(), TerminalError> {
        if input.branch_id > 0 {
            let exists = self
                .location_found(input.business_id, input.branch_id)
                .await
                .map_err(TerminalError::Other)?;
            if !exists {
                return Err(TerminalError::LocationNotFound);
            }
        }
        let mut tx = self.pool.begin().await.map_err(other)?;
        let (location, name, active) = sqlx::query_as::<_, (i64, String, Option<bool>)>(
            "SELECT branch_id, name, is_active FROM pos_terminals \
             WHERE id = ? AND business_id = ? FOR UPDATE",
        )
        .bind(input.id)
        .bind(input.business_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(other)?
        .ok_or(TerminalError::TerminalNotFound)?;
        // Checked while the row is locked, so a move in between cannot slip through.
        if input.expected_branch_id.is_some_and(|id| id != location) {
            return Err(TerminalError::TerminalMoved);
        }
        sqlx::query(
            "UPDATE pos_terminals SET branch_id = ?, name = ?, device_id = ?, is_active = ? \
             WHERE id = ? AND business_id = ?",
        )
        .bind(input.branch_id)
        .bind(&input.name)
        .bind(input.device_id.as_deref())
        .bind(input.is_active)
        .bind(input.id)
        .bind(input.business_id)
        .execute(&mut *tx)
        .await
        .map_err(other)?;
        let before = Place {
            location,
            name,
            active: active.unwrap_or(false),
        };
        let after = Place {
            location: input.branch_id,
            name: input.name.clone(),
            active: input.is_active,
        };
        for line in register_lines(
            input.business_id,
            input.account,
            input.id,
            Some(&before),
            &after,
        ) {
            pos_history::write(&mut tx, &line).await.map_err(other)?;
        }
        tx.commit().await.map_err(other)
    }

    async fn heartbeat(&self, terminal_id: i64, business_id: i64) -> Result<(), TerminalError> {
        let result = sqlx::query(
            "UPDATE pos_terminals SET last_seen_at = NOW() \
             WHERE id = ? AND business_id = ?",
        )
        .bind(terminal_id)
        .bind(business_id)
        .execute(&self.pool)
        .await
        .map_err(|error| TerminalError::Other(error.to_string()))?;
        if result.rows_affected() == 0 {
            return Err(TerminalError::TerminalNotFound);
        }
        Ok(())
    }

    async fn location_exists(
        &self,
        business_id: i64,
        location_id: i64,
    ) -> Result<bool, TerminalError> {
        self.location_found(business_id, location_id)
            .await
            .map_err(TerminalError::Other)
    }

    async fn branch_of(
        &self,
        business_id: i64,
        terminal_id: i64,
    ) -> Result<Option<i64>, TerminalError> {
        sqlx::query_scalar::<_, i64>(
            "SELECT CAST(branch_id AS SIGNED) FROM pos_terminals WHERE id = ? AND business_id = ?",
        )
        .bind(terminal_id)
        .bind(business_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| TerminalError::Other(error.to_string()))
    }

    async fn team_locations(
        &self,
        business_id: i64,
        user_id: i64,
    ) -> Result<Option<Vec<i64>>, TerminalError> {
        onion_pos_access::infrastructure::till_location_ids(&self.pool, business_id, user_id)
            .await
            .map_err(|error| TerminalError::Other(error.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    #[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
    async fn a_register_is_never_added_moved_or_removed_without_its_line() -> sqlx::Result<()> {
        let pool = sqlx::mysql::MySqlPoolOptions::new()
            .max_connections(1)
            .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
            .await?;
        for table in ["pos_locations", "pos_terminals", "pos_audit_log"] {
            sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
                "CREATE TEMPORARY TABLE fixture LIKE {table}; ALTER TABLE fixture RENAME TO {table};"
            )))
            .execute(&pool)
            .await?;
        }
        sqlx::query(
            "INSERT INTO pos_locations(id,owner_id,business_id,name) VALUES
               (2,1,1,'Hamra'),(3,1,1,'Mar Mikhael'),(4,30,9,'Other')",
        )
        .execute(&pool)
        .await?;
        let repository = SqlxTerminalRepository::new(pool.clone());
        let add = |business_id, branch_id| {
            let input = TerminalInput {
                business_id,
                account: 7,
                branch_id,
                name: "Bar".into(),
                device_id: None,
            };
            let repository = &repository;
            async move { repository.create(&input).await }
        };
        let bar = add(1, 2).await.unwrap();
        let theirs = add(9, 4).await.unwrap();
        let change = |business_id, branch_id, name: &str, is_active| {
            let input = TerminalUpdateInput {
                id: bar,
                business_id,
                account: 8,
                branch_id,
                name: name.into(),
                device_id: None,
                is_active,
                expected_branch_id: None,
            };
            let repository = &repository;
            async move { repository.update(&input).await }
        };
        assert_eq!(
            change(9, 4, "Bar", false).await,
            Err(TerminalError::TerminalNotFound)
        );
        for (branch, name, active) in [
            (2, "Bar", true),
            (2, "Terrace", true),
            (3, "Terrace", true),
            (3, "Terrace", false),
            (3, "Terrace", false),
        ] {
            change(1, branch, name, active).await.unwrap();
        }
        let lines: Vec<(String, i64, i64, i64, String)> = sqlx::query_as(
            "SELECT action,business_id,branch_id,employee_id,
                CAST(JSON_UNQUOTE(JSON_EXTRACT(after_state,'$.register_name')) AS CHAR)
             FROM pos_audit_log WHERE entity_id=terminal_id ORDER BY id",
        )
        .fetch_all(&pool)
        .await?;
        let line = |action: &str, business, branch, account, name: &str| {
            (
                format!("device.terminal_{action}"),
                business,
                branch,
                account,
                name.to_string(),
            )
        };
        assert_eq!(
            lines,
            [
                line("added", 1, 2, 7, "Bar"),
                line("added", 9, 4, 7, "Bar"),
                line("removed", 1, 2, 8, "Terrace"),
                line("added", 1, 3, 8, "Terrace"),
                line("removed", 1, 3, 8, "Terrace"),
            ]
        );
        assert_ne!(bar, theirs);

        sqlx::query("ALTER TABLE pos_audit_log DROP COLUMN action")
            .execute(&pool)
            .await?;
        assert!(change(1, 3, "Terrace", true).await.is_err());
        assert!(add(1, 2).await.is_err());
        let left: (i64, i64) =
            sqlx::query_as("SELECT COUNT(*),CAST(SUM(is_active) AS SIGNED) FROM pos_terminals")
                .fetch_one(&pool)
                .await?;
        assert_eq!(left, (2, 1));
        Ok(())
    }
}
