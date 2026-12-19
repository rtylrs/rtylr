#[derive(Debug, Clone, Default)]
pub struct LeadInput {
    pub name: String,
    pub email: String,
    pub phone: String,
    pub company: String,
    pub service: String,
    pub project: String,
    pub budget: String,
    pub source: String,
}

#[derive(Debug, Clone, Default)]
pub struct SubscriberInput {
    pub email: String,
    pub source: String,
    pub post_slug: String,
    pub post_title: String,
    pub post_category: String,
    pub language: String,
}

pub const ALLOWED_NEWSLETTER_SOURCES: &[&str] = &[
    "intel_drop",
    "report_banner",
    "article_pdf_mid",
    "article_pdf_end",
];

pub fn is_allowed_newsletter_source(value: &str) -> bool {
    ALLOWED_NEWSLETTER_SOURCES.contains(&value)
}

pub fn is_allowed_language(value: &str) -> bool {
    value == "en" || value == "ar"
}
