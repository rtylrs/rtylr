use chrono::NaiveDateTime;

#[derive(Debug, Clone, Default)]
pub struct ConfigRecord {
    pub owner_id: String,
    pub business_id: i64,
    pub site_name: String,
    pub logo_url: String,
    pub favicon_url: String,
    pub meta_tags: Vec<String>,
    pub contact_email: String,
    pub contact_number: String,
    pub sender_email: String,
    pub email_provider: String,
    pub sender_name: String,
    pub reply_to_email: String,
    pub email_notifications_enabled: bool,
    pub smtp_host: String,
    pub smtp_port: i32,
    pub smtp_username: String,
    pub smtp_password_configured: bool,
    pub website: String,
    pub maps_url: String,
    pub address: String,
    pub city: String,
    pub zipcode: String,
    pub country: String,
    pub instagram: String,
    pub maintenance_mode: bool,
    pub maintenance_notice: String,
    pub addons_enabled: bool,
    pub enable_reviews: bool,
    pub enable_wishlist: bool,
    pub enable_newsletter_signup: bool,
    pub about_content: String,
    pub footer_sub_text: String,
    pub business_slug: String,
    pub business_name: String,
}

#[derive(Debug, Clone, Default)]
pub struct ConfigInput {
    pub owner_id: String,
    pub business_id: i64,
    pub site_name: String,
    pub logo_url: String,
    pub favicon_url: String,
    pub meta_tags: Vec<String>,
    pub contact_email: String,
    pub contact_number: String,
    pub sender_email: String,
    pub email_provider: String,
    pub sender_name: String,
    pub reply_to_email: String,
    pub email_notifications_enabled: bool,
    pub smtp_host: String,
    pub smtp_port: i32,
    pub smtp_username: String,
    pub smtp_password: String,
    pub website: String,
    pub maps_url: String,
    pub address: String,
    pub city: String,
    pub zipcode: String,
    pub country: String,
    pub instagram: String,
    pub maintenance_mode: bool,
    pub maintenance_notice: String,
    pub addons_enabled: bool,
    pub enable_reviews: bool,
    pub enable_wishlist: bool,
    pub enable_newsletter_signup: bool,
    pub about_content: String,
    pub footer_sub_text: String,
}

impl ConfigInput {
    pub fn seed(owner_id: String) -> Self {
        Self {
            owner_id,
            email_provider: "resend".into(),
            ..Default::default()
        }
    }

    pub fn from_record(record: &ConfigRecord) -> Self {
        Self {
            owner_id: record.owner_id.clone(),
            business_id: record.business_id,
            site_name: record.site_name.clone(),
            logo_url: record.logo_url.clone(),
            favicon_url: record.favicon_url.clone(),
            meta_tags: record.meta_tags.clone(),
            contact_email: record.contact_email.clone(),
            contact_number: record.contact_number.clone(),
            sender_email: record.sender_email.clone(),
            email_provider: record.email_provider.clone(),
            sender_name: record.sender_name.clone(),
            reply_to_email: record.reply_to_email.clone(),
            email_notifications_enabled: record.email_notifications_enabled,
            smtp_host: record.smtp_host.clone(),
            smtp_port: record.smtp_port,
            smtp_username: record.smtp_username.clone(),
            smtp_password: String::new(),
            website: record.website.clone(),
            maps_url: record.maps_url.clone(),
            address: record.address.clone(),
            city: record.city.clone(),
            zipcode: record.zipcode.clone(),
            country: record.country.clone(),
            instagram: record.instagram.clone(),
            maintenance_mode: record.maintenance_mode,
            maintenance_notice: record.maintenance_notice.clone(),
            addons_enabled: record.addons_enabled,
            enable_reviews: record.enable_reviews,
            enable_wishlist: record.enable_wishlist,
            enable_newsletter_signup: record.enable_newsletter_signup,
            about_content: record.about_content.clone(),
            footer_sub_text: record.footer_sub_text.clone(),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct CustomDomain {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub domain: String,
    pub status: String,
    pub verification_token: String,
    pub ssl_status: String,
    pub verified_at: Option<NaiveDateTime>,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone)]
pub enum ConfigError {
    NotFound,
    Other(String),
}

impl std::fmt::Display for ConfigError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotFound => formatter.write_str("config not found"),
            Self::Other(message) => formatter.write_str(message),
        }
    }
}

impl std::error::Error for ConfigError {}

#[derive(Debug, Clone)]
pub enum DomainError {
    NotFound,
    InvalidToken,
    DnsVerificationFailed,
    Conflict,
    InvalidDomain,
    Other(String),
}

impl std::fmt::Display for DomainError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotFound => formatter.write_str("custom domain not found"),
            Self::InvalidToken => formatter.write_str("invalid verification token"),
            Self::DnsVerificationFailed => {
                formatter.write_str("custom domain DNS verification failed")
            }
            Self::Conflict => {
                formatter.write_str("custom domain already belongs to another business")
            }
            Self::InvalidDomain => formatter.write_str("invalid custom domain"),
            Self::Other(message) => formatter.write_str(message),
        }
    }
}

impl std::error::Error for DomainError {}

pub fn is_duplicate_error(error: &sqlx::Error) -> bool {
    if let sqlx::Error::Database(database) = error {
        if database.code().as_deref() == Some("1062") {
            return true;
        }
        if database
            .message()
            .to_ascii_lowercase()
            .contains("duplicate entry")
        {
            return true;
        }
    }
    false
}
