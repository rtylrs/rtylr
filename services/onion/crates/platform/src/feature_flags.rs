use sqlx::{MySqlConnection, Row};

fn rollout(salt: &str, subject: &str, percent: i64) -> bool {
    let hash = format!("{salt}:{subject}")
        .bytes()
        .fold(2166136261u32, |h, v| {
            (h ^ u32::from(v)).wrapping_mul(16777619)
        });
    i64::from(hash % 100) < percent
}
fn matches(actual: Option<&str>, op: &str, value: &str) -> bool {
    let present = actual.is_some();
    let b = actual.unwrap_or_default();
    let listed = || value.split(',').any(|v| v.trim() == b);
    let op = op.trim().to_ascii_lowercase();
    match op.as_str() {
        "neq" => !present || b != value,
        "nin" => !present || !listed(),
        _ if !present => false,
        "exists" => true,
        "" | "eq" => b == value,
        "in" => listed(),
        "contains" => b.contains(value),
        "prefix" => b.starts_with(value),
        "suffix" => b.ends_with(value),
        "regex" => regex::Regex::new(value).is_ok_and(|re| re.is_match(b)),
        _ => match (b.parse::<f64>(), value.trim().parse::<f64>()) {
            (Ok(a), Ok(n)) => match op.as_str() {
                "gt" => a > n,
                "lt" => a < n,
                "gte" => a >= n,
                "lte" => a <= n,
                _ => false,
            },
            _ => false,
        },
    }
}
pub async fn register_enabled(
    conn: &mut MySqlConnection,
    business: i64,
    user: i64,
) -> sqlx::Result<bool> {
    enabled(conn, "app.pos.register", business, user).await
}
pub async fn enabled(
    conn: &mut MySqlConnection,
    key: &str,
    business: i64,
    user: i64,
) -> sqlx::Result<bool> {
    let business = business.to_string();
    let user = (user > 0).then(|| user.to_string());
    if let Some(id) = &user {
        if let Some(target)=sqlx::query_scalar::<_,bool>("SELECT t.enabled FROM feature_targets t JOIN feature_flags f ON f.feature_key=t.feature_key WHERE t.feature_key=? AND t.owner_id=?").bind(key).bind(id).fetch_optional(&mut *conn).await?{
            return Ok(target)
        }
    }
    let subject = user
        .clone()
        .unwrap_or_else(|| format!("business:{business}"));
    let Some(percent)=sqlx::query_scalar::<_,i64>("SELECT CAST(rollout_percentage AS SIGNED) FROM feature_flags WHERE feature_key=? AND enabled=1")
        .bind(key).fetch_optional(&mut *conn).await? else{return Ok(false)};
    let rules=sqlx::query("SELECT CAST(r.id AS SIGNED) id,CAST(r.rollout_percentage AS SIGNED) pct,c.attribute,c.operator,c.value
        FROM feature_rules r LEFT JOIN feature_rule_conditions c ON c.rule_id=r.id WHERE r.feature_key=? AND r.enabled=1 ORDER BY r.priority,r.id")
        .bind(key).fetch_all(conn).await?;
    let mut current = None;
    let mut matched = true;
    for row in rules {
        let id = row.try_get::<i64, _>("id")?;
        if current.map(|(i, _)| i) != Some(id) {
            if let Some((prev, pct)) = current.filter(|_| matched) {
                return Ok(rollout(&format!("{key}:rule:{prev}"), &subject, pct));
            }
            current = Some((id, row.try_get::<i64, _>("pct")?));
            matched = true;
        }
        if let Some(attr) = row.try_get::<Option<&str>, _>("attribute")? {
            matched &= matches(
                match attr {
                    "business_id" => Some(business.as_str()),
                    "user_id" => user.as_deref(),
                    _ => None,
                },
                row.try_get("operator")?,
                row.try_get("value")?,
            )
        }
    }
    if let Some((prev, pct)) = current.filter(|_| matched) {
        return Ok(rollout(&format!("{key}:rule:{prev}"), &subject, pct));
    }
    Ok(rollout(key, &subject, percent))
}
