use std::sync::Arc;
use std::time::Duration;

use chrono::Utc;
use onion_cdn::file_links::FileLinks;
use onion_identity::application::IdentityService;
use onion_notifications::application::Inbox;
use onion_notifications::domain::{Event, Resolution};
use onion_platform::auth::AuthUser;
use onion_platform::authorization::APP_RECRUIT;
use onion_platform::backplane::Backplane;
use onion_platform::email::Mailer;
use onion_platform::storage::{self, Storage};

use crate::domain::*;
use crate::infrastructure::Repository;

pub struct Service {
    pub repo: Repository,
    pub identity: Arc<IdentityService>,
    pub inbox: Inbox,
    pub mailer: Option<Arc<Mailer>>,
    pub file_links: Option<Arc<FileLinks>>,
    pub backplane: Option<Arc<Backplane>>,
}

impl Service {
    pub fn new(repo: Repository, identity: Arc<IdentityService>, inbox: Inbox) -> Self {
        Self {
            repo,
            identity,
            inbox,
            mailer: None,
            file_links: None,
            backplane: None,
        }
    }

    pub fn with_mailer(mut self, mailer: Arc<Mailer>) -> Self {
        self.mailer = Some(mailer);
        self
    }

    pub fn with_file_links(mut self, links: Arc<FileLinks>) -> Self {
        self.file_links = Some(links);
        self
    }

    pub fn with_backplane(mut self, backplane: Arc<Backplane>) -> Self {
        self.backplane = Some(backplane);
        self
    }

    pub fn pool(&self) -> &sqlx::MySqlPool {
        self.repo.pool()
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> AppResult<i64> {
        self.identity
            .resolve_business_id(business_id, user_id)
            .await
            .map_err(Error)
    }

    pub async fn invalidate_public_cache(&self, business_id: i64) {
        if let Some(backplane) = &self.backplane {
            backplane
                .invalidate(&[
                    format!("cache:careers_public:{business_id}:*"),
                    "cache:careers:*".to_string(),
                ])
                .await;
        }
    }

    // ── careers ───────────────────────────────────────────────────────

    pub async fn list_recruit_careers(
        &self,
        business_id: i64,
        published_only: bool,
    ) -> AppResult<Vec<RecruitCareer>> {
        self.repo.list_careers(business_id, published_only).await
    }

    pub async fn get_career_by_slug(
        &self,
        business_id: i64,
        slug: &str,
    ) -> AppResult<RecruitCareer> {
        self.repo.get_career_by_slug(business_id, slug).await
    }

    pub async fn create_career(&self, mut input: RecruitCareerInput) -> AppResult<RecruitCareer> {
        if input.slug.is_empty() {
            input.slug = slugify(&input.title);
        }
        let id = self.repo.create_career(&input).await?;
        let created = match self.repo.get_career_by_id(input.business_id, id).await {
            Ok(career) => career,
            Err(_) => RecruitCareer {
                id,
                owner_id: input.owner_id,
                business_id: input.business_id,
                slug: input.slug,
                title: input.title,
                department: input.department,
                location: input.location,
                employment_type: input.employment_type,
                work_mode: input.work_mode,
                seniority: input.seniority,
                details: input.details,
                requirements: input.requirements,
                salary_min_cents: input.salary_min_cents,
                salary_max_cents: input.salary_max_cents,
                salary_currency: input.salary_currency,
                is_published: input.is_published,
                is_active: true,
                created_at: zero_time(),
                updated_at: zero_time(),
            },
        };
        self.invalidate_public_cache(input.business_id).await;
        Ok(created)
    }

    pub async fn update_career(&self, mut input: RecruitCareerInput) -> AppResult<()> {
        if input.slug.is_empty() {
            input.slug = slugify(&input.title);
        }
        let changed = self.repo.update_career(&input, !input.draft_only).await?;
        if !changed {
            self.require_editable(input.business_id, input.id, input.draft_only)
                .await?;
        }
        self.invalidate_public_cache(input.business_id).await;
        Ok(())
    }

    async fn require_editable(
        &self,
        business_id: i64,
        career_id: i64,
        draft_only: bool,
    ) -> AppResult<()> {
        let career = self.repo.get_career_by_id(business_id, career_id).await?;
        if draft_only && career.is_published {
            return Err(Error(ERR_CAREER_LIVE.into()));
        }
        Ok(())
    }

    pub async fn delete_career(&self, business_id: i64, career_id: i64) -> AppResult<()> {
        if !self.repo.delete_career(business_id, career_id).await? {
            return Err(Error(ERR_NOT_FOUND.into()));
        }
        self.invalidate_public_cache(business_id).await;
        Ok(())
    }

    // ── customization ─────────────────────────────────────────────────

    pub async fn get_my_customization(&self, business_id: i64) -> AppResult<Customization> {
        self.repo.get_customization_by_owner(business_id).await
    }

    pub async fn get_customization_by_slug(&self, slug: &str) -> AppResult<Customization> {
        self.repo.get_customization_by_slug(slug).await
    }

    pub async fn upsert_customization(&self, mut input: CustomizationInput) -> AppResult<()> {
        input.slug = slugify(&input.slug);
        if input.template.is_empty() {
            input.template = "minimal".to_string();
        }
        self.repo.upsert_customization(&input).await?;
        self.invalidate_public_cache(input.business_id).await;
        Ok(())
    }

    // ── submissions ───────────────────────────────────────────────────

    pub async fn create_submission(&self, input: SubmissionInput) -> AppResult<i64> {
        self.repo.create_submission(&input).await
    }

    pub async fn list_submissions(
        &self,
        business_id: i64,
        status: &str,
    ) -> AppResult<Vec<Submission>> {
        self.repo.list_submissions(business_id, status).await
    }

    pub async fn list_submissions_page(
        &self,
        business_id: i64,
        status: &str,
        limit: i32,
        offset: i32,
    ) -> AppResult<Vec<Submission>> {
        self.repo
            .list_submissions_page(business_id, status, limit, offset)
            .await
    }

    pub async fn list_submissions_for_export(
        &self,
        business_id: i64,
        status: &str,
    ) -> AppResult<Vec<Submission>> {
        self.repo
            .list_submissions_for_export(business_id, status)
            .await
    }

    pub async fn list_submissions_paginated(
        &self,
        business_id: i64,
        page: i64,
        page_size: i64,
    ) -> AppResult<(Vec<Submission>, i64)> {
        let page = if page < 1 { 1 } else { page };
        let page_size = if page_size <= 0 {
            50
        } else if page_size > 500 {
            500
        } else {
            page_size
        };
        let offset = ((page - 1) * page_size).min(i32::MAX as i64) as i32;
        let rows = self
            .repo
            .list_submissions_page(business_id, "", page_size as i32, offset)
            .await?;
        let total = sqlx::query_scalar::<_, i64>(
            "SELECT CAST(COUNT(*) AS SIGNED) FROM careers_submissions WHERE business_id = ?",
        )
        .bind(business_id)
        .fetch_one(self.pool())
        .await?;
        Ok((rows, total))
    }

    pub async fn get_submission_resume_url(
        &self,
        business_id: i64,
        submission_id: i64,
    ) -> AppResult<String> {
        self.repo
            .get_submission_resume_url(business_id, submission_id)
            .await
    }

    pub async fn update_submission_status(
        &self,
        business_id: i64,
        submission_id: i64,
        status: &str,
    ) -> AppResult<()> {
        if !self
            .repo
            .update_submission_status(business_id, submission_id, status)
            .await?
        {
            return Err(Error(ERR_NOT_FOUND.into()));
        }
        Ok(())
    }

    // ── form fields ───────────────────────────────────────────────────

    pub async fn list_form_fields(
        &self,
        business_id: i64,
        career_id: i64,
    ) -> AppResult<Vec<FormField>> {
        self.repo.list_form_fields(business_id, career_id).await
    }

    pub async fn list_form_fields_by_career(&self, career_id: i64) -> AppResult<Vec<FormField>> {
        self.repo.list_form_fields_by_career(career_id).await
    }

    pub async fn create_form_field(&self, mut input: FormFieldInput) -> AppResult<i64> {
        self.require_editable(input.business_id, input.career_id, false)
            .await?;
        if input.position == 0 {
            let existing = self
                .repo
                .list_form_fields(input.business_id, input.career_id)
                .await?;
            let mut next: i32 = 0;
            for field in existing {
                if field.position >= next {
                    next = field.position + 1;
                }
            }
            input.position = next;
        }
        self.repo.create_form_field(&input).await
    }

    pub async fn get_form_field(&self, business_id: i64, field_id: i64) -> AppResult<FormField> {
        self.repo.get_form_field(business_id, field_id).await
    }

    pub async fn update_form_field(&self, mut input: FormFieldInput) -> AppResult<()> {
        let field = self.get_form_field(input.business_id, input.id).await?;
        input.career_id = field.career_id;
        self.repo.update_form_field(&input).await
    }

    pub async fn delete_form_field(
        &self,
        business_id: i64,
        field_id: i64,
        draft_only: bool,
    ) -> AppResult<()> {
        let field = self.get_form_field(business_id, field_id).await?;
        self.repo.delete_form_field(&field, draft_only).await
    }

    // ── sections ──────────────────────────────────────────────────────

    pub async fn list_sections(
        &self,
        business_id: i64,
        enabled_only: bool,
    ) -> AppResult<Vec<Section>> {
        self.repo.list_sections(business_id, enabled_only).await
    }

    pub async fn create_section(&self, mut input: SectionInput) -> AppResult<i64> {
        if input.position == 0 {
            let existing = self.repo.list_sections(input.business_id, false).await?;
            let mut next: i32 = 0;
            for section in existing {
                if section.position >= next {
                    next = section.position + 1;
                }
            }
            input.position = next;
        }
        let id = self.repo.create_section(&input).await?;
        self.invalidate_public_cache(input.business_id).await;
        Ok(id)
    }

    pub async fn get_section(&self, business_id: i64, section_id: i64) -> AppResult<Section> {
        self.repo.get_section(business_id, section_id).await
    }

    pub async fn update_section(&self, input: SectionInput) -> AppResult<()> {
        self.repo.get_section(input.business_id, input.id).await?;
        self.repo.update_section(&input).await?;
        self.invalidate_public_cache(input.business_id).await;
        Ok(())
    }

    pub async fn reorder_sections(&self, business_id: i64, ordered_ids: &[i64]) -> AppResult<()> {
        self.repo.reorder_sections(business_id, ordered_ids).await?;
        self.invalidate_public_cache(business_id).await;
        Ok(())
    }

    pub async fn delete_section(&self, business_id: i64, section_id: i64) -> AppResult<()> {
        if !self.repo.delete_section(business_id, section_id).await? {
            return Err(Error(ERR_NOT_FOUND.into()));
        }
        self.invalidate_public_cache(business_id).await;
        Ok(())
    }

    // ── notifications and email ───────────────────────────────────────

    pub async fn notify_new_application(&self, notice: ApplicationNotice) {
        let Ok(people) =
            onion_platform::tenant::active_users(self.pool(), notice.business_id).await
        else {
            return;
        };
        let mut recipients = Vec::new();
        for (user_id, _, _) in people.into_iter().take(500) {
            let Ok(access) = self
                .identity
                .effective_access(notice.business_id, user_id)
                .await
            else {
                continue;
            };
            let user = AuthUser {
                user_id,
                business_id: notice.business_id,
                effective_access: Some(access),
                ..Default::default()
            };
            if user.has_app_permission(APP_RECRUIT, "recruit:candidates:view") {
                recipients.push(user_id);
            }
        }
        if recipients.is_empty() {
            return;
        }
        let opening = truncate_runes(notice.career_title.trim(), 200);
        let opening = if opening.is_empty() {
            "Open role".to_string()
        } else {
            opening
        };
        let candidate = truncate_runes(notice.candidate_name.trim(), 160);
        let candidate = if candidate.is_empty() {
            "Candidate".to_string()
        } else {
            candidate
        };
        let event = Event {
            business: notice.business_id,
            app: "recruit".to_string(),
            event: "recruit.application.received".to_string(),
            actor: 0,
            subject_type: "recruit_submission".to_string(),
            subject_id: notice.submission_id,
            subject_title: opening,
            title: "New application".to_string(),
            body: candidate,
            link: format!("/recruit/submissions?submission={}", notice.submission_id),
            context: String::new(),
            color: String::new(),
            needs_action: true,
            dedupe: format!("recruit-submission:{}", notice.submission_id),
        };
        let _ = tokio::time::timeout(
            Duration::from_secs(15),
            self.inbox.notify(&event, recipients),
        )
        .await;
    }

    pub async fn resolve_application_notice(&self, business_id: i64, submission_id: i64) {
        let resolution = Resolution {
            business: business_id,
            app: "recruit",
            subject_type: "recruit_submission",
            id: submission_id,
            user: None,
            event: None,
        };
        let _ = tokio::time::timeout(Duration::from_secs(15), self.inbox.resolve(resolution)).await;
    }

    #[allow(clippy::too_many_arguments)]
    pub fn send_submission_emails(
        &self,
        submission: Submission,
        career: RecruitCareer,
        custom: Customization,
        candidate_name: String,
        candidate_email: String,
        admin_url: String,
    ) {
        let Some(mailer) = self.mailer.clone() else {
            return;
        };
        if !mailer.enabled() {
            return;
        }
        if !candidate_email.is_empty() {
            let mailer = mailer.clone();
            let custom_clone = custom.clone();
            let career_clone = career.clone();
            let name = candidate_name.clone();
            let email = candidate_email.clone();
            tokio::spawn(async move {
                send_candidate_confirmation(&mailer, &custom_clone, &career_clone, &name, &email)
                    .await;
            });
        }
        if custom.email_notifications && !custom.notification_email.is_empty() {
            let mailer = mailer.clone();
            let submission_clone = submission;
            let career_clone = career;
            let custom_clone = custom;
            tokio::spawn(async move {
                send_hr_new_submission(
                    &mailer,
                    &custom_clone,
                    &career_clone,
                    &submission_clone,
                    &candidate_name,
                    &candidate_email,
                    &admin_url,
                )
                .await;
            });
        }
    }

    // ── storage helpers ───────────────────────────────────────────────

    pub fn open_storage() -> Result<Storage, Error> {
        Storage::from_env_checked().map_err(Error)
    }

    pub async fn get_active_careers(&self) -> AppResult<Vec<LegacyCareer>> {
        if let Some(backplane) = &self.backplane {
            if let Some(raw) = backplane.cached_string("cache:careers:live").await {
                if let Ok(cached) = serde_json::from_str::<Vec<LegacyCareer>>(&raw) {
                    return Ok(cached);
                }
            }
        }
        let careers = self.repo.get_active_careers().await?;
        if let Some(backplane) = &self.backplane {
            if let Ok(raw) = serde_json::to_string(&careers) {
                backplane
                    .cache_string("cache:careers:live", &raw, Duration::from_secs(15 * 60))
                    .await;
            }
        }
        Ok(careers)
    }

    pub async fn save_application(&self, input: ApplicationInput) -> AppResult<i64> {
        let id = self.repo.save_application(&input).await?;
        if let Some(mailer) = self.mailer.clone() {
            if mailer.enabled() {
                let input = input.clone();
                tokio::spawn(async move {
                    send_legacy_application_notification(&mailer, id, &input).await;
                });
            }
        }
        Ok(id)
    }

    pub async fn sign_cdn_resume(
        &self,
        business_id: i64,
        raw_url: &str,
    ) -> AppResult<Option<String>> {
        let Some(links) = &self.file_links else {
            return Ok(Some(raw_url.to_string()));
        };
        if !links.is_file(raw_url) {
            return Ok(Some(raw_url.to_string()));
        }
        let signed = links
            .sign_for_business(self.pool(), business_id, raw_url)
            .await?;
        if signed.is_empty() {
            return Ok(None);
        }
        Ok(Some(signed))
    }
}

pub fn resolve_resume_content_type(header_content_type: &str, filename: &str) -> String {
    let content_type = header_content_type
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_string();
    if content_type.is_empty() || content_type == "application/octet-stream" {
        let lower = filename.to_lowercase();
        if lower.ends_with(".pdf") {
            return "application/pdf".into();
        }
        if lower.ends_with(".docx") {
            return "application/vnd.openxmlformats-officedocument.wordprocessingml.document"
                .into();
        }
        if lower.ends_with(".doc") {
            return "application/msword".into();
        }
    }
    content_type
}

pub fn matches_resume_signature(content_type: &str, head: &[u8]) -> bool {
    match content_type {
        "application/pdf" => head.starts_with(b"%PDF-"),
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document" => {
            head.starts_with(b"PK\x03\x04") || head.starts_with(b"PK\x05\x06")
        }
        "application/msword" => head.starts_with(&[0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1]),
        _ => false,
    }
}

fn escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '&' => out.push_str("&amp;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

fn first_word(value: &str) -> &str {
    value.split(|c| c == ' ' || c == '\t').next().unwrap_or("")
}

fn candidate_confirmation_html(
    custom: &Customization,
    career: &RecruitCareer,
    name: &str,
) -> String {
    let greeting = if name.is_empty() {
        "Hi".to_string()
    } else {
        format!("Hi {}", first_word(name))
    };
    format!(
        r#"
<div style="font-family: -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, sans-serif;
            max-width: 520px; margin: 0 auto; padding: 40px 24px; color: #18181b;">
  <h2 style="font-size: 22px; margin: 0 0 16px;">Application received</h2>
  <p style="font-size: 15px; line-height: 1.6;">{}, thanks for applying to
    <strong>{}</strong> at <strong>{}</strong>.</p>
  <p style="font-size: 15px; line-height: 1.6;">We've logged your application and the
    hiring team will review it. If there's a fit, you'll hear back within a few
    business days — reply to this email with questions.</p>
  <p style="font-size: 13px; color: #6b7280; margin-top: 32px;">Sent on behalf of {}.</p>
</div>"#,
        escape(&greeting),
        escape(&career.title),
        escape(&custom.brand_name),
        escape(&custom.brand_name)
    )
}

fn candidate_confirmation_text(
    custom: &Customization,
    career: &RecruitCareer,
    name: &str,
) -> String {
    let greeting = if name.is_empty() {
        "Hi there".to_string()
    } else {
        format!("Hi {}", first_word(name))
    };
    format!(
        "{},\n\nThanks for applying to {} at {}. We've logged your application and the hiring team will review it. If there's a fit, you'll hear back within a few business days.\n\n— {}",
        greeting, career.title, custom.brand_name, custom.brand_name
    )
}

#[allow(clippy::too_many_arguments)]
fn hr_new_submission_html(
    custom: &Customization,
    career: &RecruitCareer,
    submission: &Submission,
    name: &str,
    email: &str,
    admin_url: &str,
) -> String {
    let phone_row = if submission.phone.is_empty() {
        String::new()
    } else {
        format!(
            r#"<tr><td style="color:#6b7280;padding:4px 12px 4px 0;">Phone</td><td>{}</td></tr>"#,
            escape(&submission.phone)
        )
    };
    let resume_row = if submission.resume_url.is_empty() {
        String::new()
    } else {
        r#"<tr><td style="color:#6b7280;padding:4px 12px 4px 0;">Resume</td><td>attached / linked (see admin)</td></tr>"#.to_string()
    };
    let cover_block = if submission.cover_letter.is_empty() {
        String::new()
    } else {
        format!(
            r#"
  <div style="margin-top: 24px; padding: 16px; background: #f5f5f4; border-radius: 8px;">
    <div style="font-size: 12px; color: #6b7280; text-transform: uppercase; letter-spacing: 0.05em; margin-bottom: 6px;">Note from the candidate</div>
    <div style="font-size: 14px; line-height: 1.6; white-space: pre-wrap;">{}</div>
  </div>"#,
            escape(&submission.cover_letter)
        )
    };
    format!(
        r#"
<div style="font-family: -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, sans-serif;
            max-width: 560px; margin: 0 auto; padding: 40px 24px; color: #18181b;">
  <div style="font-size: 12px; color: #6b7280; text-transform: uppercase; letter-spacing: 0.06em;">New application · {}</div>
  <h2 style="font-size: 22px; margin: 8px 0 4px;">{}</h2>
  <p style="font-size: 14px; color: #6b7280; margin: 0 0 20px;">applied to <strong style="color:#18181b">{}</strong></p>

  <table style="font-size: 14px; border-collapse: collapse;">
    <tr><td style="color:#6b7280;padding:4px 12px 4px 0;">Email</td><td><a href="mailto:{}" style="color:#18181b;">{}</a></td></tr>
    {}
    {}
  </table>
  {}

  <div style="margin-top: 32px;">
    <a href="{}" style="display:inline-block;padding:10px 18px;background:#18181b;color:white;
                         text-decoration:none;border-radius:8px;font-size:14px;font-weight:600;">
      Review in dashboard
    </a>
  </div>

  <p style="font-size: 12px; color: #9ca3af; margin-top: 32px;">
    Reply to this email to reach the candidate directly.
  </p>
</div>"#,
        escape(&custom.brand_name),
        escape(name),
        escape(&career.title),
        escape(email),
        escape(email),
        phone_row,
        resume_row,
        cover_block,
        escape(admin_url)
    )
}

fn hr_new_submission_text(
    custom: &Customization,
    career: &RecruitCareer,
    submission: &Submission,
    name: &str,
    email: &str,
    admin_url: &str,
) -> String {
    let phone = if submission.phone.is_empty() {
        String::new()
    } else {
        format!("\nPhone: {}", submission.phone)
    };
    let cover = if submission.cover_letter.is_empty() {
        String::new()
    } else {
        format!("\n\nNote from the candidate:\n{}", submission.cover_letter)
    };
    format!(
        "New application at {}\n\nCandidate: {}\nEmail: {}{}\nRole: {}{}\n\nReview in dashboard: {}\n",
        custom.brand_name, name, email, phone, career.title, cover, admin_url
    )
}

async fn send_candidate_confirmation(
    mailer: &Mailer,
    custom: &Customization,
    career: &RecruitCareer,
    name: &str,
    email: &str,
) {
    let subject = format!(
        "We got your application — {} at {}",
        career.title, custom.brand_name
    );
    let html = candidate_confirmation_html(custom, career, name);
    let text = candidate_confirmation_text(custom, career, name);
    let _ = tokio::time::timeout(
        Duration::from_secs(10),
        mailer.send_with(
            &[email.to_string()],
            &subject,
            &html,
            &text,
            "",
            &custom.notification_email,
        ),
    )
    .await;
}

#[allow(clippy::too_many_arguments)]
async fn send_hr_new_submission(
    mailer: &Mailer,
    custom: &Customization,
    career: &RecruitCareer,
    submission: &Submission,
    name: &str,
    email: &str,
    admin_url: &str,
) {
    let subject = format!("New application for {} — {}", career.title, name);
    let html = hr_new_submission_html(custom, career, submission, name, email, admin_url);
    let text = hr_new_submission_text(custom, career, submission, name, email, admin_url);
    let _ = tokio::time::timeout(
        Duration::from_secs(10),
        mailer.send_with(
            &[custom.notification_email.clone()],
            &subject,
            &html,
            &text,
            "",
            email,
        ),
    )
    .await;
}

pub fn now_plus(seconds: i64) -> String {
    format_time_seconds((Utc::now() + chrono::Duration::seconds(seconds)).naive_utc())
}

pub fn storage_http_error(error: &Error) -> (axum::http::StatusCode, String) {
    if error.0 == ERR_STORAGE_CONFIGURED {
        (
            axum::http::StatusCode::NOT_IMPLEMENTED,
            "File uploads are not configured on this server".to_string(),
        )
    } else {
        (
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "Storage error".to_string(),
        )
    }
}

pub fn money_error_text(dollars: f64, field: &str) -> Option<String> {
    if !dollars.is_finite() {
        return Some(format!("{field} must be a valid monetary amount"));
    }
    let text = format!("{dollars}");
    onion_platform::money::from_string(&text)
        .map(|_| ())
        .ok_or_else(|| format!("{field} must be a valid monetary amount"))
        .err()
}

pub fn salary_amounts(min: f64, max: f64) -> Result<(i64, i64), String> {
    if !min.is_finite() {
        return Err("salary_min must be a valid monetary amount".into());
    }
    if !max.is_finite() {
        return Err("salary_max must be a valid monetary amount".into());
    }
    let min_text = format!("{min}");
    let max_text = format!("{max}");
    let min_cents = onion_platform::money::from_string(&min_text)
        .ok_or_else(|| "salary_min must be a valid monetary amount".to_string())?;
    let max_cents = onion_platform::money::from_string(&max_text)
        .ok_or_else(|| "salary_max must be a valid monetary amount".to_string())?;
    if min < 0.0 || max < 0.0 {
        return Err("salary range cannot be negative".into());
    }
    if max > 0.0 && min > max {
        return Err("salary_min cannot exceed salary_max".into());
    }
    Ok((min_cents, max_cents))
}

pub fn panic_safe_resume_key(owner_id: i64, career_id: i64, filename: &str) -> String {
    let safe_name = storage::sanitize_object_key(filename);
    format!(
        "resumes/{owner_id}/{career_id}/{}-{safe_name}",
        uuid::Uuid::new_v4()
    )
}

async fn send_legacy_application_notification(mailer: &Mailer, id: i64, input: &ApplicationInput) {
    let subject = format!(
        "New job application from {} (Job #{})",
        input.name, input.job_id
    );
    let cv_line = if input.cv_key.is_empty() {
        "(not provided)"
    } else {
        &input.cv_key
    };
    let cover = if input.cover_letter.is_empty() {
        String::new()
    } else {
        format!(
            r#"
    <div style="margin-top:20px;padding:16px;background:rgba(255,255,255,0.05);border-radius:8px;border-left:3px solid #63c6bd;">
      <p style="font-size:13px;color:rgba(240,240,246,0.55);margin:0 0 6px 0;">Cover letter</p>
      <p style="font-size:14px;color:#f0f0f6;margin:0;line-height:1.6;white-space:pre-wrap;">{}</p>
    </div>"#,
            input.cover_letter
        )
    };
    let summary = if input.experience_summary.is_empty() {
        String::new()
    } else {
        format!(
            r#"
    <div style="margin-top:16px;padding:16px;background:rgba(255,255,255,0.05);border-radius:8px;border-left:3px solid #519ad1;">
      <p style="font-size:13px;color:rgba(240,240,246,0.55);margin:0 0 6px 0;">Experience summary</p>
      <p style="font-size:14px;color:#f0f0f6;margin:0;line-height:1.6;white-space:pre-wrap;">{}</p>
    </div>"#,
            input.experience_summary
        )
    };
    let html = format!(
        r#"
<div style="font-family:-apple-system,BlinkMacSystemFont,'Segoe UI',Roboto,sans-serif;max-width:600px;margin:0 auto;padding:40px 20px;background:#f9f9f9;">
  <div style="background:#111118;border-radius:12px;padding:32px;color:#f0f0f6;">
    <h2 style="font-size:20px;font-weight:600;margin:0 0 4px 0;color:#63c6bd;">New job application</h2>
    <p style="font-size:13px;color:rgba(240,240,246,0.55);margin:0 0 28px 0;">Application #{id} via voxire.com/careers</p>

    <table style="width:100%;border-collapse:collapse;">
      <tr><td style="padding:8px 0;color:rgba(240,240,246,0.55);font-size:13px;width:140px;">Name</td><td style="padding:8px 0;font-size:15px;color:#f0f0f6;font-weight:500;">{name}</td></tr>
      <tr><td style="padding:8px 0;color:rgba(240,240,246,0.55);font-size:13px;">Email</td><td style="padding:8px 0;font-size:15px;"><a href="mailto:{email}" style="color:#63c6bd;text-decoration:none;">{email}</a></td></tr>
      <tr><td style="padding:8px 0;color:rgba(240,240,246,0.55);font-size:13px;">Phone</td><td style="padding:8px 0;font-size:15px;color:#f0f0f6;">{phone}</td></tr>
      <tr><td style="padding:8px 0;color:rgba(240,240,246,0.55);font-size:13px;">Job ID</td><td style="padding:8px 0;font-size:15px;color:#f0f0f6;">{job_id}</td></tr>
      <tr><td style="padding:8px 0;color:rgba(240,240,246,0.55);font-size:13px;">CV</td><td style="padding:8px 0;font-size:13px;color:rgba(240,240,246,0.7);">{cv}</td></tr>
    </table>

    {cover}
    {summary}

    <a href="mailto:{email}?subject=Re%3A%20Your%20Voxire%20Application" style="display:inline-block;margin-top:24px;background:#63c6bd;color:#111118;padding:12px 24px;border-radius:8px;text-decoration:none;font-size:14px;font-weight:600;">
      Reply to applicant
    </a>
  </div>
</div>"#,
        name = input.name,
        email = input.email,
        phone = input.phone,
        job_id = input.job_id,
        cv = cv_line,
        cover = cover,
        summary = summary,
    );
    let to = vec![
        "info@voxire.com".to_string(),
        "amounehabed@gmail.com".to_string(),
    ];
    let _ = tokio::time::timeout(
        Duration::from_secs(10),
        mailer.send_with(
            &to,
            &subject,
            &html,
            "",
            "Voxire Careers <noreply@voxire.com>",
            &input.email,
        ),
    )
    .await;
}
