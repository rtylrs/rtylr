use super::decode_features;
use crate::domain::{
    default_features, default_register_types, normalize_profile, normalize_theme, Author,
    FlagLimits, StoredFlagLimits, DEFAULT_RECEIPT_FOOTER,
};
use onion_platform::pos_history::{self, new_key, Line};
use serde_json::{json, Value};
use sqlx::{types::Json, MySqlConnection, Row};

const ACTION: &str = "device.settings_changed";

/// Every setting by name, as the business sees it: a missing value reads as its
/// default, so storing the default changes nothing.
type Snapshot = Vec<(&'static str, Value)>;

/// Locks the business's settings row. Creating it first means two first saves
/// wait for each other instead of deadlocking on a row that is not there yet.
pub(super) async fn lock(conn: &mut MySqlConnection, business: i64) -> sqlx::Result<Snapshot> {
    sqlx::query(
        "INSERT INTO pos_business_settings (business_id, features) VALUES (?, ?)
         ON DUPLICATE KEY UPDATE business_id = pos_business_settings.business_id",
    )
    .bind(business)
    .bind(Json(default_features("retail")))
    .execute(&mut *conn)
    .await?;
    snapshot(conn, business).await
}

async fn snapshot(conn: &mut MySqlConnection, business: i64) -> sqlx::Result<Snapshot> {
    let row = sqlx::query(
        "SELECT business_profile, theme, CAST(features AS CHAR) AS features, receipt_footer,
                register_types, tab_term_days, register_reviewers, register_flag_limits,
                (SELECT COALESCE(NULLIF(UPPER(TRIM(currency)), ''), 'USD')
                 FROM businesses WHERE id = ?) AS currency
         FROM pos_business_settings WHERE business_id = ? FOR UPDATE",
    )
    .bind(business)
    .bind(business)
    .fetch_one(conn)
    .await?;
    let profile = normalize_profile(&row.try_get::<String, _>("business_profile")?);
    let features = decode_features(row.try_get("features")?, &profile);
    let footer = row
        .try_get::<Option<String>, _>("receipt_footer")?
        .filter(|text| !text.trim().is_empty())
        .unwrap_or_else(|| DEFAULT_RECEIPT_FOOTER.into());
    let mut types = row
        .try_get::<Option<Json<Vec<String>>>, _>("register_types")?
        .map_or_else(default_register_types, |Json(ids)| ids);
    types.sort();
    let days: Option<u16> = row.try_get("tab_term_days")?;
    let mut reviewers = row
        .try_get::<Option<Json<Vec<i64>>>, _>("register_reviewers")?
        .map_or_else(Vec::new, |Json(ids)| ids);
    reviewers.sort_unstable();
    let base = row
        .try_get::<Option<String>, _>("currency")?
        .unwrap_or_else(|| "USD".into());
    let limits = row
        .try_get::<Option<Json<StoredFlagLimits>>, _>("register_flag_limits")?
        .map(|Json(limits)| limits);
    let limits = FlagLimits::from_stored(limits, &base).stored(&base);
    Ok(vec![
        ("business_profile", json!(profile)),
        (
            "theme",
            json!(normalize_theme(&row.try_get::<String, _>("theme")?)),
        ),
        ("receipt_footer", json!(footer)),
        ("tables", json!(features.tables)),
        ("kitchen_display", json!(features.kitchen_display)),
        ("modifiers", json!(features.modifiers)),
        ("combos", json!(features.combos)),
        ("tips", json!(features.tips)),
        ("gift_cards", json!(features.gift_cards)),
        ("customers", json!(features.customers)),
        ("inventory", json!(features.inventory)),
        ("cash_drawer", json!(features.cash_drawer)),
        ("register_types", json!(types)),
        ("tab_term_days", json!(days.unwrap_or(30))),
        ("register_reviewers", json!(reviewers)),
        ("register_flag_limits", json!(limits)),
    ])
}

/// Names the settings that differ from `before`, never their values: the till
/// reads this line, and some settings are kept from it.
pub(super) async fn record(
    conn: &mut MySqlConnection,
    business: i64,
    author: Author,
    before: Snapshot,
) -> sqlx::Result<()> {
    let after = snapshot(conn, business).await?;
    let changed: Vec<_> = before
        .iter()
        .zip(&after)
        .filter(|(old, new)| old != new)
        .map(|((name, _), _)| *name)
        .collect();
    if changed.is_empty() {
        return Ok(());
    }
    let line = Line {
        business,
        terminal: author.terminal,
        who: author.who,
        action: ACTION,
        entity_type: "pos_settings",
        state: json!({"settings": changed}),
        key: new_key(ACTION),
        ..Default::default()
    };
    pos_history::write(conn, &line).await
}
