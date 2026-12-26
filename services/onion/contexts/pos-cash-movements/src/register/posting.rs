use super::{history::formatted, CashMovement};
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
    let mut payload = json!({
        "location_id": e.branch_id,
        "location_name": name,
        "session_id": e.session_id,
        "type": e.r#type,
        "from": e.from_place.as_deref().unwrap_or_default(),
        "to": e.to_place.as_deref().unwrap_or_default(),
        "amount": formatted(e.amount, 3)?,
        "currency": e.currency,
        "occurred_on": day.to_string(),
        "description": description,
    });
    let object = payload.as_object_mut().expect("fact object");
    if let Some(category_id) = e.category_id.filter(|value| *value != 0) {
        object.insert("category_id".into(), json!(category_id));
    }
    if let Some(supplier_id) = e.supplier_id {
        object.insert("supplier_id".into(), json!(supplier_id));
    }
    for (key, value) in [
        (
            "reference_number",
            e.reference_number.as_deref().map(str::trim),
        ),
        ("receipt_name", e.receipt_name.as_deref().map(str::trim)),
        ("receipt_url", e.attachment_url.as_deref().map(str::trim)),
    ] {
        if let Some(value) = value.filter(|value| !value.is_empty()) {
            object.insert(key.into(), json!(value));
        }
    }
    if let Some(base_amount) = e.base_amount {
        object.insert("base_amount".into(), json!(formatted(base_amount, 3)?));
        if !e.base_currency.is_empty() {
            object.insert("base_currency".into(), json!(e.base_currency));
        }
        if let Some(exchange_rate) = e.exchange_rate.as_deref().filter(|value| !value.is_empty()) {
            object.insert("exchange_rate".into(), json!(exchange_rate));
        }
    }
    sqlx::query("INSERT INTO pos_outbox(business_id,event_type,subject_type,subject_id,payload,dedupe_key,occurred_at)
        VALUES(?,'pos_register_entry_recorded','pos_register_entry',?,?,?,UTC_TIMESTAMP())")
        .bind(e.business_id).bind(e.id).bind(payload.to_string()).bind(format!("pos_register_entry_recorded:pos_register_entry:{}",e.id)).execute(conn).await?;
    Ok(())
}
/// Tells Finance an entry was undone. The fact names the entry and not the
/// places: Finance mirrors what it posted for that entry, and a worker of an
/// older release holds the fact back instead of posting accounts of its own.
pub async fn undone(
    conn: &mut MySqlConnection,
    void: &CashMovement,
    entry: &CashMovement,
    name: &str,
    zone: &str,
) -> sqlx::Result<()> {
    let (day, description) = details(void, zone)?;
    let payload = json!({
        "location_id": void.branch_id,
        "location_name": name,
        "session_id": void.session_id,
        "type": void.r#type,
        "voids_id": entry.id,
        "amount": formatted(void.amount, 3)?,
        "currency": void.currency,
        "occurred_on": day.to_string(),
        "description": description,
    });
    sqlx::query(
        "INSERT INTO pos_outbox(business_id,event_type,subject_type,subject_id,payload,dedupe_key,occurred_at)
         VALUES(?,'pos_register_entry_recorded','pos_register_entry',?,?,?,UTC_TIMESTAMP())",
    )
    .bind(void.business_id)
    .bind(void.id)
    .bind(payload.to_string())
    .bind(format!("pos_register_entry_recorded:pos_register_entry:{}", void.id))
    .execute(conn)
    .await?;
    Ok(())
}
/// The entry's day in the business's time zone, and the text that says what it was for.
pub(super) fn details(e: &CashMovement, zone: &str) -> sqlx::Result<(chrono::NaiveDate, String)> {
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
        "entered_by_mistake" => "Entered by mistake",
        "duplicate_entry" => "Duplicate entry",
        "wrong_amount" => "Wrong amount",
        "wrong_item" => "Wrong item",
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
pub async fn expense(conn: &mut MySqlConnection, e: &CashMovement) -> sqlx::Result<()> {
    let (zone,location,category):(String,String,Option<String>)=sqlx::query_as("SELECT COALESCE(b.timezone,'UTC'),l.name,c.name FROM businesses b JOIN pos_locations l ON l.business_id=b.id
        LEFT JOIN finance_expense_categories c ON c.business_id=b.id AND c.id=? WHERE b.id=? AND l.id=?")
        .bind(e.category_id).bind(e.business_id).bind(e.branch_id).fetch_one(&mut *conn).await?;
    let (day, note) = details(e, &zone)?;
    let vendor = [e.receipt_name.as_deref(), e.supplier_name.as_deref()]
        .into_iter()
        .flatten()
        .map(str::trim)
        .find(|v| !v.is_empty())
        .unwrap_or_default();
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
    sqlx::query("INSERT INTO finance_expenses(owner_id,business_id,category_id,description,amount,currency,expense_date,vendor,payment_method,receipt_url,is_tax_deductible,tax_amount,notes,status,reference,source_type,source_id,review_status,original_amount,original_currency,exchange_rate,supplier_id)
        VALUES(?,?,?,?,?,?,?,NULLIF(?,''),'cash',?,FALSE,0,NULL,?,NULLIF(?,''),'pos_register_entry',?,'pending',?,?,?,?)
        ON DUPLICATE KEY UPDATE receipt_url=COALESCE(NULLIF(receipt_url,''),?)")
        .bind(e.business_id).bind(e.business_id).bind(category.and(e.category_id)).bind(description).bind(amount)
        .bind(if converted{&e.base_currency}else{&e.currency}).bind(day).bind(vendor).bind(&e.attachment_url)
        .bind(if e.base_amount.is_some(){"approved"}else{"pending"}).bind(e.reference_number.as_deref().unwrap_or_default().trim()).bind(e.id)
        .bind(foreign.then_some(paid)).bind(foreign.then_some(&e.currency)).bind(e.exchange_rate.as_deref().filter(|_|converted)).bind(e.supplier_id).bind(&e.attachment_url).execute(conn).await?;
    Ok(())
}
