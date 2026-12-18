//! Pure rules ported from the web Portal's menu screens: URLs, validation and
//! small derivations. Kept free of GPUI so they can be unit-tested.

use rtylr_api::contracts::hub::menu::v1::{
    BranchMenuItemConfig, MenuReview, UpsertBranchMenuItemRequest,
};
use rtylr_api::Int64;

/// `PORTAL_URL` in `@voxire/config` for production builds.
pub const PORTAL_ORIGIN: &str = "https://portal.rtylr.com";

/// POS order money carries no currency yet; the web falls back to USD.
pub const DEFAULT_CURRENCY: &str = "USD";

pub const MAX_PREP_MINUTES: u32 = 120;

const RESERVED_PLATFORM_SUBDOMAINS: &[&str] = &[
    "www",
    "portal",
    "pos",
    "pos-downloads",
    "sso",
    "auth",
    "api",
    "app",
    "admin",
    "dash",
    "flow",
    "insights",
    "crm",
    "erp",
    "finance",
    "hr",
    "menu",
    "docs",
    "status",
    "rennili",
    "recruit",
    "account",
    "support",
    "cdn",
    "mail",
    "static",
    "assets",
];

/// JavaScript's `encodeURIComponent`.
pub fn encode_uri_component(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for b in raw.bytes() {
        match b {
            b'A'..=b'Z'
            | b'a'..=b'z'
            | b'0'..=b'9'
            | b'-'
            | b'_'
            | b'.'
            | b'!'
            | b'~'
            | b'*'
            | b'\''
            | b'('
            | b')' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn is_rfc1123_label(s: &str) -> bool {
    let bytes = s.as_bytes();
    if bytes.is_empty() || bytes.len() > 63 {
        return false;
    }
    let ok = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit();
    ok(bytes[0]) && ok(bytes[bytes.len() - 1]) && bytes.iter().all(|b| ok(*b) || *b == b'-')
}

/// `buildPublicMenuUrl`: the branded `https://<slug>.rtylr.com[/<branch>]`
/// when the slug is a valid subdomain, else the portal path form.
pub fn public_menu_url(slug: &str, location: Option<&str>) -> String {
    let location = location.filter(|l| !l.is_empty());
    let normalized = slug.trim().to_lowercase();
    if is_rfc1123_label(&normalized) && !RESERVED_PLATFORM_SUBDOMAINS.contains(&normalized.as_str())
    {
        let base = format!("https://{}.rtylr.com", encode_uri_component(&normalized));
        return match location {
            Some(l) => format!("{base}/{}", encode_uri_component(l)),
            None => base,
        };
    }
    let base = format!("{PORTAL_ORIGIN}/{}/menu", encode_uri_component(slug));
    match location {
        Some(l) => format!("{base}/{}", encode_uri_component(l)),
        None => base,
    }
}

/// `buildPublicMenuUrlById`, for a business without a slug.
pub fn public_menu_url_by_id(business_id: i64) -> String {
    format!(
        "{PORTAL_ORIGIN}/b/{}/menu",
        encode_uri_component(&business_id.to_string())
    )
}

/// Appends the table parameters the public menu reads.
pub fn with_table(base: &str, table_id: &str, label: &str) -> String {
    let label = if label.is_empty() {
        format!("Table {table_id}")
    } else {
        label.to_string()
    };
    format!(
        "{base}?table={}&tableLabel={}",
        encode_uri_component(table_id),
        encode_uri_component(&label)
    )
}

/// The QR generator's target URL: a verified custom domain, the slug form,
/// the id form, or the portal itself.
pub fn qr_menu_url(
    custom_domain: Option<&str>,
    slug: &str,
    business_id: i64,
    branch_slug: &str,
    table: Option<(&str, &str)>,
) -> String {
    let base = match custom_domain.filter(|d| !d.is_empty()) {
        Some(domain) if branch_slug.is_empty() => format!("https://{domain}/menu"),
        Some(domain) => format!("https://{domain}/menu/{branch_slug}"),
        None if !slug.is_empty() => public_menu_url(slug, Some(branch_slug)),
        None if business_id > 0 => public_menu_url_by_id(business_id),
        None => PORTAL_ORIGIN.to_string(),
    };
    match table.filter(|(id, _)| !id.is_empty()) {
        Some((id, label)) => with_table(&base, id, label),
        None => base,
    }
}

/// `slug` for POS locations, which have none of their own.
pub fn slugify(name: &str) -> String {
    let mut out = String::new();
    let mut dash = false;
    for c in name.to_lowercase().chars() {
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            out.push(c);
            dash = false;
        } else if !dash {
            out.push('-');
            dash = true;
        }
    }
    out.trim_matches('-').to_string()
}

fn is_cdn_file_id(raw: &str) -> bool {
    let parts: Vec<&str> = raw.split('-').collect();
    let lens = [8, 4, 4, 4, 12];
    if parts.len() != 5
        || parts
            .iter()
            .zip(lens)
            .any(|(p, l)| p.len() != l || !p.chars().all(|c| c.is_ascii_hexdigit()))
    {
        return false;
    }
    let version = parts[2].as_bytes()[0];
    let variant = parts[3].as_bytes()[0].to_ascii_lowercase();
    (b'1'..=b'5').contains(&version) && matches!(variant, b'8' | b'9' | b'a' | b'b')
}

fn host_of(url: &str) -> Option<&str> {
    let rest = url.split_once("://")?.1;
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..end];
    let host = authority.rsplit('@').next().unwrap_or(authority);
    Some(host.split(':').next().unwrap_or(host))
}

/// `cdnImageUrl`: how the web turns a stored image reference into a URL the
/// CDN serves. `base` is the CDN origin, which is the API origin by default.
pub fn cdn_image_url(value: &str, base: &str) -> Option<String> {
    let raw = value.trim();
    if raw.is_empty() {
        return None;
    }
    let lower = raw.to_ascii_lowercase();
    if lower.starts_with("asset:") || lower.starts_with("blob:") || lower.starts_with("data:") {
        return Some(raw.to_string());
    }
    let base = base.trim_end_matches('/');
    if is_cdn_file_id(raw) {
        return Some(format!("{base}/upload?id={}", encode_uri_component(raw)));
    }
    if raw.starts_with("files/") || raw.starts_with("images/") {
        return Some(format!("{base}/{raw}"));
    }
    let canonical = |p: &str| p.starts_with("/files/") || p.starts_with("/images/");
    if canonical(raw) || raw == "/upload" || raw.starts_with("/upload?") {
        return Some(format!("{base}{raw}"));
    }
    let scheme_end = raw.find(':');
    let is_absolute = scheme_end.is_some_and(|i| {
        i > 0
            && raw[..i].chars().enumerate().all(|(n, c)| {
                if n == 0 {
                    c.is_ascii_alphabetic()
                } else {
                    c.is_ascii_alphanumeric() || "+.-".contains(c)
                }
            })
    });
    if is_absolute {
        if let Some(host) = host_of(raw).map(str::to_ascii_lowercase) {
            let known = [
                "cdn.voxire.com",
                "cdn.voxire.dev",
                "api.voxire.com",
                "api.voxire.dev",
            ];
            let base_host = host_of(base).map(str::to_ascii_lowercase);
            let after_host = raw.split_once("://").map(|(_, r)| r).unwrap_or("");
            let path_start = after_host.find(['/', '?', '#']).unwrap_or(after_host.len());
            let tail = &after_host[path_start..];
            let tail = tail.split('#').next().unwrap_or(tail);
            let path = tail.split('?').next().unwrap_or(tail);
            let is_cdn =
                known.contains(&host.as_str()) || base_host.as_deref() == Some(host.as_str());
            if is_cdn && (canonical(path) || path == "/upload") {
                return Some(format!("{base}{tail}"));
            }
        }
    }
    Some(format!("{base}/upload?url={}", encode_uri_component(raw)))
}

/// SKU the web generates when the field is left blank: up to twelve
/// characters of the name plus a four-character random suffix.
pub fn generate_sku(name: &str, suffix: &str) -> String {
    let mut base = String::new();
    let mut dash = false;
    for c in name.to_uppercase().chars() {
        if c.is_ascii_uppercase() || c.is_ascii_digit() {
            base.push(c);
            dash = false;
        } else if !dash {
            base.push('-');
            dash = true;
        }
    }
    let base = base.strip_prefix('-').unwrap_or(&base);
    let base = base.strip_suffix('-').unwrap_or(base);
    let base: String = base.chars().take(12).collect();
    format!("{}-{suffix}", if base.is_empty() { "ITEM" } else { &base })
}

/// Four random base-36 characters.
pub fn random_suffix() -> String {
    use std::hash::{BuildHasher, Hasher};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u128(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0),
    );
    let mut n = h.finish();
    let digits = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ";
    (0..4)
        .map(|_| {
            let c = digits[(n % 36) as usize] as char;
            n /= 36;
            c
        })
        .collect()
}

/// `Number(raw)` for the numeric form fields: trimmed, finite.
fn js_number(raw: &str) -> Option<f64> {
    let t = raw.trim();
    if t.is_empty() {
        return Some(0.0);
    }
    t.parse::<f64>().ok().filter(|v| v.is_finite())
}

/// Empty clears the prep time; anything but a whole number from 0 to 120 is
/// invalid.
pub fn parse_prep_minutes(raw: &str) -> Result<Option<i32>, ()> {
    if raw.trim().is_empty() {
        return Ok(None);
    }
    match js_number(raw) {
        Some(v) if v.fract() == 0.0 && (0.0..=MAX_PREP_MINUTES as f64).contains(&v) => {
            Ok(Some(v as i32))
        }
        _ => Err(()),
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ItemInput {
    pub name: String,
    pub price: f64,
    pub stock: f64,
    pub prep: Option<i32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemError {
    Name,
    Price,
    Prep,
}

/// The item form's checks, in the order the web reports them.
pub fn validate_item(
    name: &str,
    price: &str,
    stock: &str,
    prep: &str,
) -> Result<ItemInput, ItemError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(ItemError::Name);
    }
    // The web's price field is `required`, so blank never reaches `Number()`.
    let price = match js_number(price) {
        Some(p) if p >= 0.0 && !price.trim().is_empty() => p,
        _ => return Err(ItemError::Price),
    };
    let stock = js_number(stock).filter(|s| *s >= 0.0).unwrap_or(0.0);
    let prep = parse_prep_minutes(prep).map_err(|_| ItemError::Prep)?;
    Ok(ItemInput {
        name: name.to_string(),
        price,
        stock,
        prep,
    })
}

/// Fields the item page may change on a branch row. `prep_minutes:
/// Some(None)` clears the prep time.
#[derive(Debug, Clone, Default)]
pub struct BranchItemChanges {
    pub is_visible: Option<bool>,
    pub has_price_override: Option<bool>,
    pub price_override: Option<f64>,
    pub display_order: Option<i32>,
    pub featured_badge: Option<String>,
    pub prep_minutes: Option<Option<i32>>,
}

/// The upsert replaces the whole row, so every field not being changed is
/// carried over from the stored row.
pub fn build_branch_upsert(
    location_id: i64,
    menu_item_id: i64,
    existing: Option<&BranchMenuItemConfig>,
    changes: &BranchItemChanges,
) -> UpsertBranchMenuItemRequest {
    let has_override = changes
        .has_price_override
        .or(existing.map(|e| e.has_price_override))
        .unwrap_or(false);
    let prep = match changes.prep_minutes {
        Some(v) => v,
        None => existing.and_then(|e| e.prep_minutes),
    };
    UpsertBranchMenuItemRequest {
        location_id: (location_id > 0).then_some(Int64(location_id)),
        menu_item_id: Int64(menu_item_id),
        is_visible: Some(
            changes
                .is_visible
                .or(existing.map(|e| e.is_visible))
                .unwrap_or(true),
        ),
        has_price_override: Some(has_override),
        price_override: Some(if has_override {
            changes
                .price_override
                .or(existing.map(|e| e.price_override))
                .unwrap_or(0.0)
        } else {
            0.0
        }),
        display_order: Some(
            changes
                .display_order
                .or(existing.map(|e| e.display_order))
                .unwrap_or(0),
        ),
        featured_badge: Some(
            changes
                .featured_badge
                .clone()
                .or(existing.map(|e| e.featured_badge.clone()))
                .unwrap_or_default(),
        ),
        dietary_tags: Some(existing.map(|e| e.dietary_tags.clone()).unwrap_or_default()),
        allergens: Some(existing.map(|e| e.allergens.clone()).unwrap_or_default()),
        calories: Some(existing.map(|e| e.calories).unwrap_or(0)),
        media_urls: Some(existing.map(|e| e.media_urls.clone()).unwrap_or_default()),
        upsell_item_ids: existing
            .map(|e| e.upsell_item_ids.clone())
            .unwrap_or_default(),
        prep_minutes: prep,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ReviewStats {
    pub total: usize,
    pub pending: usize,
    pub approved: usize,
    pub average: f64,
}

/// The average counts approved reviews only, as guests see them.
pub fn review_stats(reviews: &[MenuReview]) -> ReviewStats {
    let approved: Vec<&MenuReview> = reviews.iter().filter(|r| r.status == "approved").collect();
    let average = if approved.is_empty() {
        0.0
    } else {
        approved.iter().map(|r| r.rating as f64).sum::<f64>() / approved.len() as f64
    };
    ReviewStats {
        total: reviews.len(),
        pending: reviews.iter().filter(|r| r.status == "pending").count(),
        approved: approved.len(),
        average,
    }
}

/// Funnel bar width in percent: zero stays empty, anything else shows at
/// least a sliver.
pub fn funnel_percent(value: i64, max: i64) -> u32 {
    if value <= 0 {
        return 0;
    }
    let max = max.max(1) as f64;
    ((value as f64 / max * 100.0).round() as u32).clamp(4, 100)
}

/// Locale toggle that never removes the last enabled language.
pub fn toggle_locale(locales: &[String], code: &str) -> Vec<String> {
    if locales.iter().any(|l| l == code) {
        if locales.len() == 1 {
            return locales.to_vec();
        }
        return locales.iter().filter(|l| *l != code).cloned().collect();
    }
    let mut next = locales.to_vec();
    next.push(code.to_string());
    next
}

/// `Math.max(0.0001, Number(rate) || 1)`.
pub fn exchange_rate(raw: &str) -> f64 {
    let v = js_number(raw).filter(|v| *v != 0.0).unwrap_or(1.0);
    v.max(0.0001)
}

/// `Math.max(1, Number(target) || 10)`, as a whole number of stamps.
pub fn stamps_required(raw: &str) -> i32 {
    let v = js_number(raw).filter(|v| *v != 0.0).unwrap_or(10.0);
    v.max(1.0).trunc().min(i32::MAX as f64) as i32
}

/// `#rgb` / `#rrggbb` to a packed `0xRRGGBB`.
pub fn parse_hex(raw: &str) -> Option<u32> {
    let h = raw.trim().strip_prefix('#')?;
    let full: String = match h.len() {
        3 => h.chars().flat_map(|c| [c, c]).collect(),
        6 => h.to_string(),
        _ => return None,
    };
    u32::from_str_radix(&full, 16).ok()
}

pub fn hex_from_rgb(r: f32, g: f32, b: f32) -> String {
    let c = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("#{:02x}{:02x}{:02x}", c(r), c(g), c(b))
}

#[cfg(test)]
mod tests {
    use super::{
        build_branch_upsert, cdn_image_url, exchange_rate, funnel_percent, generate_sku, parse_hex,
        parse_prep_minutes, public_menu_url, qr_menu_url, review_stats, slugify, stamps_required,
        toggle_locale, validate_item, BranchItemChanges, ItemError,
    };
    use rtylr_api::contracts::hub::menu::v1::{BranchMenuItemConfig, MenuReview};
    use rtylr_api::Int64;

    #[test]
    fn public_urls_prefer_branded_subdomains() {
        assert_eq!(
            public_menu_url("Cafe-One", None),
            "https://cafe-one.rtylr.com"
        );
        assert_eq!(
            public_menu_url("cafe", Some("downtown")),
            "https://cafe.rtylr.com/downtown"
        );
        // Reserved or invalid labels fall back to the portal path form.
        assert_eq!(
            public_menu_url("menu", None),
            "https://portal.rtylr.com/menu/menu"
        );
        assert_eq!(
            public_menu_url("café bar", Some("")),
            "https://portal.rtylr.com/caf%C3%A9%20bar/menu"
        );
    }

    #[test]
    fn qr_url_covers_domain_slug_id_and_table() {
        assert_eq!(
            qr_menu_url(Some("menu.example.com"), "cafe", 4, "", None),
            "https://menu.example.com/menu"
        );
        assert_eq!(
            qr_menu_url(Some("menu.example.com"), "cafe", 4, "east", None),
            "https://menu.example.com/menu/east"
        );
        assert_eq!(
            qr_menu_url(None, "cafe", 4, "", Some(("7", "Patio 1"))),
            "https://cafe.rtylr.com?table=7&tableLabel=Patio%201"
        );
        assert_eq!(
            qr_menu_url(None, "", 4, "", Some(("7", ""))),
            "https://portal.rtylr.com/b/4/menu?table=7&tableLabel=Table%207"
        );
        assert_eq!(
            qr_menu_url(None, "", 0, "", None),
            "https://portal.rtylr.com"
        );
    }

    #[test]
    fn cdn_urls_match_the_web_helper() {
        let base = "https://api.voxire.com";
        assert_eq!(cdn_image_url("", base), None);
        assert_eq!(
            cdn_image_url("123e4567-e89b-12d3-a456-426614174000", base).as_deref(),
            Some("https://api.voxire.com/upload?id=123e4567-e89b-12d3-a456-426614174000")
        );
        assert_eq!(
            cdn_image_url("files/a.png", base).as_deref(),
            Some("https://api.voxire.com/files/a.png")
        );
        assert_eq!(
            cdn_image_url("https://cdn.voxire.dev/files/a.png?w=2", base).as_deref(),
            Some("https://api.voxire.com/files/a.png?w=2")
        );
        assert_eq!(
            cdn_image_url("https://example.com/x.png", base).as_deref(),
            Some("https://api.voxire.com/upload?url=https%3A%2F%2Fexample.com%2Fx.png")
        );
        assert_eq!(
            cdn_image_url("data:image/png;base64,AA", base).as_deref(),
            Some("data:image/png;base64,AA")
        );
    }

    #[test]
    fn sku_and_slug_normalize_names() {
        assert_eq!(
            generate_sku("Iced Matcha Latte!", "AB12"),
            "ICED-MATCHA--AB12"
        );
        assert_eq!(generate_sku("  ", "AB12"), "ITEM-AB12");
        assert_eq!(slugify("Main St. Branch"), "main-st-branch");
    }

    #[test]
    fn item_validation_follows_the_web_order() {
        assert_eq!(validate_item(" ", "1", "", ""), Err(ItemError::Name));
        assert_eq!(validate_item("Tea", "", "", ""), Err(ItemError::Price));
        assert_eq!(validate_item("Tea", "-1", "", ""), Err(ItemError::Price));
        assert_eq!(validate_item("Tea", "abc", "", ""), Err(ItemError::Price));
        assert_eq!(validate_item("Tea", "2.5", "", "121"), Err(ItemError::Prep));
        let ok = validate_item(" Tea ", "2.5", "-3", "15").unwrap();
        assert_eq!(
            (ok.name.as_str(), ok.price, ok.stock, ok.prep),
            ("Tea", 2.5, 0.0, Some(15))
        );
        assert_eq!(parse_prep_minutes(" "), Ok(None));
        assert_eq!(parse_prep_minutes("1.5"), Err(()));
        assert_eq!(parse_prep_minutes("0"), Ok(Some(0)));
    }

    #[test]
    fn branch_upsert_carries_over_unchanged_fields() {
        let existing = BranchMenuItemConfig {
            is_visible: false,
            has_price_override: true,
            price_override: 4.5,
            display_order: 3,
            featured_badge: "New".into(),
            allergens: vec!["nuts".into()],
            calories: 120,
            prep_minutes: Some(10),
            upsell_item_ids: vec![Int64(9)],
            ..Default::default()
        };
        let req = build_branch_upsert(
            0,
            5,
            Some(&existing),
            &BranchItemChanges {
                prep_minutes: Some(Some(12)),
                ..Default::default()
            },
        );
        assert_eq!(req.location_id, None);
        assert_eq!(req.is_visible, Some(false));
        assert_eq!(req.price_override, Some(4.5));
        assert_eq!(req.allergens, Some(vec!["nuts".to_string()]));
        assert_eq!(req.prep_minutes, Some(12));
        let cleared = build_branch_upsert(
            3,
            5,
            Some(&existing),
            &BranchItemChanges {
                prep_minutes: Some(None),
                ..Default::default()
            },
        );
        assert_eq!(cleared.location_id, Some(Int64(3)));
        assert_eq!(cleared.prep_minutes, None);
        let fresh = build_branch_upsert(0, 5, None, &BranchItemChanges::default());
        assert_eq!(
            (
                fresh.is_visible,
                fresh.has_price_override,
                fresh.price_override
            ),
            (Some(true), Some(false), Some(0.0))
        );
    }

    #[test]
    fn review_stats_average_only_approved() {
        let r = |status: &str, rating| MenuReview {
            status: status.into(),
            rating,
            ..Default::default()
        };
        let s = review_stats(&[
            r("approved", 5),
            r("approved", 4),
            r("pending", 1),
            r("hidden", 1),
        ]);
        assert_eq!((s.total, s.pending, s.approved), (4, 1, 2));
        assert!((s.average - 4.5).abs() < f64::EPSILON);
        assert_eq!(review_stats(&[]).average, 0.0);
    }

    #[test]
    fn small_numeric_rules() {
        assert_eq!(funnel_percent(0, 10), 0);
        assert_eq!(funnel_percent(1, 1000), 4);
        assert_eq!(funnel_percent(10, 10), 100);
        let locales = vec!["en".to_string()];
        assert_eq!(toggle_locale(&locales, "en"), locales);
        assert_eq!(
            toggle_locale(&locales, "ar"),
            vec!["en".to_string(), "ar".to_string()]
        );
        assert_eq!(exchange_rate("0"), 1.0);
        assert_eq!(exchange_rate("0.00001"), 0.0001);
        assert_eq!(stamps_required("0"), 10);
        assert_eq!(stamps_required("-4"), 1);
        assert_eq!(parse_hex("#fff"), Some(0xffffff));
        assert_eq!(parse_hex("4583C4"), None);
    }
}
