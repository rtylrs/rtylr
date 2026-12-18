use crate::{domain::escape, signing::transform_key};
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Serialize)]
struct Variant {
    width: i64,
    url: String,
}

#[derive(Serialize)]
pub struct Responsive {
    id: String,
    widths: Vec<i64>,
    srcset: String,
    variants: Vec<Variant>,
}

fn widths(query: &str) -> Vec<i64> {
    let number = |key, default| {
        let value = onion_platform::http::first_query_value(Some(query), key).unwrap_or_default();
        if value.trim().is_empty() {
            default
        } else {
            value.parse::<i64>().unwrap_or_default()
        }
    };
    let min = number("min", 320).clamp(16, 8192);
    let max = number("max", 1600).clamp(min, 8192);
    let count = number("count", 5).clamp(1, 12);
    if count == 1 {
        return vec![max];
    }
    let step = (max - min) as f64 / (count - 1) as f64;
    let mut values: Vec<_> = (0..count)
        .map(|i| (min as f64 + step * i as f64 + 0.5) as i64)
        .collect();
    values.dedup();
    values
}

pub fn build(base: &str, id: &str, source: &str, query: &str) -> Responsive {
    let widths = widths(query);
    let mut params: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (k, v) in url::form_urlencoded::parse(query.as_bytes()) {
        if transform_key(&k) && !v.trim().is_empty() {
            params
                .entry(k.into_owned())
                .or_default()
                .push(v.into_owned());
        }
    }
    if !["format", "f", "auto"]
        .iter()
        .any(|k| params.contains_key(*k))
    {
        params.insert("format".into(), vec!["auto".into()]);
    }
    let prefix = if source.is_empty() {
        format!("{base}/images/{id}")
    } else {
        params.insert("url".into(), vec![source.into()]);
        format!("{base}/upload")
    };
    let mut variants = Vec::new();
    let mut srcset = Vec::new();
    for &width in &widths {
        params.insert("width".into(), vec![width.to_string()]);
        let encoded = params
            .iter()
            .flat_map(|(k, values)| {
                values
                    .iter()
                    .map(move |v| format!("{}={}", escape(k), escape(v)))
            })
            .collect::<Vec<_>>()
            .join("&");
        let url = format!("{prefix}?{encoded}");
        srcset.push(format!("{url} {width}w"));
        variants.push(Variant { width, url });
    }
    Responsive {
        id: id.into(),
        widths,
        srcset: srcset.join(", "),
        variants,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn deduplicates_rounded_widths_and_drops_credentials() {
        let result = build(
            "https://cdn.test",
            "a",
            "",
            "min=16&max=18&count=12&sig=private&width=99&quality=80",
        );
        assert_eq!(result.widths, [16, 17, 18]);
        assert_eq!(
            result.variants[0].url,
            "https://cdn.test/images/a?format=auto&quality=80&width=16"
        );
        assert_eq!(widths("min=200&max=800&count=1"), [800]);
    }
}
