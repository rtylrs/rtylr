use std::sync::Arc;
use std::time::Duration;

use jsonwebtoken::{encode, Algorithm, EncodingKey, Header};
use onion_platform::auth::JwtHelper;
use onion_platform::backplane::Backplane;
use onion_platform::email::Mailer;
use onion_platform::storage::{self, Storage};
use serde::{Deserialize, Serialize};

use crate::domain::*;
use crate::infrastructure::Repository;

const ADMIN_JWT_ISSUER: &str = "voxhire-admin";
const ADMIN_TOKEN_TTL_SECS: i64 = 7 * 24 * 60 * 60;
const CV_URL_TTL_SECS: u64 = 10 * 60;
const MIN_ADMIN_PASSWORD_LEN: usize = 6;
const NOTIFY_EMAILS: [&str; 3] = [
    "hire@voxire.com",
    "info@voxire.com",
    "amounehabed@gmail.com",
];

#[derive(Debug, Serialize, Deserialize)]
struct AdminClaims {
    admin_id: i64,
    #[serde(default)]
    email: String,
    iss: String,
    exp: i64,
}

#[derive(Debug, Clone, Default)]
pub struct AdminClaimsResult {
    pub admin_id: i64,
    pub email: String,
}

#[derive(Clone, Copy, PartialEq)]
enum SubmissionNotice {
    None,
    CvUploadFailed,
    NotSaved,
}

impl SubmissionNotice {
    fn for_saved(cv_upload_failed: bool) -> Self {
        if cv_upload_failed {
            Self::CvUploadFailed
        } else {
            Self::None
        }
    }
    fn subject_prefix(self) -> &'static str {
        match self {
            Self::CvUploadFailed => "[ACTION NEEDED: CV not stored] ",
            Self::NotSaved => "[ACTION NEEDED: application NOT saved] ",
            Self::None => "",
        }
    }
    fn banner_html(self) -> &'static str {
        match self {
            Self::CvUploadFailed => concat!(
                r#"<div style="margin:0 0 24px 0;padding:14px 16px;background:rgba(235,87,87,0.15);border-radius:8px;border-left:3px solid #eb5757;font-size:14px;line-height:1.6;color:#f0f0f6;">"#,
                "<strong>The CV could not be stored.</strong> The application is saved without it. Ask the applicant to send their CV by email or WhatsApp.</div>"
            ),
            Self::NotSaved => concat!(
                r#"<div style="margin:0 0 24px 0;padding:14px 16px;background:rgba(235,87,87,0.15);border-radius:8px;border-left:3px solid #eb5757;font-size:14px;line-height:1.6;color:#f0f0f6;">"#,
                "<strong>This application was NOT saved to the database.</strong> This email is the only record. The applicant was shown an error. Contact them and re-enter it by hand.</div>"
            ),
            Self::None => "",
        }
    }
}

pub struct Service {
    pub repo: Repository,
    pub mailer: Option<Arc<Mailer>>,
    pub jwt_secret: String,
    pub backplane: Option<Arc<Backplane>>,
}

impl Service {
    pub fn new(repo: Repository, jwt_secret: String) -> Self {
        Self {
            repo,
            mailer: None,
            jwt_secret,
            backplane: None,
        }
    }

    pub fn with_mailer(mut self, mailer: Arc<Mailer>) -> Self {
        self.mailer = Some(mailer);
        self
    }

    pub fn with_backplane(mut self, backplane: Arc<Backplane>) -> Self {
        self.backplane = Some(backplane);
        self
    }

    fn jwt_helper(&self) -> Result<JwtHelper, AppError> {
        if self.jwt_secret.is_empty() {
            return Err(AppError::Other("jwt secret not configured".into()));
        }
        Ok(JwtHelper::new(
            self.jwt_secret.clone(),
            ADMIN_JWT_ISSUER,
            Duration::from_secs(ADMIN_TOKEN_TTL_SECS as u64),
        ))
    }

    fn issue_admin_token(&self, admin: &Admin) -> Result<String, AppError> {
        if self.jwt_secret.is_empty() {
            return Err(AppError::Other("jwt secret not configured".into()));
        }
        let claims = AdminClaims {
            admin_id: admin.id,
            email: admin.email.clone(),
            iss: ADMIN_JWT_ISSUER.to_string(),
            exp: chrono::Utc::now().timestamp() + ADMIN_TOKEN_TTL_SECS,
        };
        encode(
            &Header::new(Algorithm::HS256),
            &claims,
            &EncodingKey::from_secret(self.jwt_secret.as_bytes()),
        )
        .map_err(|error| AppError::Other(error.to_string()))
    }

    pub fn validate_admin_token(&self, token: &str) -> Result<AdminClaimsResult, AppError> {
        let helper = self.jwt_helper()?;
        let value = helper
            .validate_token(token)
            .map_err(|_| AppError::InvalidCredentials)?;
        let admin_id = match value.get("admin_id") {
            Some(serde_json::Value::Number(number)) => number.as_i64().unwrap_or(0),
            Some(serde_json::Value::String(text)) => text.parse().unwrap_or(0),
            _ => 0,
        };
        if admin_id == 0 {
            return Err(AppError::InvalidCredentials);
        }
        let email = value
            .get("email")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("")
            .to_string();
        Ok(AdminClaimsResult { admin_id, email })
    }

    pub async fn admin_login(
        &self,
        email: &str,
        password: &str,
    ) -> Result<(String, Admin), AppError> {
        let email = email.trim().to_lowercase();
        let admin = match self.repo.get_admin_by_email(&email).await {
            Ok(admin) => admin,
            Err(AppError::AdminNotFound) => return Err(AppError::InvalidCredentials),
            Err(error) => return Err(error),
        };
        if !bcrypt::verify(password.as_bytes(), &admin.password_hash).unwrap_or(false) {
            return Err(AppError::InvalidCredentials);
        }
        let token = self.issue_admin_token(&admin)?;
        Ok((token, admin))
    }

    pub async fn create_admin(
        &self,
        email: &str,
        password: &str,
        name: &str,
    ) -> Result<Admin, AppError> {
        let email = email.trim().to_lowercase();
        if email.is_empty() || !email.contains('@') || password.len() < MIN_ADMIN_PASSWORD_LEN {
            return Err(AppError::InvalidInput("invalid admin credentials"));
        }
        let parts = bcrypt::hash_with_result(password.as_bytes(), 12)
            .map_err(|error| AppError::Other(error.to_string()))?;
        let hash = parts.format_for_version(bcrypt::Version::TwoA);
        let name = name.trim().to_string();
        let id = self.repo.create_admin(&email, &hash, &name).await?;
        Ok(Admin {
            id,
            email,
            name,
            password_hash: String::new(),
            created_at: zero_time(),
        })
    }

    pub async fn list_admins(&self) -> Result<Vec<Admin>, AppError> {
        self.repo.list_admins().await
    }

    pub async fn get_admin(&self, id: i64) -> Result<Admin, AppError> {
        self.repo.get_admin_by_id(id).await
    }

    pub async fn list_openings_page(
        &self,
        limit: i32,
        offset: i32,
    ) -> Result<OpeningPage, AppError> {
        let max_page_size = 100;
        let limit = if limit <= 0 || limit > max_page_size {
            max_page_size
        } else {
            limit
        };
        let offset = offset.max(0);
        self.repo.list_openings_page(0, limit, offset).await
    }

    pub async fn list_openings_page_for_owner(
        &self,
        owner_id: i64,
        limit: i32,
        offset: i32,
    ) -> Result<OpeningPage, AppError> {
        let max_page_size = 100;
        let limit = if limit <= 0 || limit > max_page_size {
            max_page_size
        } else {
            limit
        };
        let offset = offset.max(0);
        self.repo.list_openings_page(owner_id, limit, offset).await
    }

    pub async fn get_analytics(&self, owner_id: i64) -> Result<Analytics, AppError> {
        self.repo.get_analytics(owner_id).await
    }

    fn normalize_career_input(mut input: CareerInput) -> CareerInput {
        input.title = input.title.trim().to_string();
        input.department = input.department.trim().to_string();
        input.location = input.location.trim().to_string();
        input.employment_type = input.employment_type.trim().to_string();
        input.work_mode = input.work_mode.trim().to_string();
        input.seniority = input.seniority.trim().to_string();
        input.details = input.details.trim().to_string();
        input.salary_currency = input.salary_currency.trim().to_uppercase();
        if input.salary_currency.is_empty() {
            input.salary_currency = "USD".into();
        }
        input
    }

    async fn invalidate_careers_catalog(&self) {
        if let Some(backplane) = &self.backplane {
            backplane.invalidate(&["cache:careers:*".to_string()]).await;
        }
    }

    pub async fn create_career(
        &self,
        owner_id: i64,
        input: CareerInput,
    ) -> Result<Opening, AppError> {
        let input = Self::normalize_career_input(input);
        if input.title.is_empty() {
            return Err(AppError::InvalidInput("title is required"));
        }
        let opening = self.repo.create_career(owner_id, &input).await?;
        self.invalidate_careers_catalog().await;
        Ok(opening)
    }

    pub async fn update_career(
        &self,
        owner_id: i64,
        input: CareerInput,
    ) -> Result<Opening, AppError> {
        let input = Self::normalize_career_input(input);
        if input.id <= 0 || input.title.is_empty() {
            return Err(AppError::InvalidInput("invalid career input"));
        }
        let opening = self.repo.update_career(owner_id, &input).await?;
        self.invalidate_careers_catalog().await;
        Ok(opening)
    }

    pub async fn set_career_active(
        &self,
        owner_id: i64,
        id: i64,
        active: bool,
    ) -> Result<Opening, AppError> {
        if id <= 0 {
            return Err(AppError::InvalidInput("invalid career id"));
        }
        let opening = self.repo.set_career_active(owner_id, id, active).await?;
        self.invalidate_careers_catalog().await;
        Ok(opening)
    }

    pub async fn list_company_leads(&self) -> Result<Vec<Lead>, AppError> {
        self.repo.list_company_leads().await
    }

    pub async fn list_applications(
        &self,
        owner_id: i64,
        filter: ApplicationFilter,
    ) -> Result<(Vec<Application>, i64), AppError> {
        let (mut apps, total) = self.repo.list_applications(owner_id, &filter).await?;
        if let Ok(opening) = self.repo.get_opening(owner_id, filter.job_id).await {
            enrich_application_matches(&mut apps, Some(&opening));
        }
        Ok((apps, total))
    }

    pub async fn list_candidates(
        &self,
        owner_id: i64,
        mut filter: CandidateFilter,
    ) -> Result<(Vec<Candidate>, i64), AppError> {
        filter.query = filter.query.trim().to_string();
        filter.source = filter.source.trim().to_lowercase();
        filter.cv_status = filter.cv_status.trim().to_lowercase();
        let (mut candidates, total) = self.repo.list_candidates(owner_id, &filter).await?;
        enrich_candidate_matches(&mut candidates);
        Ok((candidates, total))
    }

    pub async fn list_cv_jobs(
        &self,
        owner_id: i64,
        mut filter: CandidateFilter,
    ) -> Result<Vec<CVJob>, AppError> {
        filter.query = filter.query.trim().to_string();
        filter.source = filter.source.trim().to_lowercase();
        filter.cv_status = filter.cv_status.trim().to_lowercase();
        self.repo.list_cv_jobs(owner_id, &filter).await
    }

    pub async fn retry_cv_processing(
        &self,
        owner_id: i64,
        source: &str,
        id: i64,
    ) -> Result<(), AppError> {
        let source = source.trim().to_lowercase();
        if id <= 0 || (source != "career" && source != "talent") {
            return Err(AppError::InvalidInput("invalid cv job"));
        }
        self.repo.retry_cv_processing(owner_id, &source, id).await
    }

    pub async fn update_application_status(
        &self,
        owner_id: i64,
        id: i64,
        status: &str,
    ) -> Result<(), AppError> {
        let status = status.trim().to_lowercase();
        if status.is_empty() {
            return Err(AppError::InvalidInput("status is required"));
        }
        self.repo
            .update_application_status(owner_id, id, &status)
            .await
    }

    pub async fn update_application_review(
        &self,
        owner_id: i64,
        id: i64,
        mut input: ApplicationReviewInput,
    ) -> Result<(), AppError> {
        if id <= 0 {
            return Err(AppError::InvalidInput("invalid application id"));
        }
        input.status = input.status.trim().to_lowercase();
        input.review_notes = input.review_notes.trim().to_string();
        input.next_step = input.next_step.trim().to_string();
        if !(0..=5).contains(&input.review_rating) {
            return Err(AppError::InvalidInput("invalid review rating"));
        }
        self.repo
            .update_application_review(owner_id, id, &input)
            .await?;
        if !input.next_step.is_empty() {
            self.repo
                .upsert_task(
                    owner_id,
                    &TaskInput {
                        application_id: id,
                        title: input.next_step,
                        status: "open".into(),
                        ..Default::default()
                    },
                )
                .await?;
        }
        Ok(())
    }

    pub async fn list_application_timeline(
        &self,
        owner_id: i64,
        id: i64,
    ) -> Result<Vec<TimelineEvent>, AppError> {
        if id <= 0 {
            return Err(AppError::InvalidInput("invalid application id"));
        }
        self.repo.list_application_timeline(owner_id, id).await
    }

    pub async fn list_tasks(&self, owner_id: i64, status: &str) -> Result<Vec<Task>, AppError> {
        self.repo
            .list_tasks(owner_id, &status.trim().to_lowercase())
            .await
    }

    pub async fn upsert_task(&self, owner_id: i64, mut input: TaskInput) -> Result<Task, AppError> {
        input.title = input.title.trim().to_string();
        input.status = input.status.trim().to_lowercase();
        if input.status.is_empty() {
            input.status = "open".into();
        }
        if input.application_id <= 0 || input.title.is_empty() {
            return Err(AppError::InvalidInput(
                "application and task title are required",
            ));
        }
        self.repo.upsert_task(owner_id, &input).await
    }

    pub async fn update_task(&self, owner_id: i64, mut input: TaskInput) -> Result<Task, AppError> {
        input.title = input.title.trim().to_string();
        input.status = input.status.trim().to_lowercase();
        if input.id <= 0 || (input.status.is_empty() && input.title.is_empty() && !input.due_at_set)
        {
            return Err(AppError::InvalidInput("invalid task update"));
        }
        self.repo.update_task(owner_id, &input).await
    }

    pub async fn list_shortlists(
        &self,
        owner_id: i64,
        job_id: i64,
    ) -> Result<Vec<Shortlist>, AppError> {
        let mut shortlists = self.repo.list_shortlists(owner_id, job_id).await?;
        enrich_shortlist_matches(&mut shortlists);
        Ok(shortlists)
    }

    pub async fn create_shortlist(
        &self,
        owner_id: i64,
        mut input: ShortlistInput,
    ) -> Result<Shortlist, AppError> {
        input.name = input.name.trim().to_string();
        input.status = input.status.trim().to_lowercase();
        input.notes = input.notes.trim().to_string();
        if input.status.is_empty() {
            input.status = "draft".into();
        }
        if input.job_id <= 0 || input.name.is_empty() {
            return Err(AppError::InvalidInput(
                "job and shortlist name are required",
            ));
        }
        self.repo.create_shortlist(owner_id, &input).await
    }

    pub async fn add_shortlist_item(
        &self,
        owner_id: i64,
        mut input: ShortlistItemInput,
    ) -> Result<ShortlistItem, AppError> {
        input.notes = input.notes.trim().to_string();
        if input.shortlist_id <= 0 || input.application_id <= 0 {
            return Err(AppError::InvalidInput(
                "shortlist and application are required",
            ));
        }
        self.repo.add_shortlist_item(owner_id, &input).await
    }

    pub async fn get_application_cv_url(&self, owner_id: i64, id: i64) -> Result<String, AppError> {
        let key = self.repo.get_application_cv_key(owner_id, id).await?;
        if key.is_empty() {
            return Err(AppError::ApplicationNotFound);
        }
        let client = Storage::from_env_checked().map_err(AppError::Other)?;
        client
            .presign_download(&key, Duration::from_secs(CV_URL_TTL_SECS))
            .await
            .map_err(|error| AppError::Other(error.to_string()))
    }

    // ── public submissions ────────────────────────────────────────────

    pub async fn submit_company_lead(&self, input: CompanyLeadInput) -> Result<i64, AppError> {
        let id = self.repo.create_company_lead(&input).await?;
        self.spawn_company_lead_notification(id, input);
        Ok(id)
    }

    pub async fn submit_talent_application(
        &self,
        input: TalentApplicationInput,
    ) -> Result<i64, AppError> {
        match self.repo.create_talent_application(&input).await {
            Ok(id) => {
                self.spawn_talent_notification(
                    id,
                    input.clone(),
                    SubmissionNotice::for_saved(input.cv_upload_failed),
                );
                Ok(id)
            }
            Err(error) => {
                self.spawn_talent_notification(0, input, SubmissionNotice::NotSaved);
                Err(error)
            }
        }
    }

    pub async fn submit_career_application(
        &self,
        input: CareerApplicationInput,
    ) -> Result<i64, AppError> {
        match self.repo.create_career_application(&input).await {
            Ok(id) => {
                self.spawn_career_notification(
                    id,
                    input.clone(),
                    SubmissionNotice::for_saved(input.cv_upload_failed),
                );
                Ok(id)
            }
            Err(error) => {
                self.spawn_career_notification(0, input, SubmissionNotice::NotSaved);
                Err(error)
            }
        }
    }

    pub async fn recent_talent_application(&self, email: &str) -> Result<i64, AppError> {
        self.repo.find_recent_talent_application_id(email).await
    }

    pub async fn recent_career_application(
        &self,
        job_id: i64,
        email: &str,
    ) -> Result<i64, AppError> {
        self.repo
            .find_recent_career_application_id(job_id, email)
            .await
    }

    // ── notification emails ───────────────────────────────────────────

    fn send_background(
        &self,
        to: Vec<String>,
        subject: String,
        html: String,
        from: String,
        reply_to: String,
    ) {
        let Some(mailer) = self.mailer.clone() else {
            return;
        };
        if !mailer.enabled() {
            return;
        }
        tokio::spawn(async move {
            let _ = tokio::time::timeout(
                Duration::from_secs(10),
                mailer.send_with(&to, &subject, &html, "", &from, &reply_to),
            )
            .await;
        });
    }

    fn spawn_company_lead_notification(&self, id: i64, lead: CompanyLeadInput) {
        let html = company_lead_html(id, &lead);
        let subject = format!("[VoxHire] New hiring inquiry from {}", lead.company_name);
        self.send_background(
            NOTIFY_EMAILS
                .iter()
                .map(|value| value.to_string())
                .collect(),
            subject,
            html,
            "VoxHire Leads <noreply@voxire.com>".into(),
            lead.work_email,
        );
    }

    fn spawn_talent_notification(
        &self,
        id: i64,
        app: TalentApplicationInput,
        notice: SubmissionNotice,
    ) {
        let html = talent_application_html(id, &app, notice);
        let subject = format!(
            "{}[VoxHire] New talent application from {} ({})",
            notice.subject_prefix(),
            app.full_name,
            app.track
        );
        self.send_background(
            NOTIFY_EMAILS
                .iter()
                .map(|value| value.to_string())
                .collect(),
            subject,
            html,
            "VoxHire Talent <noreply@voxire.com>".into(),
            app.email,
        );
    }

    fn spawn_career_notification(
        &self,
        id: i64,
        app: CareerApplicationInput,
        notice: SubmissionNotice,
    ) {
        let html = career_application_html(id, &app, notice);
        let clean_name = app.name.replace('\r', "").replace('\n', "");
        let subject = format!(
            "{}[VoxHire] New application from {}",
            notice.subject_prefix(),
            clean_name
        );
        self.send_background(
            NOTIFY_EMAILS
                .iter()
                .map(|value| value.to_string())
                .collect(),
            subject,
            html,
            "VoxHire Careers <noreply@voxire.com>".into(),
            safe_reply_to(&app.email),
        );
    }
}

fn escape_html(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&#34;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

fn or_dash(value: &str) -> &str {
    if value.is_empty() {
        "-"
    } else {
        value
    }
}

fn format_title(title: &str) -> String {
    if title.is_empty() {
        String::new()
    } else {
        format!(" ({})", escape_html(title))
    }
}

fn bool_label<'a>(value: bool, yes: &'a str, no: &'a str) -> &'a str {
    if value {
        yes
    } else {
        no
    }
}

fn link_or_dash(url: &str) -> String {
    if url.is_empty() {
        return "-".into();
    }
    let safe = escape_html(url);
    format!(r#"<a href="{safe}" style="color:#63c6bd;text-decoration:none;">{safe}</a>"#)
}

fn safe_reply_to(email: &str) -> String {
    let trimmed = email.trim();
    if trimmed.is_empty()
        || trimmed.chars().any(char::is_whitespace)
        || !trimmed.contains('@')
        || trimmed.contains('<')
        || trimmed.contains('>')
    {
        String::new()
    } else {
        trimmed.to_string()
    }
}

fn company_lead_html(id: i64, lead: &CompanyLeadInput) -> String {
    format!(
        r#"
<div style="font-family:-apple-system,BlinkMacSystemFont,'Segoe UI',Roboto,sans-serif;max-width:600px;margin:0 auto;padding:40px 20px;background:#f9f9f9;">
  <div style="background:#111118;border-radius:12px;padding:32px;color:#f0f0f6;">
    <h2 style="font-size:20px;font-weight:600;margin:0 0 4px 0;color:#63c6bd;">New VoxHire hiring inquiry</h2>
    <p style="font-size:13px;color:rgba(240,240,246,0.55);margin:0 0 28px 0;">Lead #{id} via hire.voxire.com</p>

    <table style="width:100%;border-collapse:collapse;">
      <tr><td style="padding:8px 0;color:rgba(240,240,246,0.55);font-size:13px;width:140px;">Company</td><td style="padding:8px 0;font-size:15px;color:#f0f0f6;font-weight:500;">{company}</td></tr>
      <tr><td style="padding:8px 0;color:rgba(240,240,246,0.55);font-size:13px;">Contact</td><td style="padding:8px 0;font-size:15px;color:#f0f0f6;">{contact}{title}</td></tr>
      <tr><td style="padding:8px 0;color:rgba(240,240,246,0.55);font-size:13px;">Work email</td><td style="padding:8px 0;font-size:15px;"><a href="mailto:{email}" style="color:#63c6bd;text-decoration:none;">{email}</a></td></tr>
      <tr><td style="padding:8px 0;color:rgba(240,240,246,0.55);font-size:13px;">Phone</td><td style="padding:8px 0;font-size:15px;color:#f0f0f6;">{phone}</td></tr>
      <tr><td style="padding:8px 0;color:rgba(240,240,246,0.55);font-size:13px;">Role</td><td style="padding:8px 0;font-size:15px;color:#f0f0f6;font-weight:500;">{role}</td></tr>
      <tr><td style="padding:8px 0;color:rgba(240,240,246,0.55);font-size:13px;">Headcount</td><td style="padding:8px 0;font-size:15px;color:#f0f0f6;">{headcount}</td></tr>
      <tr><td style="padding:8px 0;color:rgba(240,240,246,0.55);font-size:13px;">Timeline</td><td style="padding:8px 0;font-size:15px;color:#f0f0f6;">{timeline}</td></tr>
      <tr><td style="padding:8px 0;color:rgba(240,240,246,0.55);font-size:13px;">Service</td><td style="padding:8px 0;font-size:15px;color:#f0f0f6;">{service}</td></tr>
      <tr><td style="padding:8px 0;color:rgba(240,240,246,0.55);font-size:13px;">Agency opt-in</td><td style="padding:8px 0;font-size:15px;color:#f0f0f6;">{agency}</td></tr>
    </table>

    <div style="margin-top:24px;padding:16px;background:rgba(255,255,255,0.05);border-radius:8px;border-left:3px solid #63c6bd;">
      <p style="font-size:13px;color:rgba(240,240,246,0.55);margin:0 0 6px 0;">Their note</p>
      <p style="font-size:14px;color:#f0f0f6;margin:0;line-height:1.6;">{message}</p>
    </div>

    <a href="mailto:{email}?subject=Re%3A%20Your%20VoxHire%20Inquiry" style="display:inline-block;margin-top:24px;background:#63c6bd;color:#111118;padding:12px 24px;border-radius:8px;text-decoration:none;font-size:14px;font-weight:600;">
      Reply to {contact}
    </a>
  </div>
</div>"#,
        company = escape_html(&lead.company_name),
        contact = escape_html(&lead.contact_name),
        title = format_title(&lead.contact_title),
        email = escape_html(&lead.work_email),
        phone = escape_html(or_dash(&lead.phone)),
        role = escape_html(&lead.role),
        headcount = escape_html(or_dash(&lead.headcount)),
        timeline = escape_html(or_dash(&lead.timeline)),
        service = escape_html(or_dash(&lead.service)),
        agency = bool_label(
            lead.agency_opt_in,
            "Yes - also wants to talk to Voxire agency",
            "No"
        ),
        message = escape_html(or_dash(&lead.message)),
    )
}

fn cv_line(cv_key: &str, upload_failed: bool) -> String {
    if !cv_key.is_empty() {
        return format!("Stored at S3 key: <code>{}</code>", escape_html(cv_key));
    }
    if upload_failed {
        return "Upload FAILED, not stored".into();
    }
    "Not attached".into()
}

fn talent_application_html(
    id: i64,
    app: &TalentApplicationInput,
    notice: SubmissionNotice,
) -> String {
    format!(
        r#"
<div style="font-family:-apple-system,BlinkMacSystemFont,'Segoe UI',Roboto,sans-serif;max-width:600px;margin:0 auto;padding:40px 20px;background:#f9f9f9;">
  <div style="background:#111118;border-radius:12px;padding:32px;color:#f0f0f6;">
    <h2 style="font-size:20px;font-weight:600;margin:0 0 4px 0;color:#63c6bd;">New VoxHire talent application</h2>
    <p style="font-size:13px;color:rgba(240,240,246,0.55);margin:0 0 28px 0;">Application #{id} via hire.voxire.com</p>
    {banner}
    <table style="width:100%;border-collapse:collapse;">
      <tr><td style="padding:8px 0;color:rgba(240,240,246,0.55);font-size:13px;width:160px;">Name</td><td style="padding:8px 0;font-size:15px;color:#f0f0f6;font-weight:500;">{name}</td></tr>
      <tr><td style="padding:8px 0;color:rgba(240,240,246,0.55);font-size:13px;">Email</td><td style="padding:8px 0;font-size:15px;"><a href="mailto:{email}" style="color:#63c6bd;text-decoration:none;">{email}</a></td></tr>
      <tr><td style="padding:8px 0;color:rgba(240,240,246,0.55);font-size:13px;">Phone</td><td style="padding:8px 0;font-size:15px;color:#f0f0f6;">{phone}</td></tr>
      <tr><td style="padding:8px 0;color:rgba(240,240,246,0.55);font-size:13px;">Country</td><td style="padding:8px 0;font-size:15px;color:#f0f0f6;">{country}</td></tr>
      <tr><td style="padding:8px 0;color:rgba(240,240,246,0.55);font-size:13px;">Nationality</td><td style="padding:8px 0;font-size:15px;color:#f0f0f6;">{nationality}</td></tr>
      <tr><td style="padding:8px 0;color:rgba(240,240,246,0.55);font-size:13px;">Track</td><td style="padding:8px 0;font-size:15px;color:#f0f0f6;font-weight:500;">{track}</td></tr>
      <tr><td style="padding:8px 0;color:rgba(240,240,246,0.55);font-size:13px;">Years experience</td><td style="padding:8px 0;font-size:15px;color:#f0f0f6;">{years}</td></tr>
      <tr><td style="padding:8px 0;color:rgba(240,240,246,0.55);font-size:13px;">Notice period</td><td style="padding:8px 0;font-size:15px;color:#f0f0f6;">{notice_period}</td></tr>
      <tr><td style="padding:8px 0;color:rgba(240,240,246,0.55);font-size:13px;">Open to</td><td style="padding:8px 0;font-size:15px;color:#f0f0f6;">{open_to}</td></tr>
      <tr><td style="padding:8px 0;color:rgba(240,240,246,0.55);font-size:13px;">Current role</td><td style="padding:8px 0;font-size:15px;color:#f0f0f6;">{current_role}</td></tr>
      <tr><td style="padding:8px 0;color:rgba(240,240,246,0.55);font-size:13px;">Desired roles</td><td style="padding:8px 0;font-size:15px;color:#f0f0f6;">{desired_roles}</td></tr>
      <tr><td style="padding:8px 0;color:rgba(240,240,246,0.55);font-size:13px;">Salary expectation</td><td style="padding:8px 0;font-size:15px;color:#f0f0f6;">{salary}</td></tr>
      <tr><td style="padding:8px 0;color:rgba(240,240,246,0.55);font-size:13px;">Authorization/location notes</td><td style="padding:8px 0;font-size:15px;color:#f0f0f6;">{authorization}</td></tr>
      <tr><td style="padding:8px 0;color:rgba(240,240,246,0.55);font-size:13px;">LinkedIn</td><td style="padding:8px 0;font-size:15px;color:#f0f0f6;">{linkedin}</td></tr>
      <tr><td style="padding:8px 0;color:rgba(240,240,246,0.55);font-size:13px;">Portfolio</td><td style="padding:8px 0;font-size:15px;color:#f0f0f6;">{portfolio}</td></tr>
      <tr><td style="padding:8px 0;color:rgba(240,240,246,0.55);font-size:13px;">CV</td><td style="padding:8px 0;font-size:15px;color:#f0f0f6;">{cv}</td></tr>
    </table>

    <div style="margin-top:24px;padding:16px;background:rgba(255,255,255,0.05);border-radius:8px;border-left:3px solid #63c6bd;">
      <p style="font-size:13px;color:rgba(240,240,246,0.55);margin:0 0 6px 0;">Why they are a strong match</p>
      <p style="font-size:14px;color:#f0f0f6;margin:0;line-height:1.6;">{pitch}</p>
    </div>

    <div style="margin-top:16px;padding:16px;background:rgba(255,255,255,0.05);border-radius:8px;border-left:3px solid #63c6bd;">
      <p style="font-size:13px;color:rgba(240,240,246,0.55);margin:0 0 6px 0;">Work history</p>
      <p style="font-size:14px;color:#f0f0f6;margin:0;line-height:1.6;">{work_history}</p>
    </div>

    <div style="margin-top:16px;padding:16px;background:rgba(255,255,255,0.05);border-radius:8px;border-left:3px solid #63c6bd;">
      <p style="font-size:13px;color:rgba(240,240,246,0.55);margin:0 0 6px 0;">Education and certifications</p>
      <p style="font-size:14px;color:#f0f0f6;margin:0;line-height:1.6;">{education}</p>
    </div>

    <a href="mailto:{email}?subject=VoxHire%20-%20Following%20up%20on%20your%20application" style="display:inline-block;margin-top:24px;background:#63c6bd;color:#111118;padding:12px 24px;border-radius:8px;text-decoration:none;font-size:14px;font-weight:600;">
      Reply to {name}
    </a>
  </div>
</div>"#,
        banner = notice.banner_html(),
        name = escape_html(&app.full_name),
        email = escape_html(&app.email),
        phone = escape_html(or_dash(&app.phone)),
        country = escape_html(or_dash(&app.country_of_residence)),
        nationality = escape_html(or_dash(&app.nationality)),
        track = escape_html(or_dash(&app.track)),
        years = escape_html(or_dash(&app.years_experience)),
        notice_period = escape_html(or_dash(&app.notice_period)),
        open_to = escape_html(or_dash(&app.open_to)),
        current_role = escape_html(or_dash(&app.current_role)),
        desired_roles = escape_html(or_dash(&app.desired_roles)),
        salary = escape_html(or_dash(&app.salary_expectation)),
        authorization = escape_html(or_dash(&app.work_authorization)),
        linkedin = link_or_dash(&app.linkedin_url),
        portfolio = link_or_dash(&app.portfolio_url),
        cv = cv_line(&app.cv_key, app.cv_upload_failed),
        pitch = escape_html(or_dash(&app.pitch)),
        work_history = escape_html(or_dash(&app.work_history)),
        education = escape_html(or_dash(&app.education)),
    )
}

fn career_application_html(
    id: i64,
    app: &CareerApplicationInput,
    notice: SubmissionNotice,
) -> String {
    let salary = if app.salary_expectation > 0.0 {
        format!("${:.0}", app.salary_expectation)
    } else {
        "-".into()
    };
    format!(
        r#"
<div style="font-family:-apple-system,BlinkMacSystemFont,'Segoe UI',Roboto,sans-serif;max-width:600px;margin:0 auto;padding:40px 20px;background:#f9f9f9;">
  <div style="background:#111118;border-radius:12px;padding:32px;color:#f0f0f6;">
    <h2 style="font-size:20px;font-weight:600;margin:0 0 4px 0;color:#63c6bd;">New application</h2>
    <p style="font-size:13px;color:rgba(240,240,246,0.55);margin:0 0 28px 0;">Application #{id} via hire.voxire.com (job #{job_id})</p>
    {banner}
    <table style="width:100%;border-collapse:collapse;">
      <tr><td style="padding:8px 0;color:rgba(240,240,246,0.55);font-size:13px;width:160px;">Name</td><td style="padding:8px 0;font-size:15px;color:#f0f0f6;font-weight:500;">{name}</td></tr>
      <tr><td style="padding:8px 0;color:rgba(240,240,246,0.55);font-size:13px;">Email</td><td style="padding:8px 0;font-size:15px;"><a href="mailto:{email}" style="color:#63c6bd;text-decoration:none;">{email}</a></td></tr>
      <tr><td style="padding:8px 0;color:rgba(240,240,246,0.55);font-size:13px;">Phone</td><td style="padding:8px 0;font-size:15px;color:#f0f0f6;">{phone}</td></tr>
      <tr><td style="padding:8px 0;color:rgba(240,240,246,0.55);font-size:13px;">Location</td><td style="padding:8px 0;font-size:15px;color:#f0f0f6;">{location}</td></tr>
      <tr><td style="padding:8px 0;color:rgba(240,240,246,0.55);font-size:13px;">Salary expectation</td><td style="padding:8px 0;font-size:15px;color:#f0f0f6;">{salary}</td></tr>
      <tr><td style="padding:8px 0;color:rgba(240,240,246,0.55);font-size:13px;">CV</td><td style="padding:8px 0;font-size:15px;color:#f0f0f6;">{cv}</td></tr>
    </table>
  </div>
</div>"#,
        job_id = app.job_id,
        banner = notice.banner_html(),
        name = escape_html(&app.name),
        email = escape_html(&app.email),
        phone = escape_html(or_dash(&app.phone)),
        location = escape_html(or_dash(&app.location)),
        salary = salary,
        cv = cv_line(&app.cv_key, app.cv_upload_failed),
    )
}

pub fn sanitize_filename_for_key(filename: &str) -> String {
    let safe = storage::sanitize_object_key(filename);
    if safe.len() <= 120 {
        return safe;
    }
    let ext = std::path::Path::new(&safe)
        .extension()
        .and_then(|value| value.to_str())
        .map(|value| format!(".{value}"))
        .filter(|value| value.len() <= 10)
        .unwrap_or_default();
    let prefix_len = 120usize.saturating_sub(ext.len());
    format!("{}{}", &safe[..prefix_len.min(safe.len())], ext)
}
