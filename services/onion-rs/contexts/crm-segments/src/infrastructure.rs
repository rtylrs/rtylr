use async_trait::async_trait;
use chrono::NaiveDateTime;
use onion_platform::booking_outbox::go_json_string;
use serde::Deserialize;
use sqlx::mysql::MySqlPool;
use sqlx::Row;

use crate::application::SegmentRepository;
use crate::domain::{Segment, SegmentCustomer, SegmentError, SegmentInput, SegmentUpdateInput};

const SEGMENT_COLUMNS: &str = "CAST(id AS SIGNED), CAST(owner_id AS SIGNED), \
    CAST(business_id AS SIGNED), name, description, CAST(rules AS CHAR), \
    CAST(customer_count AS SIGNED), CAST(last_calculated_at AS DATETIME), CAST(created_at AS DATETIME), CAST(updated_at AS DATETIME)";

#[derive(Clone)]
pub struct SqlxSegmentRepository {
    pool: MySqlPool,
}

impl SqlxSegmentRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }
}

fn optional(value: &str) -> Option<&str> {
    if value.is_empty() {
        None
    } else {
        Some(value)
    }
}

fn segment_from_row(row: &sqlx::mysql::MySqlRow) -> Result<Segment, SegmentError> {
    let rules = row
        .try_get::<Option<String>, _>(5)
        .map_err(|e| SegmentError::Other(e.to_string()))?
        .map(String::into_bytes)
        .unwrap_or_default();
    Ok(Segment {
        id: row
            .try_get::<i64, _>(0)
            .map_err(|e| SegmentError::Other(e.to_string()))?,
        owner_id: row
            .try_get::<i64, _>(1)
            .map_err(|e| SegmentError::Other(e.to_string()))?,
        business_id: row
            .try_get::<i64, _>(2)
            .map_err(|e| SegmentError::Other(e.to_string()))?,
        name: row
            .try_get::<Option<String>, _>(3)
            .map_err(|e| SegmentError::Other(e.to_string()))?
            .unwrap_or_default(),
        description: row
            .try_get::<Option<String>, _>(4)
            .map_err(|e| SegmentError::Other(e.to_string()))?
            .unwrap_or_default(),
        filters: rules,
        customer_count: row
            .try_get::<Option<i64>, _>(6)
            .map_err(|e| SegmentError::Other(e.to_string()))?
            .unwrap_or(0),
        last_calculated_at: row
            .try_get::<Option<NaiveDateTime>, _>(7)
            .map_err(|e| SegmentError::Other(e.to_string()))?,
        created_at: row
            .try_get::<Option<NaiveDateTime>, _>(8)
            .map_err(|e| SegmentError::Other(e.to_string()))?,
        updated_at: row
            .try_get::<Option<NaiveDateTime>, _>(9)
            .map_err(|e| SegmentError::Other(e.to_string()))?,
    })
}

fn filters_string(filters: &[u8]) -> Result<String, SegmentError> {
    if filters.is_empty() {
        return Ok("{}".to_string());
    }
    String::from_utf8(filters.to_vec()).map_err(|error| SegmentError::Other(error.to_string()))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RuleFieldKind {
    Text,
    Numeric,
    Boolean,
    JsonArray,
}

#[derive(Debug, Clone, Copy)]
struct RuleFieldSpec {
    column: &'static str,
    kind: RuleFieldKind,
}

fn rule_field_spec(key: &str) -> Option<RuleFieldSpec> {
    let spec = match key {
        "totalspent" => RuleFieldSpec {
            column: "total_spent",
            kind: RuleFieldKind::Numeric,
        },
        "visits" | "visitcount" => RuleFieldSpec {
            column: "visit_count",
            kind: RuleFieldKind::Numeric,
        },
        "points" | "loyaltypoints" => RuleFieldSpec {
            column: "loyalty_points",
            kind: RuleFieldKind::Numeric,
        },
        "tier" | "loyaltytier" => RuleFieldSpec {
            column: "loyalty_tier",
            kind: RuleFieldKind::Text,
        },
        "email" => RuleFieldSpec {
            column: "email",
            kind: RuleFieldKind::Text,
        },
        "phone" => RuleFieldSpec {
            column: "phone",
            kind: RuleFieldKind::Text,
        },
        "city" => RuleFieldSpec {
            column: "city",
            kind: RuleFieldKind::Text,
        },
        "country" => RuleFieldSpec {
            column: "country",
            kind: RuleFieldKind::Text,
        },
        "firstname" => RuleFieldSpec {
            column: "first_name",
            kind: RuleFieldKind::Text,
        },
        "lastname" => RuleFieldSpec {
            column: "last_name",
            kind: RuleFieldKind::Text,
        },
        "isactive" => RuleFieldSpec {
            column: "is_active",
            kind: RuleFieldKind::Boolean,
        },
        "tags" => RuleFieldSpec {
            column: "tags",
            kind: RuleFieldKind::JsonArray,
        },
        _ => return None,
    };
    Some(spec)
}

struct ParsedRule {
    spec: RuleFieldSpec,
    op: String,
    val: String,
    bool_value: bool,
}

#[derive(Debug, Clone)]
pub enum RuleArg {
    Int(i64),
    Text(String),
    Bool(bool),
}

fn is_numeric(value: &str) -> bool {
    if value.is_empty() {
        return false;
    }
    let mut dot = false;
    for (index, character) in value.chars().enumerate() {
        match character {
            '0'..='9' => {}
            '.' if !dot => dot = true,
            '-' if index == 0 => {}
            _ => return false,
        }
    }
    true
}

fn normalize_bool(value: &str) -> bool {
    matches!(value.trim().to_lowercase().as_str(), "true" | "1" | "yes")
}

fn like_escape(value: &str) -> String {
    value
        .replace('!', "!!")
        .replace('%', "!%")
        .replace('_', "!_")
}

fn parse_rule(raw: &str) -> Option<ParsedRule> {
    let mut tokens = raw.trim().split_whitespace();
    let field_token = tokens.next()?;
    let op_token = tokens.next()?;
    let first_value = tokens.next()?;
    let mut value = first_value.to_string();
    for token in tokens {
        value.push(' ');
        value.push_str(token);
    }
    let field_key = field_token.to_lowercase().replace('_', "").replace('-', "");
    let spec = rule_field_spec(&field_key)?;
    let op = op_token.to_lowercase();
    if spec.kind == RuleFieldKind::Numeric && !is_numeric(&value) {
        return None;
    }
    let bool_value = if spec.kind == RuleFieldKind::Boolean {
        normalize_bool(&value)
    } else {
        false
    };
    Some(ParsedRule {
        spec,
        op,
        val: value,
        bool_value,
    })
}

impl ParsedRule {
    fn value_arg(&self) -> RuleArg {
        if self.spec.kind == RuleFieldKind::Boolean {
            RuleArg::Bool(self.bool_value)
        } else {
            RuleArg::Text(self.val.clone())
        }
    }

    fn sql(&self) -> (String, Vec<RuleArg>) {
        let column = self.spec.column;
        let empty = || (String::new(), Vec::new());
        match self.op.as_str() {
            ">" | ">=" | "<" | "<=" => {
                if self.spec.kind != RuleFieldKind::Numeric {
                    return empty();
                }
                (
                    format!("{column} {} ?", self.op),
                    vec![RuleArg::Text(self.val.clone())],
                )
            }
            "=" | "==" => {
                if self.spec.kind == RuleFieldKind::JsonArray {
                    return (
                        "JSON_CONTAINS(tags, ?)".to_string(),
                        vec![RuleArg::Text(go_json_string(&self.val))],
                    );
                }
                (format!("{column} = ?"), vec![self.value_arg()])
            }
            "!=" | "<>" => (format!("{column} <> ?"), vec![self.value_arg()]),
            "contains" => {
                if matches!(
                    self.spec.kind,
                    RuleFieldKind::Numeric | RuleFieldKind::Boolean
                ) {
                    return empty();
                }
                if self.spec.kind == RuleFieldKind::JsonArray {
                    return (
                        "JSON_CONTAINS(tags, ?)".to_string(),
                        vec![RuleArg::Text(go_json_string(&self.val))],
                    );
                }
                (
                    format!("{column} LIKE ? ESCAPE '!'"),
                    vec![RuleArg::Text(format!("%{}%", like_escape(&self.val)))],
                )
            }
            "starts" | "startswith" | "starts_with" => {
                if matches!(
                    self.spec.kind,
                    RuleFieldKind::Numeric | RuleFieldKind::Boolean | RuleFieldKind::JsonArray
                ) {
                    return empty();
                }
                (
                    format!("{column} LIKE ? ESCAPE '!'"),
                    vec![RuleArg::Text(format!("{}%", like_escape(&self.val)))],
                )
            }
            "ends" | "endswith" | "ends_with" => {
                if matches!(
                    self.spec.kind,
                    RuleFieldKind::Numeric | RuleFieldKind::Boolean | RuleFieldKind::JsonArray
                ) {
                    return empty();
                }
                (
                    format!("{column} LIKE ? ESCAPE '!'"),
                    vec![RuleArg::Text(format!("%{}", like_escape(&self.val)))],
                )
            }
            _ => empty(),
        }
    }
}

#[derive(Deserialize)]
struct RulesDoc {
    #[serde(default)]
    rules: Vec<String>,
}

pub(crate) fn supports_rule(raw: &str) -> bool {
    parse_rule(raw).is_some_and(|rule| !rule.sql().0.is_empty())
}
pub fn segment_rule_filter(filters: &[u8]) -> Option<(String, Vec<RuleArg>)> {
    if filters.is_empty() {
        return None;
    }
    let doc: RulesDoc = serde_json::from_slice(filters).ok()?;
    let mut conditions = Vec::new();
    let mut args = Vec::new();
    for raw in &doc.rules {
        let Some(rule) = parse_rule(raw) else {
            continue;
        };
        let (fragment, rule_args) = rule.sql();
        if fragment.is_empty() {
            continue;
        }
        conditions.push(fragment);
        args.extend(rule_args);
    }
    if conditions.is_empty() {
        return None;
    }
    Some((conditions.join(" AND "), args))
}

fn customer_from_row(row: &sqlx::mysql::MySqlRow) -> Result<SegmentCustomer, SegmentError> {
    let tags_raw = row
        .try_get::<Option<String>, _>(16)
        .map_err(|e| SegmentError::Other(e.to_string()))?;
    let tags = tags_raw
        .filter(|value| !value.is_empty())
        .and_then(|value| serde_json::from_str::<Vec<String>>(&value).ok())
        .unwrap_or_default();
    let total_spent = row
        .try_get::<Option<String>, _>(12)
        .map_err(|e| SegmentError::Other(e.to_string()))?
        .and_then(|value| value.parse::<f64>().ok())
        .unwrap_or(0.0);
    let date_of_birth = row
        .try_get::<Option<String>, _>(6)
        .map_err(|e| SegmentError::Other(e.to_string()))?
        .filter(|value| !value.is_empty());
    Ok(SegmentCustomer {
        consent: row
            .try_get::<Option<serde_json::Value>, _>(21)
            .map_err(|e| SegmentError::Other(e.to_string()))?
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default(),
        id: row
            .try_get::<i64, _>(0)
            .map_err(|e| SegmentError::Other(e.to_string()))?,
        owner_id: row
            .try_get::<i64, _>(1)
            .map_err(|e| SegmentError::Other(e.to_string()))?,
        first_name: row
            .try_get::<Option<String>, _>(2)
            .map_err(|e| SegmentError::Other(e.to_string()))?
            .unwrap_or_default(),
        last_name: row
            .try_get::<Option<String>, _>(3)
            .map_err(|e| SegmentError::Other(e.to_string()))?
            .unwrap_or_default(),
        email: row
            .try_get::<Option<String>, _>(4)
            .map_err(|e| SegmentError::Other(e.to_string()))?
            .unwrap_or_default(),
        phone: row
            .try_get::<Option<String>, _>(5)
            .map_err(|e| SegmentError::Other(e.to_string()))?
            .unwrap_or_default(),
        date_of_birth,
        gender: row
            .try_get::<Option<String>, _>(7)
            .map_err(|e| SegmentError::Other(e.to_string()))?
            .unwrap_or_default(),
        address: row
            .try_get::<Option<String>, _>(8)
            .map_err(|e| SegmentError::Other(e.to_string()))?
            .unwrap_or_default(),
        city: row
            .try_get::<Option<String>, _>(9)
            .map_err(|e| SegmentError::Other(e.to_string()))?
            .unwrap_or_default(),
        country: row
            .try_get::<Option<String>, _>(10)
            .map_err(|e| SegmentError::Other(e.to_string()))?
            .unwrap_or_default(),
        loyalty_points: row
            .try_get::<Option<i64>, _>(11)
            .map_err(|e| SegmentError::Other(e.to_string()))?
            .unwrap_or(0),
        total_spent,
        visit_count: row
            .try_get::<Option<i64>, _>(13)
            .map_err(|e| SegmentError::Other(e.to_string()))?
            .unwrap_or(0),
        last_visit_at: row
            .try_get::<Option<NaiveDateTime>, _>(14)
            .map_err(|e| SegmentError::Other(e.to_string()))?,
        loyalty_tier: row
            .try_get::<Option<String>, _>(15)
            .map_err(|e| SegmentError::Other(e.to_string()))?
            .unwrap_or_default(),
        tags,
        notes: row
            .try_get::<Option<String>, _>(17)
            .map_err(|e| SegmentError::Other(e.to_string()))?
            .unwrap_or_default(),
        is_active: row
            .try_get::<Option<i64>, _>(18)
            .map_err(|e| SegmentError::Other(e.to_string()))?
            .map(|value| value != 0)
            .unwrap_or(false),
        created_at: row
            .try_get::<Option<NaiveDateTime>, _>(19)
            .map_err(|e| SegmentError::Other(e.to_string()))?,
        updated_at: row
            .try_get::<Option<NaiveDateTime>, _>(20)
            .map_err(|e| SegmentError::Other(e.to_string()))?,
    })
}

#[async_trait]
impl SegmentRepository for SqlxSegmentRepository {
    async fn list(&self, business_id: i64) -> Result<Vec<Segment>, SegmentError> {
        let query = format!(
            "SELECT {SEGMENT_COLUMNS} FROM crm_segments WHERE business_id = ? \
             ORDER BY created_at DESC LIMIT 100"
        );
        let rows = sqlx::query(&query)
            .bind(business_id)
            .fetch_all(&self.pool)
            .await
            .map_err(|error| SegmentError::Other(error.to_string()))?;
        let mut items = Vec::with_capacity(rows.len());
        for row in &rows {
            items.push(segment_from_row(row)?);
        }
        Ok(items)
    }

    async fn get_by_id(&self, business_id: i64, id: i64) -> Result<Segment, SegmentError> {
        let query =
            format!("SELECT {SEGMENT_COLUMNS} FROM crm_segments WHERE id = ? AND business_id = ?");
        let row = sqlx::query(&query)
            .bind(id)
            .bind(business_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|error| SegmentError::Other(error.to_string()))?;
        match row {
            Some(row) => segment_from_row(&row),
            None => Err(SegmentError::NotFound),
        }
    }

    async fn create(&self, input: &SegmentInput) -> Result<i64, SegmentError> {
        let filters = filters_string(&input.filters)?;
        let result = sqlx::query(
            "INSERT INTO crm_segments (owner_id, business_id, name, description, rules) \
             VALUES (?, ?, ?, ?, ?)",
        )
        .bind(input.owner_id)
        .bind(input.business_id)
        .bind(&input.name)
        .bind(optional(&input.description))
        .bind(filters)
        .execute(&self.pool)
        .await
        .map_err(|error| SegmentError::Other(error.to_string()))?;
        Ok(result.last_insert_id() as i64)
    }

    async fn update(&self, input: &SegmentUpdateInput) -> Result<(), SegmentError> {
        let business_id = if input.business_id == 0 {
            input.owner_id
        } else {
            input.business_id
        };
        let filters = filters_string(&input.filters)?;
        let result = sqlx::query(
            "UPDATE crm_segments SET name = ?, description = ?, rules = ? \
             WHERE id = ? AND business_id = ?",
        )
        .bind(&input.name)
        .bind(optional(&input.description))
        .bind(filters)
        .bind(input.id)
        .bind(business_id)
        .execute(&self.pool)
        .await
        .map_err(|error| SegmentError::Other(error.to_string()))?;
        if result.rows_affected() == 0 {
            return Err(SegmentError::NotFound);
        }
        Ok(())
    }

    async fn delete(&self, business_id: i64, id: i64) -> Result<(), SegmentError> {
        sqlx::query("DELETE FROM crm_segments WHERE id = ? AND business_id = ?")
            .bind(id)
            .bind(business_id)
            .execute(&self.pool)
            .await
            .map_err(|error| SegmentError::Other(error.to_string()))?;
        Ok(())
    }

    async fn list_customers(
        &self,
        business_id: i64,
        filters: &[u8],
        page: i64,
        page_size: i64,
    ) -> Result<(Vec<SegmentCustomer>, i64), SegmentError> {
        let page = if page < 1 { 1 } else { page };
        let page_size = if !(1..=100).contains(&page_size) {
            20
        } else {
            page_size
        };
        let offset = (page - 1) * page_size;

        let mut where_clause = "business_id = ? AND is_active = TRUE".to_string();
        let mut args = vec![RuleArg::Int(business_id)];
        if let Some((fragment, rule_args)) = segment_rule_filter(filters) {
            where_clause.push_str(" AND ");
            where_clause.push_str(&fragment);
            args.extend(rule_args);
        }

        let count_sql = format!("SELECT COUNT(*) FROM crm_customers WHERE {where_clause}");
        let mut count_query = sqlx::query(&count_sql);
        for arg in &args {
            count_query = match arg {
                RuleArg::Int(value) => count_query.bind(*value),
                RuleArg::Text(value) => count_query.bind(value.as_str()),
                RuleArg::Bool(value) => count_query.bind(*value),
            };
        }
        let count_row = count_query
            .fetch_one(&self.pool)
            .await
            .map_err(|error| SegmentError::Other(error.to_string()))?;
        let total = count_row
            .try_get::<i64, _>(0)
            .map_err(|e| SegmentError::Other(e.to_string()))?;

        let list_sql = format!(
            "SELECT CAST(id AS SIGNED), CAST(owner_id AS SIGNED), first_name, last_name, email, phone, \
                    CAST(date_of_birth AS CHAR), gender, address, city, country, \
                    CAST(loyalty_points AS SIGNED), CAST(total_spent AS CHAR), \
                    CAST(visit_count AS SIGNED), CAST(last_visit_at AS DATETIME), loyalty_tier, \
                    CAST(tags AS CHAR), notes, CAST(is_active AS SIGNED), CAST(created_at AS DATETIME), CAST(updated_at AS DATETIME), consent \
             FROM crm_customers WHERE {where_clause} \
             ORDER BY created_at DESC LIMIT ? OFFSET ?"
        );
        let mut list_query = sqlx::query(&list_sql);
        for arg in &args {
            list_query = match arg {
                RuleArg::Int(value) => list_query.bind(*value),
                RuleArg::Text(value) => list_query.bind(value.as_str()),
                RuleArg::Bool(value) => list_query.bind(*value),
            };
        }
        let rows = list_query
            .bind(page_size)
            .bind(offset)
            .fetch_all(&self.pool)
            .await
            .map_err(|error| SegmentError::Other(error.to_string()))?;
        let mut customers = Vec::with_capacity(rows.len());
        for row in &rows {
            customers.push(customer_from_row(row)?);
        }
        Ok((customers, total))
    }
}
