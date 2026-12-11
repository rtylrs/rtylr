//! i18next-compatible lookup over the shared locale files: `ns.path.to.key`,
//! `{{var}}` interpolation and CLDR plural suffixes (`_zero`, `_one`, …).

use parking_lot::RwLock;
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::sync::OnceLock;

include!(concat!(env!("OUT_DIR"), "/locales.rs"));

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Default, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    En,
    Fr,
    Ar,
}

impl Language {
    pub const ALL: [Language; 3] = [Language::En, Language::Fr, Language::Ar];

    pub fn code(self) -> &'static str {
        match self {
            Language::En => "en",
            Language::Fr => "fr",
            Language::Ar => "ar",
        }
    }

    pub fn native_name(self) -> &'static str {
        match self {
            Language::En => "English",
            Language::Fr => "Français",
            Language::Ar => "العربية",
        }
    }

    pub fn is_rtl(self) -> bool {
        self == Language::Ar
    }

    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|l| l.code() == code)
    }

    fn plural(self, n: i64) -> &'static str {
        let n = n.unsigned_abs();
        match self {
            Language::En => {
                if n == 1 {
                    "one"
                } else {
                    "other"
                }
            }
            Language::Fr => {
                if n <= 1 {
                    "one"
                } else {
                    "other"
                }
            }
            Language::Ar => match (n, n % 100) {
                (0, _) => "zero",
                (1, _) => "one",
                (2, _) => "two",
                (_, 3..=10) => "few",
                (_, 11..=99) => "many",
                _ => "other",
            },
        }
    }
}

struct Catalog {
    trees: HashMap<Language, Value>,
}

fn catalog() -> &'static Catalog {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    CATALOG.get_or_init(|| {
        let mut trees: HashMap<Language, Map<String, Value>> = HashMap::new();
        for (lang, ns, json) in LOCALE_FILES {
            let Some(lang) = Language::from_code(lang) else {
                continue;
            };
            match serde_json::from_str::<Value>(json) {
                Ok(value) => {
                    let tree = trees.entry(lang).or_default();
                    // Later roots (module namespaces) merge into same-named files.
                    match (tree.get_mut(*ns), value) {
                        (Some(Value::Object(existing)), Value::Object(new)) => existing.extend(new),
                        (_, value) => {
                            tree.insert((*ns).to_string(), value);
                        }
                    }
                }
                Err(e) => log::error!("locale {}/{ns}.json is invalid: {e}", lang.code()),
            }
        }
        Catalog {
            trees: trees
                .into_iter()
                .map(|(k, v)| (k, Value::Object(v)))
                .collect(),
        }
    })
}

static CURRENT: RwLock<Language> = RwLock::new(Language::En);

/// Serializes tests that switch the process-wide language.
#[cfg(test)]
pub(crate) static TEST_LANGUAGE: parking_lot::Mutex<()> = parking_lot::Mutex::new(());

pub fn language() -> Language {
    *CURRENT.read()
}

pub fn set_language(lang: Language) {
    *CURRENT.write() = lang;
}

fn lookup(lang: Language, key: &str) -> Option<&'static str> {
    let mut node = catalog().trees.get(&lang)?;
    for part in key.split('.') {
        node = node.get(part)?;
    }
    node.as_str()
}

fn resolve(key: &str, count: Option<i64>) -> Option<&'static str> {
    let lang = language();
    for l in [lang, Language::En] {
        if let Some(n) = count {
            if n == 0 {
                if let Some(s) = lookup(l, &format!("{key}_zero")) {
                    return Some(s);
                }
            }
            if let Some(s) = lookup(l, &format!("{key}_{}", l.plural(n))) {
                return Some(s);
            }
            if let Some(s) = lookup(l, &format!("{key}_other")) {
                return Some(s);
            }
        }
        if let Some(s) = lookup(l, key) {
            return Some(s);
        }
    }
    None
}

fn interpolate(template: &str, args: &[(&str, &str)]) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let Some(end) = after.find("}}") else {
            out.push_str(&rest[start..]);
            return out;
        };
        let name = after[..end].split(',').next().unwrap_or("").trim();
        match args.iter().find(|(k, _)| *k == name) {
            Some((_, v)) => out.push_str(v),
            None => out.push_str(&rest[start..start + 2 + end + 2]),
        }
        rest = &after[end + 2..];
    }
    out.push_str(rest);
    out
}

/// Translates `key`; a missing key renders as the key so it is visible, the
/// same as i18next.
pub fn t(key: &str) -> String {
    resolve(key, None)
        .map(str::to_string)
        .unwrap_or_else(|| key.to_string())
}

pub fn t_args(key: &str, args: &[(&str, &str)]) -> String {
    interpolate(resolve(key, None).unwrap_or(key), args)
}

/// Plural-aware translation; `{{count}}` is filled automatically.
pub fn t_count(key: &str, count: i64, args: &[(&str, &str)]) -> String {
    let n = count.to_string();
    let mut all: Vec<(&str, &str)> = vec![("count", n.as_str())];
    all.extend_from_slice(args);
    interpolate(resolve(key, Some(count)).unwrap_or(key), &all)
}

pub fn has_key(key: &str) -> bool {
    resolve(key, None).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_shared_portal_keys_in_every_language() {
        let _guard = TEST_LANGUAGE.lock();
        for lang in Language::ALL {
            set_language(lang);
            assert!(has_key("common.save"), "{lang:?} missing common.save");
        }
        set_language(Language::En);
        assert_eq!(t("common.save"), "Save");
        assert_eq!(t("common.__missing__"), "common.__missing__");
    }

    #[test]
    fn arabic_plural_categories() {
        let ar = Language::Ar;
        assert_eq!(
            [0, 1, 2, 5, 11, 100].map(|n| ar.plural(n)),
            ["zero", "one", "two", "few", "many", "other"]
        );
        assert_eq!(Language::Fr.plural(0), "one");
    }

    #[test]
    fn interpolation_keeps_unknown_placeholders() {
        assert_eq!(
            interpolate("Hi {{name}} {{x}}", &[("name", "Sam")]),
            "Hi Sam {{x}}"
        );
    }
}
