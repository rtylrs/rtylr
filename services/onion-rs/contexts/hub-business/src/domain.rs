#[derive(Debug, Clone, Default)]
pub struct BusinessProfile {
    pub id: i64,
    pub name: String,
    pub site_name: String,
    pub logo_url: String,
    pub contact_email: String,
    pub contact_phone: String,
    pub address: String,
    pub currency: String,
    pub timezone: String,
    pub plan: String,
}

#[derive(Debug, Clone, Default)]
pub struct PublicBusiness {
    pub id: i64,
    pub name: String,
    pub slug: String,
    pub logo_url: String,
    pub currency: String,
    pub timezone: String,
}

#[derive(Debug, Clone, Default)]
pub struct PublicLocation {
    pub id: i64,
    pub name: String,
    pub slug: String,
    pub address: String,
    pub timezone: String,
    pub is_active: bool,
}

#[derive(Debug, Clone, Default)]
pub struct SlugLookupResult {
    pub business: PublicBusiness,
    pub locations: Vec<PublicLocation>,
}

#[derive(Debug, Clone, Default)]
pub struct OwnedBusiness {
    pub id: i64,
    pub name: String,
    pub logo_url: String,
    pub parent_id: i64,
    pub is_active: bool,
    pub is_owned: bool,
}

const RESERVED_SLUGS: &[&str] = &[
    "automations",
    "webhooks",
    "menus",
    "menu",
    "create-item",
    "create-banner",
    "orders",
    "qr-codes",
    "design",
    "chat",
    "caret",
    "team",
    "roles",
    "audit",
    "notifications",
    "account",
    "billing",
    "theme",
    "help",
    "extensions",
    "store",
    "integrations",
    "insights",
    "flow",
    "crm",
    "erp",
    "finance",
    "hr",
    "recruit",
    "settings",
    "security",
    "api-keys",
    "pos",
    "b",
    "api",
    "auth",
    "login",
    "signup",
    "assets",
    "static",
    "public",
    "admin",
    "www",
    "app",
    "portal",
    "board",
    "display",
    "poster",
    "try",
    "setup",
    "t",
];

pub fn is_reserved_slug(slug: &str) -> bool {
    let normalized = slug.trim().to_ascii_lowercase();
    !normalized.is_empty() && RESERVED_SLUGS.contains(&normalized.as_str())
}
