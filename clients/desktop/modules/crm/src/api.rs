//! Boundary helpers for CRM responses: compat endpoints that return loose JSON
//! (parsed here, never in views) and the business currency for money.

use gpui_kit::{App, AppContext as _, Global};
use rtylr_api::ApiError;
use serde_json::Value;

/// A list from an enveloped or bare JSON response (port of `unwrapList`).
/// An empty list may be omitted or `null`; an envelope holding some other
/// array is a key mismatch and fails instead of reading as empty.
pub fn unwrap_list(res: &Value, keys: &[&str]) -> Result<Vec<Value>, ApiError> {
    if let Value::Array(items) = res {
        return Ok(items.clone());
    }
    if let Value::Object(map) = res {
        for key in keys {
            match map.get(*key) {
                Some(Value::Array(items)) => return Ok(items.clone()),
                Some(Value::Null) => return Ok(vec![]),
                _ => {}
            }
        }
        let has_candidate = keys.iter().any(|k| map.contains_key(*k));
        let has_other_list = map.values().any(Value::is_array);
        if !has_candidate && !has_other_list {
            return Ok(vec![]);
        }
    }
    Err(ApiError::Decode(format!(
        "expected a list under {}",
        keys.join(" or ")
    )))
}

/// Reads a field under its snake_case or camelCase name.
pub fn field<'a>(v: &'a Value, snake: &str) -> Option<&'a Value> {
    v.get(snake)
        .or_else(|| v.get(camel(snake).as_str()))
        .filter(|x| !x.is_null())
}

fn camel(snake: &str) -> String {
    let mut out = String::with_capacity(snake.len());
    let mut upper = false;
    for c in snake.chars() {
        if c == '_' {
            upper = true;
        } else if upper {
            out.extend(c.to_uppercase());
            upper = false;
        } else {
            out.push(c);
        }
    }
    out
}

pub fn str_of(v: &Value, key: &str) -> String {
    match field(v, key) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Bool(b)) => b.to_string(),
        _ => String::new(),
    }
}

/// A number that may travel as a JSON number or a decimal string.
pub fn num_of(v: &Value, key: &str) -> f64 {
    match field(v, key) {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(0.0),
        Some(Value::String(s)) => s
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|f| f.is_finite())
            .unwrap_or(0.0),
        _ => 0.0,
    }
}

pub fn int_of(v: &Value, key: &str) -> i64 {
    num_of(v, key) as i64
}

pub fn bool_of(v: &Value, key: &str) -> bool {
    match field(v, key) {
        Some(Value::Bool(b)) => *b,
        Some(Value::String(s)) => s == "true",
        _ => false,
    }
}

/// A decimal string as major units; unparsable reads as 0 (`toFiniteNumber`).
pub fn amount(value: &str) -> f64 {
    value
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|f| f.is_finite())
        .unwrap_or(0.0)
}

struct Currency {
    code: Option<String>,
    requested: bool,
}

impl Global for Currency {}

/// The business currency, `USD` until it loads (the web's `useBusinessCurrency`).
/// The first call fetches it once and redraws when it arrives.
pub fn currency(cx: &mut App) -> String {
    if !cx.has_global::<Currency>() {
        cx.set_global(Currency {
            code: None,
            requested: false,
        });
    }
    let state = cx.global::<Currency>();
    if let Some(code) = state.code.clone().filter(|c| !c.is_empty()) {
        return code;
    }
    if !state.requested {
        cx.global_mut::<Currency>().requested = true;
        let business = rtylr_ui::state::user(cx)
            .map(|u| u.business_id.0)
            .unwrap_or(0);
        if business > 0 {
            let client = rtylr_ui::state::client(cx);
            let task = cx.background_spawn(async move {
                rtylr_api::contracts::hub::business::v1::BusinessServiceClient(&client)
                    .get_business(business)
                    .map(|r| r.business.currency)
            });
            cx.spawn(async move |cx| {
                let result = task.await;
                let _ = cx.update(|cx| {
                    match result {
                        Ok(code) => cx.global_mut::<Currency>().code = Some(code),
                        Err(e) => log::warn!("business currency unavailable: {e}"),
                    }
                    cx.refresh_windows();
                });
            })
            .detach();
        }
    }
    "USD".into()
}

pub fn money(amount: f64, cx: &mut App) -> String {
    let code = currency(cx);
    rtylr_core::format::money(amount, &code)
}

#[cfg(test)]
mod tests {
    use super::{num_of, str_of, unwrap_list};
    use serde_json::json;

    #[test]
    fn lists_accept_bare_enveloped_and_empty_encodings() {
        assert_eq!(unwrap_list(&json!([1, 2]), &["items"]).unwrap().len(), 2);
        assert_eq!(
            unwrap_list(&json!({"items": [1]}), &["items"])
                .unwrap()
                .len(),
            1
        );
        assert!(unwrap_list(&json!({"total": "0"}), &["items"])
            .unwrap()
            .is_empty());
        assert!(unwrap_list(&json!({"items": null}), &["items"])
            .unwrap()
            .is_empty());
        assert!(unwrap_list(&json!({"other": [1]}), &["items"]).is_err());
        assert!(unwrap_list(&json!("x"), &["items"]).is_err());
    }

    #[test]
    fn fields_read_both_casings_and_string_numbers() {
        let v = json!({"total_spent": "12.5", "firstName": "Ada"});
        assert_eq!(num_of(&v, "total_spent"), 12.5);
        assert_eq!(str_of(&v, "first_name"), "Ada");
    }
}
