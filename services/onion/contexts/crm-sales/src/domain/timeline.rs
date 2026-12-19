use super::SalesError;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use chrono::{DateTime, NaiveDateTime};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
pub struct Cursor {
    pub s: String,
    #[serde(default)]
    pub v: String,
    pub id: i64,
}
impl Cursor {
    pub fn decode(raw: &str, sort: &str) -> Result<Option<Self>, SalesError> {
        if raw.is_empty() {
            return Ok(None);
        }
        let invalid = || SalesError::Invalid("Invalid cursor".into());
        let bytes = URL_SAFE_NO_PAD.decode(raw).map_err(|_| invalid())?;
        let cursor: Self = serde_json::from_slice(&bytes).map_err(|_| invalid())?;
        if cursor.s != sort || cursor.id <= 0 {
            return Err(invalid());
        }
        Ok(Some(cursor))
    }
    pub fn at(&self) -> Result<NaiveDateTime, SalesError> {
        DateTime::parse_from_rfc3339(&self.v)
            .map(|v| v.naive_utc())
            .map_err(|_| SalesError::Invalid("Invalid cursor".into()))
    }
    pub fn encode(sort: &str, value: String, id: i64) -> String {
        let mut bytes = onion_platform::json::encode_go_json(&Self {
            s: sort.into(),
            v: value,
            id,
        })
        .unwrap_or_default();
        if bytes.last() == Some(&b'\n') {
            bytes.pop();
        }
        URL_SAFE_NO_PAD.encode(bytes)
    }
}
#[derive(Default, Deserialize)]
#[serde(default)]
pub struct StageChange {
    pub from: Option<String>,
    pub to: Option<String>,
    pub reason: Option<String>,
}
impl StageChange {
    pub fn parse(raw: String) -> Self {
        if raw.trim().is_empty() {
            return Self::default();
        }
        let parsed: Self = serde_json::from_str::<Option<Self>>(&raw)
            .map(Option::unwrap_or_default)
            .unwrap_or_else(|_| Self {
                reason: Some(raw),
                ..Default::default()
            });
        let nonempty = |s: &String| !s.is_empty();
        Self {
            from: parsed.from.filter(nonempty),
            to: parsed.to.filter(nonempty),
            reason: parsed.reason.filter(nonempty),
        }
    }
}
