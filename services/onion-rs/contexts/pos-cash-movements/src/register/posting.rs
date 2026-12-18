use super::{
    history::{compact, formatted},
    CashMovement,
};
use serde_json::json;
use sqlx::MySqlConnection;

pub async fn enabled(conn: &mut MySqlConnection, b: i64) -> sqlx::Result<bool> {
    onion_platform::feature_flags::register_enabled(conn, b, 0).await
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
