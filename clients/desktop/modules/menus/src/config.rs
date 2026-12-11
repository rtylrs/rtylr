//! The storefront layout config (`MenuLayoutConfig` in `@voxire/menu`) as
//! JSON. It is kept as a `serde_json::Value` so fields this app doesn't edit
//! survive a round trip unchanged.

use serde_json::{json, Map, Value};

pub fn default_features() -> Value {
    json!({
        "enableOrdering": true,
        "fulfillmentModes": { "dineIn": true, "selfService": true, "pickup": true, "delivery": false },
        "tableActions": { "callWaiter": true, "requestBill": true, "splitBill": false },
        "enableLoyaltyStamps": true,
        "enableCrmCapture": true,
        "enableAiAssistant": true,
        "enableBanners": true,
        "enableUpsells": true,
        "enableDietaryFilters": true,
        "enableCurrencySwitcher": true,
        "enableLanguageSwitcher": true,
        "enableSearch": true
    })
}

pub fn default_layout() -> Value {
    json!({
        "pages": { "menu": true, "about": false, "gallery": false, "reviews": false, "offers": false },
        "header": { "coverHeight": "md", "showLogo": true, "showDescription": true, "showMeta": true, "sticky": true },
        "nav": { "style": "underline", "size": "md" },
        "items": {
            "layout": "grid", "columns": 2, "imagePosition": "top", "imageSize": "md",
            "showDescription": true, "showBadges": true, "cardRadius": "md"
        },
        "typography": { "headingFont": "system", "bodyFont": "system", "fontSize": "md" },
        "mode": "light",
        "features": default_features(),
        "payment": { "mode": "pos", "redirectUrl": "" }
    })
}

fn obj(v: Option<&Value>) -> Map<String, Value> {
    v.and_then(Value::as_object).cloned().unwrap_or_default()
}

/// `{ ...a, ...b }` for two objects.
fn merged(a: Option<&Value>, b: Option<&Value>) -> Value {
    let mut out = obj(a);
    out.extend(obj(b));
    Value::Object(out)
}

/// `normalizeMenuConfig`: defaults under every section the editors read.
pub fn normalize(raw: Option<&Value>) -> Value {
    let defaults = default_layout();
    let raw_obj = obj(raw);
    let raw = Value::Object(raw_obj.clone());
    let mut out = obj(Some(&defaults));
    out.extend(raw_obj);

    let mut pages = Map::new();
    pages.insert("menu".into(), Value::Bool(true));
    pages.extend(obj(defaults.get("pages")));
    pages.extend(obj(raw.get("pages")));
    out.insert("pages".into(), Value::Object(pages));
    for key in ["header", "nav", "items", "typography"] {
        out.insert(key.into(), merged(defaults.get(key), raw.get(key)));
    }

    let raw_features = raw.get("features");
    let mut features = obj(Some(&default_features()));
    features.extend(obj(raw_features));
    for key in ["fulfillmentModes", "tableActions"] {
        features.insert(
            key.into(),
            merged(
                default_features().get(key),
                raw_features.and_then(|f| f.get(key)),
            ),
        );
    }
    out.insert("features".into(), Value::Object(features));

    let payment = raw.get("payment");
    out.insert(
        "payment".into(),
        json!({
            "mode": payment.and_then(|p| p.get("mode")).and_then(Value::as_str).unwrap_or("pos"),
            "redirectUrl": payment.and_then(|p| p.get("redirectUrl")).and_then(Value::as_str).unwrap_or(""),
        }),
    );
    out.insert("content".into(), Value::Object(obj(raw.get("content"))));
    Value::Object(out)
}

/// Parses a stored config; malformed JSON falls back to the defaults, as on
/// the web.
pub fn parse(json: &str) -> Value {
    if json.trim().is_empty() {
        return normalize(None);
    }
    match serde_json::from_str::<Value>(json) {
        Ok(v) => normalize(Some(&v)),
        Err(_) => normalize(None),
    }
}

pub fn get<'a>(v: &'a Value, path: &[&str]) -> Option<&'a Value> {
    path.iter().try_fold(v, |node, key| node.get(*key))
}

pub fn get_bool(v: &Value, path: &[&str]) -> bool {
    get(v, path).and_then(Value::as_bool).unwrap_or(false)
}

pub fn get_str<'a>(v: &'a Value, path: &[&str]) -> &'a str {
    get(v, path).and_then(Value::as_str).unwrap_or("")
}

/// Sets a nested value, creating objects along the way.
pub fn set(v: &mut Value, path: &[&str], value: Value) {
    let Some((last, parents)) = path.split_last() else {
        return;
    };
    let mut node = v;
    for key in parents {
        if !node.get(*key).is_some_and(Value::is_object) {
            if let Some(o) = node.as_object_mut() {
                o.insert((*key).to_string(), Value::Object(Map::new()));
            }
        }
        match node.get_mut(*key) {
            Some(n) => node = n,
            None => return,
        }
    }
    if let Some(o) = node.as_object_mut() {
        o.insert((*last).to_string(), value);
    }
}

/// `patchDraftConfig`: a shallow top-level merge, then normalized again.
pub fn patch(v: &mut Value, patch: &Value) {
    let mut out = obj(Some(v));
    out.extend(obj(Some(patch)));
    *v = normalize(Some(&Value::Object(out)));
}

/// The colors the Studio falls back to when the config sets none.
pub fn color(v: &Value, key: &str) -> String {
    let fallback = match key {
        "primary" => "#111827",
        "accent" => "#4583C4",
        "bg" => "#f9f9f7",
        "surface" => "#ffffff",
        "text" => "#111827",
        _ => "#000000",
    };
    get(v, &["colors", key])
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .unwrap_or(fallback)
        .to_string()
}

/// `patchColors`: keeps the four editable colors filled in.
pub fn patch_color(v: &mut Value, key: &str, hex: &str) {
    let mut colors = Map::new();
    for k in ["primary", "accent", "bg", "surface"] {
        colors.insert(k.into(), Value::String(color(v, k)));
    }
    colors.extend(obj(v.get("colors")));
    colors.insert(key.into(), Value::String(hex.into()));
    patch(v, &json!({ "colors": colors }));
}

/// Light/dark switch: the web resets the palette for the mode, keeping the accent.
pub fn set_mode(v: &mut Value, mode: &str) {
    let accent = color(v, "accent");
    let colors = if mode == "dark" {
        json!({ "primary": "#ffffff", "accent": accent, "bg": "#141414", "surface": "#1c1c1c", "text": "#f5f5f5" })
    } else {
        json!({ "primary": "#111111", "accent": accent, "bg": "#ffffff", "surface": "#ffffff", "text": "#111111" })
    };
    patch(v, &json!({ "mode": mode, "colors": colors }));
}

pub struct StarterTheme {
    pub id: &'static str,
    pub name: &'static str,
    pub subtitle: &'static str,
    pub swatches: [&'static str; 3],
    pub locale: Option<&'static str>,
}

pub const ACCENT_SWATCHES: [&str; 8] = [
    "#111111", "#059669", "#2563eb", "#dc2626", "#b45309", "#0f766e", "#4f46e5", "#374151",
];

pub const STARTER_THEMES: [StarterTheme; 5] = [
    StarterTheme {
        id: "crisp-utility",
        name: "Crisp Utility",
        subtitle: "Pure white · High-contrast grid",
        swatches: ["#ffffff", "#f5f5f5", "#111111"],
        locale: None,
    },
    StarterTheme {
        id: "compact-list",
        name: "Compact List",
        subtitle: "Fast scannable rows · Hairline dividers",
        swatches: ["#ffffff", "#f5f5f5", "#059669"],
        locale: None,
    },
    StarterTheme {
        id: "warm-paper",
        name: "Warm Paper",
        subtitle: "Off-white café · Calm neutral ink",
        swatches: ["#faf9f6", "#ffffff", "#2c1e16"],
        locale: None,
    },
    StarterTheme {
        id: "arabic-clean",
        name: "Arabic Clean (RTL)",
        subtitle: "Pure white · Native Cairo typography",
        swatches: ["#ffffff", "#f5f5f5", "#0f766e"],
        locale: Some("ar"),
    },
    StarterTheme {
        id: "matte-dark",
        name: "Matte Charcoal",
        subtitle: "Neutral dark · Restrained monochrome",
        swatches: ["#141414", "#1c1c1c", "#ffffff"],
        locale: None,
    },
];

fn items(layout: &str, image: &str, radius: &str) -> Value {
    json!({
        "layout": layout, "columns": 2, "imagePosition": image, "imageSize": "md",
        "showDescription": true, "showBadges": true, "cardRadius": radius
    })
}

/// `MENU_STARTER_THEMES[..].patch`.
pub fn theme_patch(id: &str) -> Value {
    let (mode, colors, heading, body, items) = match id {
        "compact-list" => (
            "light",
            ["#111111", "#059669", "#ffffff", "#ffffff", "#111111"],
            "inter",
            "inter",
            items("list", "right", "sm"),
        ),
        "warm-paper" => (
            "light",
            ["#1c1917", "#2c1e16", "#faf9f6", "#faf9f6", "#1c1917"],
            "jakarta",
            "inter",
            items("grid", "top", "md"),
        ),
        "arabic-clean" => (
            "light",
            ["#111111", "#0f766e", "#ffffff", "#ffffff", "#111111"],
            "cairo",
            "cairo",
            items("grid", "top", "md"),
        ),
        "matte-dark" => (
            "dark",
            ["#ffffff", "#ffffff", "#141414", "#1c1c1c", "#f5f5f5"],
            "inter",
            "inter",
            items("grid", "top", "md"),
        ),
        _ => (
            "light",
            ["#111111", "#111111", "#ffffff", "#ffffff", "#111111"],
            "inter",
            "inter",
            items("grid", "top", "md"),
        ),
    };
    json!({
        "mode": mode,
        "colors": { "primary": colors[0], "accent": colors[1], "bg": colors[2], "surface": colors[3], "text": colors[4] },
        "typography": { "headingFont": heading, "bodyFont": body, "fontSize": "md" },
        "items": items
    })
}

pub const FONT_OPTIONS: [(&str, &str); 8] = [
    ("system", "System UI"),
    ("inter", "Inter"),
    ("jakarta", "Plus Jakarta"),
    ("poppins", "Poppins"),
    ("playfair", "Playfair"),
    ("merriweather", "Merriweather"),
    ("cairo", "Cairo (عربي)"),
    ("tajawal", "Tajawal (عربي)"),
];

pub const AI_QUICK_PROMPTS: [&str; 4] = [
    "Luxury dark gold bistro",
    "Warm beige artisan cafe",
    "Arabic RTL Cairo editorial",
    "Self-service retail list",
];

/// `applyMenuStylePrompt`: keyword rules, returning the patch and a preview
/// locale when the prompt asks for Arabic.
pub fn style_prompt(prompt: &str, current: &Value) -> (Value, Option<&'static str>) {
    let p = prompt.trim().to_lowercase();
    let mut patch = Map::new();
    if p.is_empty() {
        return (Value::Object(patch), None);
    }
    let has = |k: &str| p.contains(k);
    if has("dark") || has("luxury") || has("noir") {
        patch.insert("mode".into(), json!("dark"));
        patch.insert(
            "colors".into(),
            json!({ "primary": "#f9fafb", "accent": if has("gold") { "#d4b483" } else { "#f59e0b" }, "bg": "#0c0e14", "surface": "#161923", "text": "#f3f4f6" }),
        );
    } else if has("emerald") || has("botanical") || has("green") {
        patch.insert("mode".into(), json!("light"));
        patch.insert("colors".into(), json!({ "primary": "#064e3b", "accent": "#10b981", "bg": "#f3f8f5", "surface": "#ffffff", "text": "#14332a" }));
    } else if has("warm") || has("cafe") || has("beige") || has("cream") {
        patch.insert("mode".into(), json!("light"));
        patch.insert("colors".into(), json!({ "primary": "#2c1e16", "accent": "#b45309", "bg": "#faf6f0", "surface": "#ffffff", "text": "#292018" }));
    }

    let item_patch = if has("minimal") {
        Some(("minimal", "none"))
    } else if has("list") || has("retail") {
        Some(("list", "right"))
    } else if has("grid") {
        Some(("grid", "top"))
    } else {
        None
    };
    if let Some((layout, image)) = item_patch {
        let mut items = obj(current.get("items"));
        items.insert("layout".into(), json!(layout));
        items.insert("imagePosition".into(), json!(image));
        patch.insert("items".into(), Value::Object(items));
    }

    let font_size = get(current, &["typography", "fontSize"])
        .and_then(Value::as_str)
        .unwrap_or("md");
    let mut locale = None;
    if has("cairo") || has("arabic") || has("rtl") {
        patch.insert(
            "typography".into(),
            json!({ "headingFont": "cairo", "bodyFont": "cairo", "fontSize": font_size }),
        );
        locale = Some("ar");
    } else if has("serif") || has("playfair") {
        patch.insert(
            "typography".into(),
            json!({ "headingFont": "playfair", "bodyFont": "merriweather", "fontSize": font_size }),
        );
    }

    if has("self-service") || has("self service") {
        let mut features = obj(normalize(Some(current)).get("features"));
        let mut modes = obj(features.get("fulfillmentModes"));
        modes.insert("dineIn".into(), json!(false));
        modes.insert("selfService".into(), json!(true));
        features.insert("fulfillmentModes".into(), Value::Object(modes));
        features.insert(
            "tableActions".into(),
            json!({ "callWaiter": false, "requestBill": false, "splitBill": false }),
        );
        patch.insert("features".into(), Value::Object(features));
    }
    (Value::Object(patch), locale)
}

#[cfg(test)]
mod tests {
    use super::{
        get_bool, get_str, normalize, parse, patch, patch_color, set, set_mode, style_prompt,
        theme_patch,
    };
    use serde_json::json;

    #[test]
    fn normalize_fills_defaults_and_keeps_unknown_fields() {
        let raw = json!({
            "pages": { "about": true },
            "features": { "tableActions": { "splitBill": true } },
            "customField": 7
        });
        let v = normalize(Some(&raw));
        assert!(get_bool(&v, &["pages", "menu"]));
        assert!(get_bool(&v, &["pages", "about"]));
        assert!(get_bool(&v, &["features", "tableActions", "splitBill"]));
        assert!(get_bool(&v, &["features", "tableActions", "callWaiter"]));
        assert!(get_bool(&v, &["features", "fulfillmentModes", "dineIn"]));
        assert_eq!(get_str(&v, &["payment", "mode"]), "pos");
        assert_eq!(get_str(&v, &["items", "layout"]), "grid");
        assert_eq!(v["customField"], 7);
        assert!(v["content"].is_object());
    }

    #[test]
    fn malformed_json_falls_back_to_defaults() {
        assert_eq!(parse("{not json"), normalize(None));
        assert_eq!(parse(""), normalize(None));
    }

    #[test]
    fn patches_merge_at_the_top_level() {
        let mut v = normalize(None);
        set(&mut v, &["content", "about", "story"], json!("Since 1990"));
        assert_eq!(get_str(&v, &["content", "about", "story"]), "Since 1990");
        patch(&mut v, &theme_patch("compact-list"));
        assert_eq!(get_str(&v, &["items", "layout"]), "list");
        assert_eq!(get_str(&v, &["content", "about", "story"]), "Since 1990");
        patch_color(&mut v, "bg", "#000000");
        assert_eq!(get_str(&v, &["colors", "bg"]), "#000000");
        assert_eq!(get_str(&v, &["colors", "accent"]), "#059669");
        set_mode(&mut v, "dark");
        assert_eq!(get_str(&v, &["colors", "surface"]), "#1c1c1c");
        assert_eq!(get_str(&v, &["colors", "accent"]), "#059669");
    }

    #[test]
    fn style_prompts_map_keywords() {
        let current = normalize(None);
        let (p, locale) = style_prompt("Luxury dark gold bistro", &current);
        assert_eq!(p["colors"]["accent"], "#d4b483");
        assert_eq!(locale, None);
        let (p, locale) = style_prompt("Arabic RTL Cairo editorial", &current);
        assert_eq!(p["typography"]["bodyFont"], "cairo");
        assert_eq!(locale, Some("ar"));
        let (p, _) = style_prompt("Self-service retail list", &current);
        assert_eq!(p["items"]["layout"], "list");
        assert_eq!(p["features"]["fulfillmentModes"]["dineIn"], false);
        assert_eq!(p["features"]["tableActions"]["callWaiter"], false);
        assert!(style_prompt("  ", &current)
            .0
            .as_object()
            .is_some_and(|o| o.is_empty()));
    }
}
