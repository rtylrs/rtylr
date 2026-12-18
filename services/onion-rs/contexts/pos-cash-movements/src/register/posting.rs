use super::{
    history::{compact, formatted},
    CashMovement,
};
use serde_json::json;
use sqlx::{MySqlConnection, Row};

fn rollout(salt: &str, b: i64, percent: i64) -> bool {
    let hash = format!("{salt}:business:{b}")
        .bytes()
        .fold(2166136261u32, |h, v| {
            (h ^ u32::from(v)).wrapping_mul(16777619)
        });
    i64::from(hash % 100) < percent
}
fn matches(b: &str, attr: &str, op: &str, value: &str) -> bool {
    let present = attr == "business_id";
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
pub async fn enabled(conn: &mut MySqlConnection, b: i64) -> sqlx::Result<bool> {
    let key = "app.pos.register";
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
                return Ok(rollout(&format!("{key}:rule:{prev}"), b, pct));
            }
            current = Some((id, row.try_get::<i64, _>("pct")?));
            matched = true;
        }
        if let Some(attr) = row.try_get::<Option<&str>, _>("attribute")? {
            matched &= matches(
                &b.to_string(),
                attr,
                row.try_get("operator")?,
                row.try_get("value")?,
            )
        }
    }
    if let Some((prev, pct)) = current.filter(|_| matched) {
        return Ok(rollout(&format!("{key}:rule:{prev}"), b, pct));
    }
    Ok(rollout(key, b, percent))
}
pub async fn publish(
    conn: &mut MySqlConnection,
    e: &CashMovement,
    name: String,
    zone: String,
) -> sqlx::Result<()> {
    let (day, description) = details(e, &zone)?;
    let payload = compact(
        json!({"location_id":e.branch_id,"location_name":name,"session_id":e.session_id,"type":e.r#type,
        "from":e.from_place,"to":e.to_place,"amount":formatted(e.amount,3)?,"currency":e.currency,"occurred_on":day.to_string(),
        "description":description,"category_id":e.category_id,"reference_number":e.reference_number,"receipt_name":e.receipt_name,
        "receipt_url":e.attachment_url,"base_amount":e.base_amount.map(|a|formatted(a,3)).transpose()?,
        "base_currency":e.base_amount.map(|_|&e.base_currency),"exchange_rate":e.exchange_rate}),
    );
    sqlx::query("INSERT INTO pos_outbox(business_id,event_type,subject_type,subject_id,payload,dedupe_key,occurred_at)
        VALUES(?,'pos_register_entry_recorded','pos_register_entry',?,?,?,UTC_TIMESTAMP())")
        .bind(e.business_id).bind(e.id).bind(payload.to_string()).bind(format!("pos_register_entry_recorded:pos_register_entry:{}",e.id)).execute(conn).await?;
    Ok(())
}
fn details(e: &CashMovement, zone: &str) -> sqlx::Result<(chrono::NaiveDate, String)> {
    let at = chrono::DateTime::parse_from_rfc3339(e.occurred_at.as_ref().unwrap_or(&e.created_at))
        .map_err(|err| sqlx::Error::Decode(err.into()))?;
    let day = at
        .with_timezone(
            &zone
                .trim()
                .parse::<chrono_tz::Tz>()
                .unwrap_or(chrono_tz::UTC),
        )
        .date_naive();
    let reason = match e.reason.as_deref().unwrap_or_default().trim() {
        "small_purchase" => "Small purchase",
        "delivery_cost" => "Delivery cost",
        "change_for_till" => "Change for till",
        "count_correction" => "Count correction",
        "other" => "",
        v => v,
    };
    let mut parts = Vec::new();
    for v in [
        reason,
        e.description.as_deref().unwrap_or_default().trim(),
        e.note.as_deref().unwrap_or_default().trim(),
    ] {
        if !v.is_empty() && !parts.contains(&v) {
            parts.push(v)
        }
    }
    Ok((day, parts.join(" · ")))
}
pub async fn expense(pool: &sqlx::MySqlPool, e: &CashMovement) -> sqlx::Result<()> {
    let (zone,location,category):(String,String,Option<String>)=sqlx::query_as("SELECT COALESCE(b.timezone,'UTC'),l.name,c.name FROM businesses b JOIN pos_locations l ON l.business_id=b.id
        LEFT JOIN finance_expense_categories c ON c.business_id=b.id AND c.id=? WHERE b.id=? AND l.id=?")
        .bind(e.category_id).bind(e.business_id).bind(e.branch_id).fetch_one(pool).await?;
    let (day, note) = details(e, &zone)?;
    let vendor = e.receipt_name.as_deref().unwrap_or_default().trim();
    let description = [
        note.as_str(),
        category.as_deref().unwrap_or_default(),
        vendor,
        &location,
    ]
    .into_iter()
    .find(|v| !v.trim().is_empty())
    .unwrap_or_default()
    .trim()
    .chars()
    .take(500)
    .collect::<String>();
    let paid = formatted(e.amount, 3)?;
    let foreign = e.base_amount.is_none() || e.base_currency != e.currency;
    let converted = foreign && e.base_amount.is_some();
    let amount = if converted {
        formatted(e.base_amount.unwrap_or_default(), 3)?
    } else {
        paid.clone()
    };
    sqlx::query("INSERT INTO finance_expenses(owner_id,business_id,category_id,description,amount,currency,expense_date,vendor,payment_method,receipt_url,is_tax_deductible,tax_amount,notes,status,reference,source_type,source_id,review_status,original_amount,original_currency,exchange_rate)
        VALUES(?,?,?,?,?,?,?,NULLIF(?,''),'cash',?,FALSE,0,NULL,?,NULLIF(?,''),'pos_register_entry',?,'pending',?,?,?)
        ON DUPLICATE KEY UPDATE receipt_url=COALESCE(NULLIF(receipt_url,''),?)")
        .bind(e.business_id).bind(e.business_id).bind(category.and(e.category_id)).bind(description).bind(amount)
        .bind(if converted{&e.base_currency}else{&e.currency}).bind(day).bind(vendor).bind(&e.attachment_url)
        .bind(if e.base_amount.is_some(){"approved"}else{"pending"}).bind(e.reference_number.as_deref().unwrap_or_default().trim()).bind(e.id)
        .bind(foreign.then_some(paid)).bind(foreign.then_some(&e.currency)).bind(e.exchange_rate.as_deref().filter(|_|converted)).bind(&e.attachment_url).execute(pool).await?;
    Ok(())
}
