//! The History line of an entry that a till gave up after the server refused it. It moves no stock
//! and tells Finance nothing.

use super::uses::quantity;
use chrono::{DateTime, SecondsFormat, Utc};
use serde_json::{json, Map, Value};
use sqlx::{MySqlConnection, MySqlPool};

pub const DISCARDED: &str = "stock.entry_discarded";

/// What the History columns hold.
const REASON: usize = 255;
const NOTE: usize = 1000;
const REFUSAL: usize = 255;
const NAME: usize = 120;

pub struct Discard {
    pub location: i64,
    pub client_key: String,
    pub kind: &'static str,
    pub product: i64,
    pub quantity: f64,
    pub reason: String,
    pub note: String,
    pub occurred_at: Option<DateTime<Utc>>,
    pub discarded_at: DateTime<Utc>,
    /// Who pressed Discard, or the till's account when that is not proven.
    pub employee: i64,
    pub roster: Option<i64>,
    /// The account the till is signed in with.
    pub recorded_by: i64,
    /// Whose PIN sign-in the till sent, when it could not be proven to be them.
    pub claimed_by: Option<i64>,
    /// Who made the entry, by the PIN sign-in kept with it.
    pub made_by: Option<i64>,
    /// The name the till kept, for an entry whose sign-in names nobody.
    pub made_by_name: String,
    /// What the till last showed as the reason.
    pub refusal: String,
}

/// Text a till sent, on one line and no longer than its place. Never refused: a till gives up a
/// discard that is.
fn plain(text: &str, most: usize) -> String {
    let steers = |c: char| matches!(c, '\u{061C}' | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}');
    let spaced = text
        .chars()
        .filter(|c| !steers(*c))
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>();
    spaced
        .trim()
        .chars()
        .take(most)
        .collect::<String>()
        .trim_end()
        .into()
}

/// Somebody's name at this location, or at another one of the business.
async fn person(
    conn: &mut MySqlConnection,
    b: i64,
    location: i64,
    user: Option<i64>,
) -> sqlx::Result<Option<String>> {
    let Some(user) = user else { return Ok(None) };
    sqlx::query_scalar(
        "SELECT name FROM pos_users WHERE business_id=? AND user_id=? AND COALESCE(name,'')<>''
         ORDER BY location_id=? DESC,is_active DESC,id DESC LIMIT 1",
    )
    .bind(b)
    .bind(user)
    .bind(location)
    .fetch_optional(conn)
    .await
}

/// The entry with this key, when the server holds it after all: its answer was lost, the stock has
/// moved, and typing it again counts it twice. An entry with other details is not this one.
async fn held(conn: &mut MySqlConnection, b: i64, input: &Discard) -> sqlx::Result<Option<i64>> {
    sqlx::query_scalar(
        "SELECT id FROM pos_stock_uses WHERE business_id=? AND client_key=? AND location_id=? AND product_id=?
         AND CAST(use_kind AS CHAR)=? FOR SHARE NOWAIT",
    )
    .bind(b)
    .bind(&input.client_key)
    .bind(input.location)
    .bind(input.product)
    .bind(input.kind)
    .fetch_optional(conn)
    .await
}

/// Writes the line once per client key. True when this call wrote it, None when the business has no
/// such location.
pub async fn discard(pool: &MySqlPool, b: i64, input: &Discard) -> sqlx::Result<Option<bool>> {
    let mut conn = pool.acquire().await?;
    let place =
        sqlx::query_scalar::<_, i64>("SELECT id FROM pos_locations WHERE business_id=? AND id=?")
            .bind(b)
            .bind(input.location)
            .fetch_optional(&mut *conn)
            .await?;
    if place.is_none() {
        return Ok(None);
    }
    let held = held(&mut conn, b, input).await?;
    // The entry may have been refused because there is no such product.
    let (name, unit) = sqlx::query_as::<_, (String, String)>(
        "SELECT COALESCE(name,''),COALESCE(unit,'') FROM erp_products WHERE business_id=? AND id=?",
    )
    .bind(b)
    .bind(input.product)
    .fetch_optional(&mut *conn)
    .await?
    .unwrap_or_default();
    let claimed_by = person(&mut conn, b, input.location, input.claimed_by).await?;
    let made_by = person(&mut conn, b, input.location, input.made_by).await?;
    let told = plain(&input.made_by_name, NAME);
    let time = |at: DateTime<Utc>| at.to_rfc3339_opts(SecondsFormat::Secs, true);

    let mut state = Map::new();
    let mut say = |field: &str, value: Option<Value>| {
        if let Some(value) = value {
            state.insert(field.into(), value);
        }
    };
    let text = |value: String| (!value.is_empty()).then(|| json!(value));
    say("name", text(name));
    say("quantity", Some(json!(quantity(input.quantity, &unit))));
    say("use_kind", Some(json!(input.kind)));
    say("actor_state", input.claimed_by.map(|_| json!("unproven")));
    say("claimed_by", claimed_by.map(|name| json!(name)));
    if made_by.is_none() && !told.is_empty() {
        say("made_by_state", Some(json!("told")));
    }
    say("made_by", made_by.or(Some(told)).and_then(text));
    say("entry_made_at", input.occurred_at.map(|at| json!(time(at))));
    say("discarded_at", Some(json!(time(input.discarded_at))));
    say("refusal", text(plain(&input.refusal, REFUSAL)));
    say("entry_state", held.map(|_| json!("recorded")));
    say("stock_use_id", held.map(|id| json!(id)));

    // The unique key decides the one line in one statement, also for two sends at the same moment.
    // IGNORE would also cut what does not fit without a word, so nothing longer than its column
    // gets here.
    let written = sqlx::query(
        "INSERT IGNORE INTO pos_audit_log(business_id,branch_id,employee_id,pos_user_id,recorded_by_user_id,action,
         entity_type,details,reason,note,after_state,history_key)
         VALUES(?,?,?,?,?,?,'stock_use','{}',?,?,?,?)",
    )
    .bind(b)
    .bind(input.location)
    .bind(input.employee)
    .bind(input.roster)
    .bind(input.recorded_by)
    .bind(DISCARDED)
    .bind(plain(&input.reason, REASON))
    .bind(plain(&input.note, NOTE))
    .bind(Value::Object(state).to_string())
    .bind(format!("{DISCARDED}:{}", input.client_key))
    .execute(&mut *conn)
    .await?;
    Ok(Some(written.rows_affected() > 0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_from_a_till_is_cut_by_characters_and_cannot_turn_the_line_around() {
        assert_eq!(plain("  لم تُقبل  ", 4), "لم ت");
        assert_eq!(plain("one\ntwo\u{202E}three\u{2066}", 50), "one twothree");
        assert_eq!(plain(&"é".repeat(300), REFUSAL).chars().count(), REFUSAL);
        assert_eq!(plain("\u{200F}\n", 10), "");
    }
}
