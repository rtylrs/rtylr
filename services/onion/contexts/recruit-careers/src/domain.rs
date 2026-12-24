use chrono::{Datelike, NaiveDate, NaiveDateTime};
use sha2::{Digest, Sha256};

#[derive(Debug, Clone)]
pub struct Error(pub String);
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for Error {}
impl From<sqlx::Error> for Error {
    fn from(value: sqlx::Error) -> Self {
        Self(value.to_string())
    }
}
impl From<String> for Error {
    fn from(value: String) -> Self {
        Self(value)
    }
}
impl From<&str> for Error {
    fn from(value: &str) -> Self {
        Self(value.to_string())
    }
}

pub type AppResult<T> = std::result::Result<T, Error>;

pub const ERR_NOT_FOUND: &str = "not found";
pub const ERR_CAREER_LIVE: &str = "posting is live";
pub const ERR_CUSTOMIZATION_CONFLICT: &str = "customization already belongs to another business";
pub const ERR_INVALID_SUBMISSION_ANSWERS: &str = "invalid application answers";
pub const ERR_REQUIRED_ANSWER_MISSING: &str = "required application answer missing";
pub const ERR_STORAGE_CONFIGURED: &str = "s3 storage is not configured";

pub fn zero_time() -> NaiveDateTime {
    NaiveDate::from_ymd_opt(1, 1, 1)
        .and_then(|date| date.and_hms_opt(0, 0, 0))
        .expect("valid zero timestamp")
}

pub fn format_time_seconds(value: NaiveDateTime) -> String {
    if value == zero_time() {
        return "0001-01-01T00:00:00Z".to_string();
    }
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        value.year(),
        value.month(),
        value.day(),
        value.hour(),
        value.minute(),
        value.second()
    )
}

use chrono::Timelike;

pub fn slugify(value: &str) -> String {
    let source = value;
    let mut lowered = value.trim().to_lowercase();
    lowered = lowered.replace(' ', "-");
    let mut out = String::new();
    let mut last_dash = false;
    for ch in lowered.chars() {
        if ch.is_ascii_lowercase() || ch.is_ascii_digit() {
            out.push(ch);
            last_dash = false;
        } else if ch == '-' {
            if !last_dash {
                out.push('-');
                last_dash = true;
            }
        }
    }
    let cleaned = out.trim_matches('-').to_string();
    if cleaned.is_empty() {
        let digest = Sha256::digest(source.as_bytes());
        let mut hex = String::with_capacity(16);
        for byte in &digest[..8] {
            hex.push_str(&format!("{byte:02x}"));
        }
        return format!("slug-{hex}");
    }
    cleaned
}

#[derive(Debug, Clone, Default)]
pub struct RecruitCareer {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub slug: String,
    pub title: String,
    pub department: String,
    pub location: String,
    pub employment_type: String,
    pub work_mode: String,
    pub seniority: String,
    pub details: String,
    pub requirements: String,
    pub salary_min_cents: i64,
    pub salary_max_cents: i64,
    pub salary_currency: String,
    pub is_published: bool,
    pub is_active: bool,
    pub created_at: NaiveDateTime,
    pub updated_at: NaiveDateTime,
}

impl RecruitCareer {
    pub fn salary_min(&self) -> f64 {
        self.salary_min_cents as f64 / 100.0
    }
    pub fn salary_max(&self) -> f64 {
        self.salary_max_cents as f64 / 100.0
    }
}

#[derive(Debug, Clone, Default)]
pub struct RecruitCareerInput {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub slug: String,
    pub title: String,
    pub department: String,
    pub location: String,
    pub employment_type: String,
    pub work_mode: String,
    pub seniority: String,
    pub details: String,
    pub requirements: String,
    pub salary_min_cents: i64,
    pub salary_max_cents: i64,
    pub salary_currency: String,
    pub is_published: bool,
    pub draft_only: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Customization {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub slug: String,
    pub brand_name: String,
    pub tagline: String,
    pub about_blurb: String,
    pub logo_url: String,
    pub primary_color: String,
    pub accent_color: String,
    pub bg_color: String,
    pub text_color: String,
    pub muted_text_color: String,
    pub font_pairing: String,
    pub hero_image_url: String,
    pub favicon_url: String,
    pub template: String,
    pub header_html: String,
    pub meta_title: String,
    pub meta_description: String,
    pub privacy_url: String,
    pub terms_url: String,
    pub ga_measurement_id: String,
    pub meta_pixel_id: String,
    pub require_consent: bool,
    pub notification_email: String,
    pub email_notifications: bool,
    pub created_at: NaiveDateTime,
    pub updated_at: NaiveDateTime,
}

#[derive(Debug, Clone, Default)]
pub struct CustomizationInput {
    pub owner_id: i64,
    pub business_id: i64,
    pub slug: String,
    pub brand_name: String,
    pub tagline: String,
    pub about_blurb: String,
    pub logo_url: String,
    pub primary_color: String,
    pub accent_color: String,
    pub bg_color: String,
    pub text_color: String,
    pub muted_text_color: String,
    pub font_pairing: String,
    pub hero_image_url: String,
    pub favicon_url: String,
    pub template: String,
    pub header_html: String,
    pub meta_title: String,
    pub meta_description: String,
    pub privacy_url: String,
    pub terms_url: String,
    pub ga_measurement_id: String,
    pub meta_pixel_id: String,
    pub require_consent: bool,
    pub notification_email: String,
    pub email_notifications: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Submission {
    pub id: i64,
    pub career_id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub candidate_name: String,
    pub email: String,
    pub phone: String,
    pub resume_url: String,
    pub cover_letter: String,
    pub status: String,
    pub answers_json: String,
    pub created_at: NaiveDateTime,
    pub updated_at: NaiveDateTime,
    pub career_title: String,
}

#[derive(Debug, Clone, Default)]
pub struct SubmissionInput {
    pub career_id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub candidate_name: String,
    pub email: String,
    pub phone: String,
    pub resume_url: String,
    pub cover_letter: String,
    pub answers_json: String,
}

pub const SUBMISSION_STATUSES: &[&str] = &[
    "new",
    "reviewed",
    "interviewing",
    "offered",
    "hired",
    "rejected",
];

pub fn is_valid_submission_status(status: &str) -> bool {
    SUBMISSION_STATUSES.contains(&status)
}

#[derive(Debug, Clone, Default)]
pub struct FormField {
    pub id: i64,
    pub career_id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub kind: String,
    pub label: String,
    pub placeholder: String,
    pub required: bool,
    pub options_json: String,
    pub position: i32,
    pub created_at: NaiveDateTime,
    pub updated_at: NaiveDateTime,
}

#[derive(Debug, Clone, Default)]
pub struct FormFieldInput {
    pub id: i64,
    pub career_id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub kind: String,
    pub label: String,
    pub placeholder: String,
    pub required: bool,
    pub options_json: String,
    pub position: i32,
    pub draft_only: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Section {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub kind: String,
    pub title: String,
    pub body: String,
    pub media_url: String,
    pub items_json: String,
    pub position: i32,
    pub enabled: bool,
    pub created_at: NaiveDateTime,
    pub updated_at: NaiveDateTime,
}

#[derive(Debug, Clone, Default)]
pub struct SectionInput {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub kind: String,
    pub title: String,
    pub body: String,
    pub media_url: String,
    pub items_json: String,
    pub position: i32,
    pub enabled: bool,
}

#[derive(Debug, Clone, Default)]
pub struct ApplicationNotice {
    pub business_id: i64,
    pub submission_id: i64,
    pub career_title: String,
    pub candidate_name: String,
}

#[derive(Debug, Clone, Default)]
pub struct ApplicationInput {
    pub job_id: i64,
    pub name: String,
    pub email: String,
    pub phone: String,
    pub work_history: String,
    pub education: String,
    pub experience_summary: String,
    pub cover_letter: String,
    pub cv_key: String,
}

pub fn truncate_runes(value: &str, max: usize) -> String {
    value.chars().take(max).collect()
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct LegacyCareer {
    pub id: i64,
    pub title: String,
    pub department: String,
    pub location: String,
    pub employment_type: String,
    pub work_mode: String,
    pub seniority: String,
    pub details: String,
    pub is_active: bool,
}
