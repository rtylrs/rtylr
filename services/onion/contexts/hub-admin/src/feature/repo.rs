use std::collections::HashMap;

use sqlx::mysql::MySqlPool;
use sqlx::{MySql, QueryBuilder, Row, Transaction};

use crate::feature::domain::{Condition, Flag, Rule, Target};

#[derive(Clone)]
pub struct FeatureRepository {
    pub pool: MySqlPool,
}

impl FeatureRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }

    pub async fn list_flags(&self) -> Result<Vec<Flag>, String> {
        let rows = sqlx::query(
            "SELECT feature_key, description, CAST(enabled AS SIGNED), rollout_percentage, variant_on, variant_off \
             FROM feature_flags ORDER BY feature_key ASC",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(rows
            .into_iter()
            .map(|row| Flag {
                key: row.get(0),
                description: row.get(1),
                enabled: row.get::<i64, _>(2) != 0,
                rollout_percentage: row.get::<i32, _>(3),
                variant_on: row.get(4),
                variant_off: row.get(5),
            })
            .collect())
    }

    pub async fn upsert_flag(&self, flag: &Flag) -> Result<(), String> {
        sqlx::query(
            "INSERT INTO feature_flags (feature_key, description, enabled, rollout_percentage, variant_on, variant_off) \
             VALUES (?, ?, ?, ?, ?, ?) \
             ON DUPLICATE KEY UPDATE description = VALUES(description), enabled = VALUES(enabled), \
               rollout_percentage = VALUES(rollout_percentage), variant_on = VALUES(variant_on), \
               variant_off = VALUES(variant_off)",
        )
        .bind(&flag.key)
        .bind(&flag.description)
        .bind(flag.enabled)
        .bind(flag.rollout_percentage)
        .bind(&flag.variant_on)
        .bind(&flag.variant_off)
        .execute(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(())
    }

    pub async fn delete_flag(&self, key: &str) -> Result<(), String> {
        sqlx::query("DELETE FROM feature_flags WHERE feature_key = ?")
            .bind(key)
            .execute(&self.pool)
            .await
            .map_err(|error| error.to_string())?;
        Ok(())
    }

    pub async fn get_user_email(&self, user_id: i64) -> Result<String, String> {
        let email = sqlx::query_scalar::<_, String>("SELECT email FROM users WHERE id = ?")
            .bind(user_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|error| error.to_string())?;
        Ok(email.unwrap_or_default())
    }

    pub async fn list_targets_by_owner(&self, owner_id: i64) -> Result<Vec<Target>, String> {
        let rows = sqlx::query(
            "SELECT id, feature_key, owner_id, CAST(enabled AS SIGNED), variant, CAST(created_at AS DATETIME) AS created_at, CAST(updated_at AS DATETIME) AS updated_at \
             FROM feature_targets WHERE owner_id = ?",
        )
        .bind(owner_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(rows
            .into_iter()
            .map(|row| Target {
                feature_key: row.get(1),
                owner_id: row.get(2),
                enabled: row.get::<i64, _>(3) != 0,
                variant: row.get::<Option<String>, _>(4).unwrap_or_default(),
            })
            .collect())
    }

    pub async fn list_targets_by_key(&self, key: &str) -> Result<Vec<Target>, String> {
        let rows = sqlx::query(
            "SELECT id, feature_key, owner_id, CAST(enabled AS SIGNED), variant, CAST(created_at AS DATETIME) AS created_at, CAST(updated_at AS DATETIME) AS updated_at \
             FROM feature_targets WHERE feature_key = ? ORDER BY owner_id ASC",
        )
        .bind(key)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(rows
            .into_iter()
            .map(|row| Target {
                feature_key: row.get(1),
                owner_id: row.get(2),
                enabled: row.get::<i64, _>(3) != 0,
                variant: row.get::<Option<String>, _>(4).unwrap_or_default(),
            })
            .collect())
    }

    pub async fn upsert_target(&self, target: &Target) -> Result<(), String> {
        let variant = if target.variant.is_empty() {
            None
        } else {
            Some(target.variant.as_str())
        };
        sqlx::query(
            "INSERT INTO feature_targets (feature_key, owner_id, enabled, variant) \
             VALUES (?, ?, ?, ?) \
             ON DUPLICATE KEY UPDATE enabled = VALUES(enabled), variant = VALUES(variant)",
        )
        .bind(&target.feature_key)
        .bind(target.owner_id)
        .bind(target.enabled)
        .bind(variant)
        .execute(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(())
    }

    pub async fn delete_target(&self, key: &str, owner_id: i64) -> Result<(), String> {
        sqlx::query("DELETE FROM feature_targets WHERE feature_key = ? AND owner_id = ?")
            .bind(key)
            .bind(owner_id)
            .execute(&self.pool)
            .await
            .map_err(|error| error.to_string())?;
        Ok(())
    }

    pub async fn list_rules_by_key(&self, key: &str) -> Result<Vec<Rule>, String> {
        let rule_rows = sqlx::query(
            "SELECT id, feature_key, priority, description, variant, rollout_percentage, CAST(enabled AS SIGNED), CAST(created_at AS DATETIME) AS created_at, CAST(updated_at AS DATETIME) AS updated_at \
             FROM feature_rules WHERE feature_key = ? ORDER BY priority ASC, id ASC",
        )
        .bind(key)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        let rule_ids: Vec<i64> = rule_rows.iter().map(|row| row.get(0)).collect();
        let mut conditions_by_rule: HashMap<i64, Vec<Condition>> = HashMap::new();
        if !rule_ids.is_empty() {
            let mut query = QueryBuilder::<MySql>::new(
                "SELECT id, rule_id, attribute, operator, value, CAST(created_at AS DATETIME) AS created_at \
                 FROM feature_rule_conditions WHERE rule_id IN (",
            );
            {
                let mut separated = query.separated(", ");
                for id in &rule_ids {
                    separated.push_bind(*id);
                }
            }
            query.push(") ORDER BY rule_id ASC, id ASC");
            let rows = query
                .build()
                .fetch_all(&self.pool)
                .await
                .map_err(|error| error.to_string())?;
            for row in rows {
                let rule_id: i64 = row.get(1);
                conditions_by_rule
                    .entry(rule_id)
                    .or_default()
                    .push(Condition {
                        attribute: row.get(2),
                        operator: row.get(3),
                        value: row.get(4),
                    });
            }
        }
        Ok(rule_rows
            .into_iter()
            .map(|row| {
                let id: i64 = row.get(0);
                Rule {
                    id,
                    feature_key: row.get(1),
                    priority: row.get::<i32, _>(2),
                    description: row.get(3),
                    variant: row.get(4),
                    rollout_percentage: row.get::<i32, _>(5),
                    enabled: row.get::<i64, _>(6) != 0,
                    conditions: conditions_by_rule.remove(&id).unwrap_or_default(),
                }
            })
            .collect())
    }

    pub async fn list_enabled_rules(&self) -> Result<Vec<Rule>, String> {
        let rule_rows = sqlx::query(
            "SELECT id, feature_key, priority, description, variant, rollout_percentage, CAST(enabled AS SIGNED), CAST(created_at AS DATETIME) AS created_at, CAST(updated_at AS DATETIME) AS updated_at \
             FROM feature_rules WHERE enabled = 1 ORDER BY feature_key ASC, priority ASC, id ASC",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        let condition_rows = sqlx::query(
            "SELECT id, rule_id, attribute, operator, value, CAST(created_at AS DATETIME) AS created_at FROM feature_rule_conditions",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        let mut conditions_by_rule: HashMap<i64, Vec<Condition>> = HashMap::new();
        for row in condition_rows {
            let rule_id: i64 = row.get(1);
            conditions_by_rule
                .entry(rule_id)
                .or_default()
                .push(Condition {
                    attribute: row.get(2),
                    operator: row.get(3),
                    value: row.get(4),
                });
        }
        Ok(rule_rows
            .into_iter()
            .map(|row| {
                let id: i64 = row.get(0);
                Rule {
                    id,
                    feature_key: row.get(1),
                    priority: row.get::<i32, _>(2),
                    description: row.get(3),
                    variant: row.get(4),
                    rollout_percentage: row.get::<i32, _>(5),
                    enabled: row.get::<i64, _>(6) != 0,
                    conditions: conditions_by_rule.remove(&id).unwrap_or_default(),
                }
            })
            .collect())
    }

    pub async fn create_rule(&self, rule: &Rule) -> Result<i64, String> {
        let mut tx = self.pool.begin().await.map_err(|error| error.to_string())?;
        let outcome: Result<i64, String> = async {
            let result = sqlx::query(
                "INSERT INTO feature_rules (feature_key, priority, description, variant, rollout_percentage, enabled) \
                 VALUES (?, ?, ?, ?, ?, ?)",
            )
            .bind(&rule.feature_key)
            .bind(rule.priority)
            .bind(&rule.description)
            .bind(&rule.variant)
            .bind(rule.rollout_percentage)
            .bind(rule.enabled)
            .execute(&mut *tx)
            .await
            .map_err(|error| error.to_string())?;
            let id = result.last_insert_id() as i64;
            insert_conditions(&mut tx, id, &rule.conditions).await?;
            Ok(id)
        }
        .await;
        match outcome {
            Ok(id) => {
                tx.commit().await.map_err(|error| error.to_string())?;
                Ok(id)
            }
            Err(error) => {
                let _ = tx.rollback().await;
                Err(error)
            }
        }
    }

    pub async fn update_rule(&self, rule: &Rule) -> Result<(), String> {
        sqlx::query(
            "UPDATE feature_rules SET priority = ?, description = ?, variant = ?, rollout_percentage = ?, enabled = ? \
             WHERE id = ?",
        )
        .bind(rule.priority)
        .bind(&rule.description)
        .bind(&rule.variant)
        .bind(rule.rollout_percentage)
        .bind(rule.enabled)
        .bind(rule.id)
        .execute(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(())
    }

    pub async fn delete_rule(&self, id: i64) -> Result<(), String> {
        sqlx::query("DELETE FROM feature_rules WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|error| error.to_string())?;
        Ok(())
    }

    pub async fn replace_rule_conditions(
        &self,
        rule_id: i64,
        conditions: &[Condition],
    ) -> Result<(), String> {
        let mut tx = self.pool.begin().await.map_err(|error| error.to_string())?;
        let outcome: Result<(), String> = async {
            sqlx::query("DELETE FROM feature_rule_conditions WHERE rule_id = ?")
                .bind(rule_id)
                .execute(&mut *tx)
                .await
                .map_err(|error| error.to_string())?;
            insert_conditions(&mut tx, rule_id, conditions).await?;
            Ok(())
        }
        .await;
        match outcome {
            Ok(()) => tx.commit().await.map_err(|error| error.to_string()),
            Err(error) => {
                let _ = tx.rollback().await;
                Err(error)
            }
        }
    }
}

async fn insert_conditions(
    tx: &mut Transaction<'_, MySql>,
    rule_id: i64,
    conditions: &[Condition],
) -> Result<(), String> {
    if conditions.is_empty() {
        return Ok(());
    }
    let mut query = QueryBuilder::<MySql>::new(
        "INSERT INTO feature_rule_conditions (rule_id, attribute, operator, value) ",
    );
    query.push_values(conditions, |mut row, condition| {
        row.push_bind(rule_id)
            .push_bind(condition.attribute.clone())
            .push_bind(condition.operator.clone())
            .push_bind(condition.value.clone());
    });
    query
        .build()
        .execute(&mut **tx)
        .await
        .map_err(|error| error.to_string())?;
    Ok(())
}
