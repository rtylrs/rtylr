use chrono::NaiveDateTime;
use regex::Regex;
use std::sync::LazyLock;

#[derive(Debug, Clone)]
pub enum AppError {
    AdminNotFound,
    AdminExists,
    InvalidCredentials,
    InvalidInput(&'static str),
    ApplicationNotFound,
    CareerNotFound,
    Other(String),
}

impl std::fmt::Display for AppError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::AdminNotFound => f.write_str("voxhire admin not found"),
            Self::AdminExists => f.write_str("voxhire admin already exists"),
            Self::InvalidCredentials => f.write_str("invalid voxhire admin credentials"),
            Self::InvalidInput(message) => f.write_str(message),
            Self::ApplicationNotFound => f.write_str("voxhire application not found"),
            Self::CareerNotFound => f.write_str("voxhire career not found"),
            Self::Other(message) => f.write_str(message),
        }
    }
}
impl std::error::Error for AppError {}
impl From<sqlx::Error> for AppError {
    fn from(value: sqlx::Error) -> Self {
        Self::Other(value.to_string())
    }
}

pub type AppResult<T> = std::result::Result<T, AppError>;

#[derive(Debug, Clone, Default)]
pub struct Admin {
    pub id: i64,
    pub email: String,
    pub name: String,
    pub password_hash: String,
    pub created_at: NaiveDateTime,
}

#[derive(Debug, Clone, Default)]
pub struct Opening {
    pub id: i64,
    pub slug: String,
    pub title: String,
    pub department: String,
    pub location: String,
    pub employment_type: String,
    pub work_mode: String,
    pub seniority: String,
    pub details: String,
    pub salary_min: f64,
    pub salary_max: f64,
    pub salary_currency: String,
    pub is_active: bool,
    pub new_count: i64,
    pub total_count: i64,
}

#[derive(Debug, Clone, Default)]
pub struct OpeningPage {
    pub openings: Vec<Opening>,
    pub total: i64,
    pub limit: i32,
    pub offset: i32,
}

#[derive(Debug, Clone, Default)]
pub struct CareerInput {
    pub id: i64,
    pub title: String,
    pub department: String,
    pub location: String,
    pub employment_type: String,
    pub work_mode: String,
    pub seniority: String,
    pub details: String,
    pub salary_min: f64,
    pub salary_max: f64,
    pub salary_currency: String,
}

#[derive(Debug, Clone, Default)]
pub struct Application {
    pub id: i64,
    pub job_id: i64,
    pub name: String,
    pub email: String,
    pub phone: String,
    pub location: String,
    pub salary_expectation: f64,
    pub salary_currency: String,
    pub status: String,
    pub work_history: String,
    pub education: String,
    pub experience_summary: String,
    pub cover_letter: String,
    pub has_cv: bool,
    pub cv_processing_status: String,
    pub cv_processing_error: String,
    pub cv_summary: String,
    pub cv_search_excerpt: String,
    pub cv_profile: CVProfile,
    pub match_signal: MatchSignal,
    pub cv_processed_at: Option<NaiveDateTime>,
    pub review_rating: i32,
    pub review_notes: String,
    pub next_step: String,
    pub reviewed_at: Option<NaiveDateTime>,
    pub created_at: NaiveDateTime,
}

#[derive(Debug, Clone, Default)]
pub struct MatchSignal {
    pub score: i32,
    pub label: String,
    pub summary: String,
    pub strengths: Vec<String>,
    pub risks: Vec<String>,
    pub matched_terms: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub struct ApplicationReviewInput {
    pub status: String,
    pub review_rating: i32,
    pub review_notes: String,
    pub next_step: String,
}

#[derive(Debug, Clone, Default)]
pub struct ApplicationFilter {
    pub job_id: i64,
    pub sort: String,
    pub location: String,
    pub query: String,
    pub limit: i32,
    pub offset: i32,
}

#[derive(Debug, Clone, Default)]
pub struct Analytics {
    pub totals: AnalyticsTotals,
    pub applications_by_status: Vec<AnalyticsBucket>,
    pub cv_status_mix: Vec<AnalyticsBucket>,
    pub task_status_mix: Vec<AnalyticsBucket>,
    pub profile_functions: Vec<AnalyticsBucket>,
    pub lead_service_mix: Vec<AnalyticsBucket>,
    pub lead_timeline_mix: Vec<AnalyticsBucket>,
    pub recent_days: Vec<AnalyticsDay>,
    pub top_openings: Vec<AnalyticsOpening>,
    pub recent_activity: Vec<AnalyticsActivity>,
}

#[derive(Debug, Clone, Default)]
pub struct AnalyticsTotals {
    pub open_jobs: i64,
    pub closed_jobs: i64,
    pub applications_total: i64,
    pub applications_7d: i64,
    pub applications_30d: i64,
    pub new_applications: i64,
    pub leads_total: i64,
    pub leads_7d: i64,
    pub leads_30d: i64,
    pub admins_total: i64,
    pub talent_pool_total: i64,
    pub talent_pool_7d: i64,
    pub talent_pool_30d: i64,
    pub cv_processed_total: i64,
    pub cv_pending_total: i64,
    pub cv_error_total: i64,
    pub cv_rate: f64,
    pub avg_salary_expectation: f64,
    pub open_tasks: i64,
    pub overdue_tasks: i64,
    pub shortlists_total: i64,
    pub shortlisted_candidates: i64,
}

#[derive(Debug, Clone, Default)]
pub struct AnalyticsBucket {
    pub key: String,
    pub count: i64,
}

#[derive(Debug, Clone, Default)]
pub struct AnalyticsDay {
    pub date: String,
    pub applications: i64,
    pub leads: i64,
}

#[derive(Debug, Clone, Default)]
pub struct AnalyticsOpening {
    pub id: i64,
    pub title: String,
    pub is_active: bool,
    pub total_count: i64,
    pub new_count: i64,
    pub recent_count: i64,
    pub last_application_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct AnalyticsActivity {
    pub kind: String,
    pub id: i64,
    pub primary: String,
    pub secondary: String,
    pub meta: String,
    pub created_at: NaiveDateTime,
}

#[derive(Debug, Clone, Default)]
pub struct Lead {
    pub id: i64,
    pub company_name: String,
    pub contact_name: String,
    pub contact_title: String,
    pub work_email: String,
    pub phone: String,
    pub role: String,
    pub headcount: String,
    pub timeline: String,
    pub service: String,
    pub message: String,
    pub agency_opt_in: bool,
    pub status: String,
    pub created_at: NaiveDateTime,
}

#[derive(Debug, Clone, Default)]
pub struct CareerApplicationInput {
    pub job_id: i64,
    pub name: String,
    pub email: String,
    pub phone: String,
    pub location: String,
    pub salary_expectation: f64,
    pub work_history: String,
    pub education: String,
    pub experience_summary: String,
    pub cover_letter: String,
    pub cv_key: String,
    pub cv_upload_failed: bool,
    pub cv_upload_error: String,
}

#[derive(Debug, Clone, Default)]
pub struct CVProfile {
    pub skills: Vec<String>,
    pub functions: Vec<String>,
    pub industries: Vec<String>,
    pub role_titles: Vec<String>,
    pub seniority: String,
    pub years_experience: String,
    pub education: Vec<String>,
    pub languages: Vec<String>,
    pub certifications: Vec<String>,
    pub locations: Vec<String>,
    pub availability: String,
    pub salary_signals: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub struct CandidateFilter {
    pub query: String,
    pub source: String,
    pub cv_status: String,
    pub limit: i32,
    pub offset: i32,
}

#[derive(Debug, Clone, Default)]
pub struct Candidate {
    pub source: String,
    pub id: i64,
    pub application_id: i64,
    pub job_id: i64,
    pub opening_title: String,
    pub name: String,
    pub email: String,
    pub phone: String,
    pub location: String,
    pub track: String,
    pub current_role: String,
    pub desired_roles: String,
    pub status: String,
    pub cv_processing_status: String,
    pub cv_processing_error: String,
    pub cv_summary: String,
    pub cv_search_excerpt: String,
    pub cv_profile: CVProfile,
    pub match_signal: MatchSignal,
    pub created_at: NaiveDateTime,
    pub cv_processed_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct CVJob {
    pub source: String,
    pub id: i64,
    pub name: String,
    pub email: String,
    pub role: String,
    pub cv_key: String,
    pub cv_processing_status: String,
    pub cv_processing_error: String,
    pub cv_summary: String,
    pub cv_profile: CVProfile,
    pub created_at: NaiveDateTime,
    pub cv_processed_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct Task {
    pub id: i64,
    pub application_id: i64,
    pub job_id: i64,
    pub opening_title: String,
    pub candidate_name: String,
    pub candidate_email: String,
    pub title: String,
    pub status: String,
    pub due_at: Option<NaiveDateTime>,
    pub completed_at: Option<NaiveDateTime>,
    pub created_at: NaiveDateTime,
}

#[derive(Debug, Clone, Default)]
pub struct TaskInput {
    pub id: i64,
    pub application_id: i64,
    pub title: String,
    pub status: String,
    pub due_at: Option<NaiveDateTime>,
    pub due_at_set: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Shortlist {
    pub id: i64,
    pub job_id: i64,
    pub job_title: String,
    pub name: String,
    pub status: String,
    pub notes: String,
    pub items: Vec<ShortlistItem>,
    pub created_at: NaiveDateTime,
    pub updated_at: NaiveDateTime,
}

#[derive(Debug, Clone, Default)]
pub struct ShortlistItem {
    pub id: i64,
    pub shortlist_id: i64,
    pub application_id: i64,
    pub candidate_name: String,
    pub candidate_email: String,
    pub status: String,
    pub rank: i32,
    pub notes: String,
    pub cv_profile: CVProfile,
    pub match_signal: MatchSignal,
    pub created_at: NaiveDateTime,
}

#[derive(Debug, Clone, Default)]
pub struct ShortlistInput {
    pub id: i64,
    pub job_id: i64,
    pub name: String,
    pub status: String,
    pub notes: String,
}

#[derive(Debug, Clone, Default)]
pub struct ShortlistItemInput {
    pub shortlist_id: i64,
    pub application_id: i64,
    pub rank: i32,
    pub notes: String,
}

#[derive(Debug, Clone, Default)]
pub struct TimelineEvent {
    pub kind: String,
    pub title: String,
    pub detail: String,
    pub created_at: NaiveDateTime,
}

#[derive(Debug, Clone, Default)]
pub struct CompanyLeadInput {
    pub company_name: String,
    pub contact_name: String,
    pub contact_title: String,
    pub work_email: String,
    pub phone: String,
    pub role: String,
    pub headcount: String,
    pub timeline: String,
    pub service: String,
    pub message: String,
    pub agency_opt_in: bool,
}

#[derive(Debug, Clone, Default)]
pub struct TalentApplicationInput {
    pub full_name: String,
    pub email: String,
    pub phone: String,
    pub country_of_residence: String,
    pub nationality: String,
    pub track: String,
    pub years_experience: String,
    pub notice_period: String,
    pub open_to: String,
    pub current_role: String,
    pub desired_roles: String,
    pub salary_expectation: String,
    pub work_authorization: String,
    pub work_history: String,
    pub education: String,
    pub linkedin_url: String,
    pub portfolio_url: String,
    pub pitch: String,
    pub consent: bool,
    pub cv_key: String,
    pub cv_upload_failed: bool,
    pub cv_upload_error: String,
}

#[derive(Debug, Clone, Default)]
pub struct CVProcessingTarget {
    pub source: String,
    pub id: i64,
    pub cv_key: String,
}

#[derive(Debug, Clone, Default)]
pub struct CVProcessingResult {
    pub source: String,
    pub id: i64,
    pub status: String,
    pub extracted_text: String,
    pub summary: String,
    pub profile: CVProfile,
    pub error: String,
}

pub fn zero_time() -> NaiveDateTime {
    chrono::NaiveDate::from_ymd_opt(1, 1, 1)
        .and_then(|date| date.and_hms_opt(0, 0, 0))
        .expect("valid zero timestamp")
}

pub fn go_time_string(value: NaiveDateTime) -> String {
    use chrono::{Datelike, Timelike};
    if value == zero_time() {
        return "0001-01-01T00:00:00Z".to_string();
    }
    let base = format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
        value.year(),
        value.month(),
        value.day(),
        value.hour(),
        value.minute(),
        value.second()
    );
    let nanos = value.nanosecond();
    if nanos == 0 {
        format!("{base}Z")
    } else {
        let fraction = format!("{nanos:09}");
        format!("{base}.{}Z", fraction.trim_end_matches('0'))
    }
}

pub fn slugify_track(value: &str) -> String {
    let s = value.trim().to_lowercase();
    if s.is_empty() {
        return String::new();
    }
    let mut out = String::new();
    let mut prev_hyphen = false;
    for ch in s.chars() {
        match ch {
            'a'..='z' | '0'..='9' => {
                out.push(ch);
                prev_hyphen = false;
            }
            ' ' | '-' | '/' | '_' => {
                if !prev_hyphen && !out.is_empty() {
                    out.push('-');
                    prev_hyphen = true;
                }
            }
            _ => {}
        }
    }
    out.trim_end_matches('-').to_string()
}

pub fn cv_object_name(filename: &str) -> String {
    let name = onion_platform::storage::sanitize_object_key(filename);
    if name.len() <= 120 {
        return name;
    }
    let ext = std::path::Path::new(&name)
        .extension()
        .and_then(|value| value.to_str())
        .map(|value| format!(".{value}"))
        .filter(|value| value.len() <= 10)
        .unwrap_or_default();
    let suffix_len = ext.len();
    let prefix_len = 120usize.saturating_sub(suffix_len);
    format!("{}{}", &name[..prefix_len.min(name.len())], ext)
}

pub fn truncate_runes(value: &str, max: usize) -> String {
    value.chars().take(max).collect()
}

pub fn parse_salary_expectation(raw: &str) -> std::result::Result<f64, ()> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(0.0);
    }
    let parsed = trimmed.parse::<f64>();
    let value = match parsed {
        Ok(value) => value,
        Err(error) => {
            let text = error.to_string();
            if text.contains("too large") || text.contains("too small") || text.contains("infinite")
            {
                return Err(());
            }
            return Ok(0.0);
        }
    };
    if !value.is_finite() || value.abs() > 9_999_999_999.99 {
        return Err(());
    }
    Ok(value)
}

pub fn talent_field_too_long(input: &TalentApplicationInput) -> Option<(&'static str, i64)> {
    let fields: [(&'static str, &str, bool, i64); 18] = [
        ("fullName", &input.full_name, false, 255),
        ("email", &input.email, false, 255),
        ("phone", &input.phone, false, 64),
        (
            "countryOfResidence",
            &input.country_of_residence,
            false,
            128,
        ),
        ("nationality", &input.nationality, false, 128),
        ("track", &input.track, false, 64),
        ("yearsExperience", &input.years_experience, false, 32),
        ("noticePeriod", &input.notice_period, false, 32),
        ("openTo", &input.open_to, false, 255),
        ("currentRole", &input.current_role, false, 255),
        ("desiredRoles", &input.desired_roles, true, 65535),
        ("salaryExpectation", &input.salary_expectation, false, 128),
        ("workAuthorization", &input.work_authorization, false, 255),
        ("workHistory", &input.work_history, true, 65535),
        ("education", &input.education, true, 65535),
        ("linkedinUrl", &input.linkedin_url, false, 512),
        ("portfolioUrl", &input.portfolio_url, false, 512),
        ("pitch", &input.pitch, true, 65535),
    ];
    for (name, value, bytes, max) in fields {
        let size = if bytes {
            value.len() as i64
        } else {
            value.chars().count() as i64
        };
        if size > max {
            return Some((name, max));
        }
    }
    None
}

pub fn career_field_too_long(input: &CareerApplicationInput) -> Option<(&'static str, i64)> {
    let fields: [(&'static str, &str, bool, i64); 8] = [
        ("name", &input.name, false, 255),
        ("email", &input.email, false, 255),
        ("phone", &input.phone, false, 100),
        ("location", &input.location, false, 160),
        ("work_history", &input.work_history, true, 65535),
        ("education", &input.education, true, 65535),
        ("experience_summary", &input.experience_summary, true, 65535),
        ("cover_letter", &input.cover_letter, true, 65535),
    ];
    for (name, value, bytes, max) in fields {
        let size = if bytes {
            value.len() as i64
        } else {
            value.chars().count() as i64
        };
        if size > max {
            return Some((name, max));
        }
    }
    None
}

pub fn search_terms(query: &str) -> Vec<String> {
    let mut terms = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for part in query.split(|ch| matches!(ch, ',' | ';' | '\n' | '\t' | ' ')) {
        let trimmed = part.trim();
        if trimmed.is_empty() {
            continue;
        }
        let key = trimmed.to_lowercase();
        if seen.insert(key) {
            terms.push(trimmed.to_string());
        }
    }
    terms
}

pub fn search_excerpt(text: &str, query: &str, radius: usize) -> String {
    let clean = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let query = query.trim();
    if clean.is_empty() || query.is_empty() {
        return String::new();
    }
    let lower_clean = clean.to_lowercase();
    let lower_query = query.to_lowercase();
    let Some(byte_index) = lower_clean.find(&lower_query) else {
        return String::new();
    };
    let chars: Vec<char> = clean.chars().collect();
    let prefix_chars = clean[..byte_index.min(clean.len())].chars().count();
    let match_chars = query.chars().count();
    let start = prefix_chars.saturating_sub(radius);
    let end = (prefix_chars + match_chars + radius).min(chars.len());
    if start >= chars.len() || start >= end {
        return String::new();
    }
    let mut excerpt: String = chars[start..end].iter().collect();
    if start > 0 {
        excerpt = format!("...{excerpt}");
    }
    if end < chars.len() {
        excerpt.push_str("...");
    }
    excerpt
}

pub fn cv_search_excerpt(query: &str, summary: &str, extracted: &str) -> String {
    let excerpt = search_excerpt(summary, query, 90);
    if !excerpt.is_empty() {
        return excerpt;
    }
    let excerpt = search_excerpt(extracted, query, 90);
    if !excerpt.is_empty() {
        return excerpt;
    }
    for term in search_terms(query) {
        let excerpt = search_excerpt(summary, &term, 90);
        if !excerpt.is_empty() {
            return excerpt;
        }
        let excerpt = search_excerpt(extracted, &term, 90);
        if !excerpt.is_empty() {
            return excerpt;
        }
    }
    String::new()
}

// ── matching ─────────────────────────────────────────────────────────

static MATCH_TOKEN_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[a-z0-9]+").expect("valid token regex"));

pub fn enrich_application_matches(apps: &mut [Application], opening: Option<&Opening>) {
    for app in apps {
        app.match_signal = score_application(opening, app);
    }
}

pub fn enrich_candidate_matches(candidates: &mut [Candidate]) {
    for candidate in candidates {
        candidate.match_signal = score_candidate(candidate);
    }
}

pub fn enrich_shortlist_matches(shortlists: &mut [Shortlist]) {
    for shortlist in shortlists {
        let job_title = shortlist.job_title.clone();
        for item in &mut shortlist.items {
            item.match_signal = score_shortlist_item(&job_title, item);
        }
    }
}

fn score_application(opening: Option<&Opening>, app: &Application) -> MatchSignal {
    let mut score = 30;
    let mut strengths: Vec<String> = Vec::new();
    let mut risks: Vec<String> = Vec::new();
    let mut matched: Vec<String> = Vec::new();
    let role_text = opening
        .map(|opening| {
            [
                opening.title.as_str(),
                opening.department.as_str(),
                opening.location.as_str(),
                opening.work_mode.as_str(),
                opening.seniority.as_str(),
                opening.details.as_str(),
            ]
            .join(" ")
        })
        .unwrap_or_default();
    let candidate_text = [
        app.name.as_str(),
        app.location.as_str(),
        app.experience_summary.as_str(),
        app.work_history.as_str(),
        app.education.as_str(),
        app.cover_letter.as_str(),
        app.cv_summary.as_str(),
        &app.cv_profile.skills.join(" "),
        &app.cv_profile.functions.join(" "),
        &app.cv_profile.industries.join(" "),
        &app.cv_profile.role_titles.join(" "),
        app.cv_profile.seniority.as_str(),
        app.cv_profile.years_experience.as_str(),
    ]
    .join(" ");
    let role_tokens = important_tokens(&role_text);
    let candidate_tokens = token_set(&candidate_text);
    for token in role_tokens {
        if candidate_tokens.contains(&token) {
            matched.push(token);
        }
    }
    match matched.len() {
        8.. => {
            score += 28;
            strengths.push("Strong overlap with the role brief".into());
        }
        4..=7 => {
            score += 20;
            strengths.push("Useful overlap with the role brief".into());
        }
        2..=3 => {
            score += 12;
            strengths.push("Some role keywords match".into());
        }
        _ => risks.push("Limited obvious role overlap".into()),
    }
    if !app.cv_profile.functions.is_empty() {
        score += 10;
        strengths.push("CV function extracted".into());
    }
    if app.cv_profile.skills.len() >= 4 {
        score += 10;
        strengths.push("Several skills identified".into());
    } else if !app.cv_profile.skills.is_empty() {
        score += 5;
    }
    if !app.cv_profile.seniority.is_empty() {
        score += 6;
        strengths.push("Seniority signal present".into());
    }
    if !app.cv_profile.years_experience.is_empty() {
        score += 6;
        strengths.push(app.cv_profile.years_experience.clone());
    }
    if let Some(opening) = opening {
        if !app.location.is_empty()
            && !opening.location.is_empty()
            && location_matches(&app.location, &opening.location)
        {
            score += 8;
            strengths.push("Location aligns".into());
        }
    }
    if let Some(opening) = opening {
        if opening.salary_max > 0.0 && app.salary_expectation > 0.0 {
            if app.salary_expectation <= opening.salary_max {
                score += 8;
                strengths.push("Salary expectation is in range".into());
            } else {
                score -= 8;
                risks.push("Salary expectation is above range".into());
            }
        }
    }
    match app.cv_processing_status.as_str() {
        "processed" => score += 6,
        "error" => {
            score -= 12;
            risks.push("CV extraction failed".into());
        }
        _ => {
            score -= 5;
            risks.push("CV extraction still pending".into());
        }
    }
    if app.review_rating >= 4 {
        score += 10;
        strengths.push("Recruiter rated strong".into());
    } else if (1..=2).contains(&app.review_rating) {
        score -= 10;
        risks.push("Recruiter rating is low".into());
    }
    build_signal(score, strengths, risks, matched)
}

fn score_candidate(candidate: &Candidate) -> MatchSignal {
    let mut score = 25;
    let mut strengths: Vec<String> = Vec::new();
    let mut risks: Vec<String> = Vec::new();
    let mut matched: Vec<String> = Vec::new();
    if candidate.source == "career" && !candidate.opening_title.is_empty() {
        let role_tokens = important_tokens(&candidate.opening_title);
        let candidate_tokens = token_set(
            &[
                candidate.current_role.as_str(),
                candidate.desired_roles.as_str(),
                candidate.track.as_str(),
                candidate.cv_summary.as_str(),
                &candidate.cv_profile.skills.join(" "),
                &candidate.cv_profile.functions.join(" "),
                &candidate.cv_profile.role_titles.join(" "),
            ]
            .join(" "),
        );
        for token in role_tokens {
            if candidate_tokens.contains(&token) {
                matched.push(token);
            }
        }
        score += matched.len() as i32 * 6;
    }
    if !candidate.cv_profile.functions.is_empty() {
        score += 14;
        strengths.push("Function identified".into());
    }
    if candidate.cv_profile.skills.len() >= 5 {
        score += 18;
        strengths.push("Deep skill profile".into());
    } else if !candidate.cv_profile.skills.is_empty() {
        score += 9;
        strengths.push("Skills identified".into());
    }
    if !candidate.cv_profile.seniority.is_empty() {
        score += 8;
        strengths.push(candidate.cv_profile.seniority.clone());
    }
    match candidate.cv_processing_status.as_str() {
        "processed" => score += 10,
        "error" => {
            score -= 15;
            risks.push("CV extraction failed".into());
        }
        _ => {
            score -= 6;
            risks.push("CV extraction pending".into());
        }
    }
    if candidate.status == "rejected" {
        score -= 20;
        risks.push("Previously rejected".into());
    }
    build_signal(score, strengths, risks, matched)
}

fn score_shortlist_item(job_title: &str, item: &ShortlistItem) -> MatchSignal {
    let mut score = 35;
    let mut strengths: Vec<String> = Vec::new();
    let mut risks: Vec<String> = Vec::new();
    let mut matched: Vec<String> = Vec::new();
    let candidate_tokens = token_set(
        &[
            item.cv_profile.skills.join(" "),
            item.cv_profile.functions.join(" "),
            item.cv_profile.role_titles.join(" "),
            item.cv_profile.seniority.clone(),
        ]
        .join(" "),
    );
    for token in important_tokens(job_title) {
        if candidate_tokens.contains(&token) {
            matched.push(token);
        }
    }
    score += matched.len() as i32 * 7;
    if !item.cv_profile.skills.is_empty() {
        score += 10;
        strengths.push("Profile ready".into());
    }
    if (1..=3).contains(&item.rank) {
        score += 10;
        strengths.push(format!("Ranked #{}", item.rank));
    }
    if item.status == "rejected" {
        score -= 20;
        risks.push("Rejected status".into());
    }
    build_signal(score, strengths, risks, matched)
}

fn build_signal(
    mut score: i32,
    strengths: Vec<String>,
    risks: Vec<String>,
    matched: Vec<String>,
) -> MatchSignal {
    score = score.clamp(0, 100);
    let label = if score >= 78 {
        "Strong match"
    } else if score >= 58 {
        "Possible match"
    } else if score < 40 {
        "Weak signal"
    } else {
        "Needs review"
    };
    let mut matched = unique_strings(matched);
    matched.truncate(8);
    let strengths = unique_strings(strengths);
    let risks = unique_strings(risks);
    let mut summary = label.to_string();
    if let Some(first) = strengths.first() {
        summary = format!("{label}: {first}");
    }
    MatchSignal {
        score,
        label: label.to_string(),
        summary,
        strengths: strengths.into_iter().take(4).collect(),
        risks: risks.into_iter().take(3).collect(),
        matched_terms: matched,
    }
}

fn important_tokens(text: &str) -> Vec<String> {
    let lower = text.to_lowercase();
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for token in MATCH_TOKEN_RE.find_iter(&lower) {
        let token = token.as_str();
        if token.len() < 3 || is_stop_word(token) {
            continue;
        }
        if seen.insert(token.to_string()) {
            out.push(token.to_string());
        }
    }
    out.sort();
    out.truncate(24);
    out
}

fn token_set(text: &str) -> std::collections::HashSet<String> {
    let lower = text.to_lowercase();
    let mut set = std::collections::HashSet::new();
    for token in MATCH_TOKEN_RE.find_iter(&lower) {
        let token = token.as_str();
        if token.len() >= 3 && !is_stop_word(token) {
            set.insert(token.to_string());
        }
    }
    set
}

fn is_stop_word(token: &str) -> bool {
    matches!(
        token,
        "and"
            | "are"
            | "for"
            | "from"
            | "has"
            | "have"
            | "into"
            | "our"
            | "the"
            | "this"
            | "that"
            | "with"
            | "your"
            | "you"
            | "role"
            | "team"
            | "work"
            | "will"
            | "candidate"
            | "candidates"
            | "experience"
            | "years"
    )
}

fn location_matches(candidate: &str, role: &str) -> bool {
    let c = candidate.to_lowercase();
    let r = role.to_lowercase();
    if c.contains(&r) || r.contains(&c) {
        return true;
    }
    if c.contains("leban") && r.contains("leban") {
        return true;
    }
    if c.contains("remote") && r.contains("remote") {
        return true;
    }
    if c.contains("gcc") && (r.contains("gcc") || r.contains("gulf")) {
        return true;
    }
    false
}

fn unique_strings(values: Vec<String>) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for value in values {
        let trimmed = value.trim();
        if trimmed.is_empty() {
            continue;
        }
        let key = trimmed.to_lowercase();
        if seen.insert(key) {
            out.push(trimmed.to_string());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn salary_expectation_is_lenient_except_out_of_range() {
        assert_eq!(parse_salary_expectation("").unwrap(), 0.0);
        assert_eq!(parse_salary_expectation("2500").unwrap(), 2500.0);
        assert_eq!(parse_salary_expectation("not a number").unwrap(), 0.0);
        assert!(parse_salary_expectation("1e20").is_err());
        assert!(parse_salary_expectation("NaN").is_err());
    }

    #[test]
    fn cv_object_name_caps_length_and_keeps_extension() {
        let long = format!("{}.docx", "a".repeat(300));
        let name = cv_object_name(&long);
        assert_eq!(name.len(), 120);
        assert!(name.ends_with(".docx"));
        assert_eq!(cv_object_name("My CV.pdf"), "my-cv.pdf");
    }

    #[test]
    fn track_slugify_matches_go_rules() {
        assert_eq!(slugify_track("Backend Engineering"), "backend-engineering");
        assert_eq!(slugify_track("Sales / Ops"), "sales-ops");
        assert_eq!(slugify_track(""), "");
    }
}
