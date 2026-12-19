use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use chrono::{DateTime, NaiveDateTime};
#[derive(serde::Deserialize, serde::Serialize)]
struct Cursor {
    created_at: String,
    id: i64,
}
pub fn encode(at: NaiveDateTime, id: i64) -> String {
    let created_at = at.format("%Y-%m-%dT%H:%M:%S").to_string();
    let nanos = at.and_utc().timestamp_subsec_nanos();
    let created_at = if nanos == 0 {
        format!("{created_at}Z")
    } else {
        format!(
            "{created_at}.{}Z",
            format!("{nanos:09}").trim_end_matches('0')
        )
    };
    URL_SAFE_NO_PAD.encode(
        serde_json::to_vec(&Cursor { created_at, id }).expect("cursor fields are serializable"),
    )
}
pub fn decode(raw: &str) -> Result<Option<(NaiveDateTime, i64)>, &'static str> {
    if raw.is_empty() {
        return Ok(None);
    }
    let bytes = URL_SAFE_NO_PAD.decode(raw).map_err(|_| "Invalid cursor")?;
    let c: Cursor = serde_json::from_slice(&bytes).map_err(|_| "Invalid cursor")?;
    if c.id <= 0 {
        return Err("Invalid cursor");
    }
    Ok(Some((
        DateTime::parse_from_rfc3339(&c.created_at)
            .map_err(|_| "Invalid cursor")?
            .naive_utc(),
        c.id,
    )))
}
