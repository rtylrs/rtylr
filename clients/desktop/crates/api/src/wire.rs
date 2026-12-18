//! Wire-format helpers shared by the generated contracts.

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;

/// A contract `int64`. OneKit encodes these as JSON strings; older handlers
/// still emit numbers, so both decode.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Int64(pub i64);

impl Int64 {
    pub fn get(self) -> i64 {
        self.0
    }
}

impl From<i64> for Int64 {
    fn from(v: i64) -> Self {
        Self(v)
    }
}

impl From<Int64> for i64 {
    fn from(v: Int64) -> Self {
        v.0
    }
}

impl fmt::Display for Int64 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl std::str::FromStr for Int64 {
    type Err = std::num::ParseIntError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        s.trim().parse().map(Self)
    }
}

impl Serialize for Int64 {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.0.to_string())
    }
}

impl<'de> Deserialize<'de> for Int64 {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl serde::de::Visitor<'_> for V {
            type Value = Int64;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("an int64 as a string or number")
            }
            fn visit_i64<E>(self, v: i64) -> Result<Int64, E> {
                Ok(Int64(v))
            }
            fn visit_u64<E: serde::de::Error>(self, v: u64) -> Result<Int64, E> {
                i64::try_from(v).map(Int64).map_err(E::custom)
            }
            fn visit_f64<E: serde::de::Error>(self, v: f64) -> Result<Int64, E> {
                if v.fract() == 0.0 && v.abs() < 9.0e15 {
                    Ok(Int64(v as i64))
                } else {
                    Err(E::custom("non-integer int64"))
                }
            }
            fn visit_str<E: serde::de::Error>(self, v: &str) -> Result<Int64, E> {
                if v.is_empty() {
                    return Ok(Int64(0));
                }
                v.parse().map(Int64).map_err(E::custom)
            }
            fn visit_unit<E>(self) -> Result<Int64, E> {
                Ok(Int64(0))
            }
        }
        d.deserialize_any(V)
    }
}

/// Generated query structs flatten into `(name, value)` pairs.
pub trait ToQuery {
    fn to_query(&self) -> Vec<(&'static str, String)>;
}

/// Percent-encodes one path segment.
pub fn encode_path(v: &dyn fmt::Display) -> String {
    let raw = v.to_string();
    let mut out = String::with_capacity(raw.len());
    for b in raw.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Claims the client reads from an access token without verifying it; the
/// server remains the authority.
pub fn token_business_id(token: &str) -> Option<i64> {
    use base64::Engine as _;
    let payload = token.split('.').nth(1)?;
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(payload.trim_end_matches('='))
        .ok()?;
    let value: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    let id = match value.get("business_id")? {
        serde_json::Value::Number(n) => n.as_i64()?,
        serde_json::Value::String(s) => s.parse().ok()?,
        _ => return None,
    };
    (id > 0).then_some(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn int64_accepts_string_number_and_empty() {
        let v: Vec<Int64> = serde_json::from_str(r#"["42", 7, ""]"#).unwrap();
        assert_eq!(v, vec![Int64(42), Int64(7), Int64(0)]);
        assert_eq!(serde_json::to_string(&Int64(9)).unwrap(), r#""9""#);
    }

    #[test]
    fn path_segments_are_escaped() {
        assert_eq!(encode_path(&"a b/c"), "a%20b%2Fc");
    }
}
