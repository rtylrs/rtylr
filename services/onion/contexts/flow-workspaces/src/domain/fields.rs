use std::collections::HashSet;
pub use voxie_contracts::contracts::flow::field::v2::types::{Field, FieldOption};
#[derive(Debug)]
pub enum Error {
    Denied,
    Missing,
    Invalid(String),
    Conflict(&'static str),
    Storage,
}
impl From<sqlx::Error> for Error {
    fn from(e: sqlx::Error) -> Self {
        if e.as_database_error()
            .is_some_and(|e| e.is_unique_violation())
        {
            Self::Conflict("A field with that name already exists in this project")
        } else {
            Self::Storage
        }
    }
}
pub const PERSON: &str = "must be people who can see this project";
pub fn normalize(f: &mut Field, existing: &[FieldOption]) -> Result<Vec<String>, Error> {
    let invalid = |msg: &str| Error::Invalid(msg.to_owned());
    f.name = f.name.trim().into();
    if f.name.is_empty() {
        return Err(invalid("Field name is required"));
    }
    if f.name.chars().count() > 64 {
        return Err(invalid("Field name can be at most 64 characters"));
    }
    match f.r#type.as_str() {
        "select" | "multi_select" => {
            if f.options.is_empty() {
                return Err(invalid("A select field needs at least one option"));
            }
        }
        "text" | "number" | "date" | "person" | "url" | "checkbox" => {
            if !f.options.is_empty() {
                return Err(invalid("Only select and multi_select fields have options"));
            }
        }
        _ => return Err(invalid(
            "type must be one of text, number, date, select, multi_select, person, url, checkbox",
        )),
    }
    if f.options.len() > 100 {
        return Err(invalid("A field can have at most 100 options"));
    }
    let mut labels = HashSet::new();
    let mut kept = HashSet::new();
    for o in &mut f.options {
        o.label = o.label.trim().into();
        if o.label.is_empty() || o.label.chars().count() > 64 {
            return Err(invalid(
                "Every option needs a label of at most 64 characters",
            ));
        }
        if !labels.insert(o.label.to_lowercase()) {
            return Err(invalid("Option labels must be unique within a field"));
        }
        if o.id.is_empty() {
            o.id = format!("{:012x}", rand::random::<u64>() >> 16)
        } else if !existing.iter().any(|e| e.id == o.id) || kept.contains(&o.id) {
            return Err(invalid(
                "An option id does not belong to this field. Reload the field and try again.",
            ));
        }
        kept.insert(o.id.clone());
        if o.color.trim().is_empty() {
            o.color = "#6366f1".into()
        }
    }
    let removed = existing
        .iter()
        .filter(|o| !kept.contains(&o.id))
        .map(|o| o.id.clone())
        .collect();
    for v in std::iter::once(&mut f.default_value).chain(f.default_values.iter_mut()) {
        if !f.options.iter().any(|o| o.id == *v) {
            if let Some(o) = f
                .options
                .iter()
                .find(|o| o.label.to_lowercase() == v.trim().to_lowercase())
            {
                *v = o.id.clone()
            }
        }
    }
    normalize_value(
        &f.name,
        &f.r#type,
        &f.options,
        &mut f.default_value,
        &mut f.default_values,
    )?;
    Ok(removed)
}
pub fn normalize_value(
    name: &str,
    kind: &str,
    options: &[FieldOption],
    value: &mut String,
    values: &mut Vec<String>,
) -> Result<(), Error> {
    let fail = |reason: &str| Error::Invalid(format!("{name} {reason}"));
    let multi = matches!(kind, "person" | "multi_select");
    if (multi && !value.is_empty()) || (!multi && !values.is_empty()) {
        return Err(fail("was sent in the wrong shape for its type"));
    }
    let option = |v: &str| {
        if options.iter().any(|o| o.id == v) {
            Ok(())
        } else {
            Err(fail("must be one of the field's options"))
        }
    };
    if multi {
        let mut seen = HashSet::new();
        for raw in std::mem::take(values) {
            let v = raw.trim();
            if v.is_empty() {
                continue;
            }
            let v = if kind == "person" {
                v.parse::<i64>()
                    .ok()
                    .filter(|id| *id > 0)
                    .ok_or_else(|| fail(PERSON))?
                    .to_string()
            } else {
                option(v)?;
                v.to_string()
            };
            if seen.insert(v.clone()) {
                values.push(v)
            }
        }
        if values.len() > if kind == "person" { 20 } else { 100 } {
            return Err(fail("has too many values"));
        }
        return Ok(());
    }
    *value = value.trim().into();
    if value.is_empty() {
        return Ok(());
    }
    match kind {
        "text" | "url" => {
            if kind == "url"
                && (!value.contains("://")
                    || !url::Url::parse(value)
                        .is_ok_and(|u| matches!(u.scheme(), "http" | "https") && u.has_host()))
            {
                return Err(fail("must be an http or https link"));
            }
            if value.chars().count() > 2000 {
                return Err(fail("is longer than 2000 characters"));
            }
        }
        "number" => {
            let raw = value.strip_prefix('-').unwrap_or(value);
            let (whole, fraction) = raw
                .split_once('.')
                .map_or((raw, None), |(a, b)| (a, Some(b)));
            let digits = |s: &str, max| {
                !s.is_empty() && s.len() <= max && s.bytes().all(|b| b.is_ascii_digit())
            };
            if !digits(whole, 15) || fraction.is_some_and(|s| !digits(s, 6)) {
                return Err(fail(
                    "must be a number with at most 15 digits and 6 decimals",
                ));
            }
            if fraction.is_some() {
                *value = value.trim_end_matches('0').trim_end_matches('.').into()
            }
            if value == "-0" {
                *value = "0".into()
            }
        }
        "date" if onion_platform::dates::parse_date_strict(value).is_none() => {
            return Err(fail("must be a date like 2026-11-19"))
        }
        "checkbox" if !matches!(value.as_str(), "true" | "false") => {
            return Err(fail("must be true or false"))
        }
        "select" => option(value)?,
        _ => {}
    }
    Ok(())
}
