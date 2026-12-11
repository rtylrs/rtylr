//! Lenient readers for compatibility responses, which arrive as untyped JSON.
//! The backend encodes int64 as strings and older rows may omit fields, so
//! every reader accepts both shapes and falls back to an empty value.

use serde_json::Value;

pub fn get<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    v.get(key).filter(|v| !v.is_null())
}

pub fn str(v: &Value, key: &str) -> String {
    match get(v, key) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Bool(b)) => b.to_string(),
        _ => String::new(),
    }
}

pub fn i64(v: &Value, key: &str) -> i64 {
    match get(v, key) {
        Some(Value::Number(n)) => n
            .as_i64()
            .or_else(|| n.as_f64().map(|f| f as i64))
            .unwrap_or(0),
        Some(Value::String(s)) => s.trim().parse().unwrap_or(0),
        _ => 0,
    }
}

pub fn f64(v: &Value, key: &str) -> f64 {
    match get(v, key) {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(0.0),
        Some(Value::String(s)) => s.trim().parse().unwrap_or(0.0),
        _ => 0.0,
    }
}

pub fn opt_f64(v: &Value, key: &str) -> Option<f64> {
    match get(v, key) {
        Some(Value::Number(n)) => n.as_f64(),
        Some(Value::String(s)) => s.trim().parse().ok(),
        _ => None,
    }
}

/// `true`/`"true"` → `Some(true)`, `false`/`"false"` → `Some(false)`.
pub fn bool_like(v: &Value, key: &str) -> Option<bool> {
    match get(v, key) {
        Some(Value::Bool(b)) => Some(*b),
        Some(Value::String(s)) if s == "true" => Some(true),
        Some(Value::String(s)) if s == "false" => Some(false),
        _ => None,
    }
}

pub fn bool(v: &Value, key: &str) -> bool {
    bool_like(v, key).unwrap_or(false)
}

pub fn array<'a>(v: &'a Value, key: &str) -> &'a [Value] {
    match get(v, key) {
        Some(Value::Array(a)) => a,
        _ => &[],
    }
}

pub fn strings(v: &Value, key: &str) -> Vec<String> {
    array(v, key)
        .iter()
        .filter_map(|x| x.as_str().map(str::to_string))
        .collect()
}

/// The list under the first present key, or the value itself when it is an
/// array; compat endpoints are inconsistent about wrapping.
pub fn list<'a>(v: &'a Value, keys: &[&str]) -> &'a [Value] {
    if let Value::Array(a) = v {
        return a;
    }
    for k in keys {
        if let Some(Value::Array(a)) = get(v, k) {
            return a;
        }
    }
    &[]
}

/// Zero-time placeholders (`0001-01-01…`) mean "unset".
pub fn date(v: &Value, key: &str) -> String {
    let s = str(v, key);
    if s.starts_with("0001-01-01") {
        String::new()
    } else {
        s
    }
}

#[cfg(test)]
mod tests {
    use super::{bool_like, date, i64, list, str};
    use serde_json::json;

    #[test]
    fn reads_int64_strings_and_numbers() {
        let v = json!({"a": "42", "b": 7, "c": null, "d": "x"});
        assert_eq!(i64(&v, "a"), 42);
        assert_eq!(i64(&v, "b"), 7);
        assert_eq!(i64(&v, "c"), 0);
        assert_eq!(i64(&v, "d"), 0);
        assert_eq!(str(&v, "b"), "7");
    }

    #[test]
    fn bool_strings_and_unset_dates() {
        let v = json!({"t": "true", "f": false, "z": "0001-01-01T00:00:00Z"});
        assert_eq!(bool_like(&v, "t"), Some(true));
        assert_eq!(bool_like(&v, "f"), Some(false));
        assert_eq!(bool_like(&v, "missing"), None);
        assert_eq!(date(&v, "z"), "");
    }

    #[test]
    fn list_unwraps_known_keys() {
        assert_eq!(list(&json!([1, 2]), &["items"]).len(), 2);
        assert_eq!(list(&json!({"rows": [1]}), &["items", "rows"]).len(), 1);
        assert!(list(&json!({"x": 1}), &["items"]).is_empty());
    }
}
