use std::collections::BTreeMap;

use chrono::NaiveDateTime;
use serde_json::Value;
use sqlx::mysql::MySqlRow;
use sqlx::{MySql, MySqlPool, QueryBuilder, Row, Transaction};

use crate::domain::*;

#[derive(Clone)]
pub struct Repository {
    pool: MySqlPool,
}

fn opt_string(value: &str) -> Option<String> {
    if value.is_empty() {
        None
    } else {
        Some(value.to_string())
    }
}

fn opt_decimal(cents: i64) -> Option<String> {
    if cents == 0 {
        None
    } else {
        Some(onion_platform::money::format_cents(cents))
    }
}

fn cents_from_opt(value: Option<String>) -> i64 {
    value
        .and_then(|raw| onion_platform::money::from_string(&raw))
        .unwrap_or(0)
}

fn time_or_zero(value: Option<NaiveDateTime>) -> NaiveDateTime {
    value.unwrap_or_else(zero_time)
}

impl Repository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }

    pub fn pool(&self) -> &MySqlPool {
        &self.pool
    }

    // ── careers ───────────────────────────────────────────────────────

    pub async fn list_careers(
        &self,
        business_id: i64,
        published_only: bool,
    ) -> AppResult<Vec<RecruitCareer>> {
        let sql = if published_only {
            "SELECT id, owner_id, business_id, COALESCE(slug, ''), title, \
                    COALESCE(department, ''), COALESCE(location, ''), COALESCE(employment_type, ''), \
                    COALESCE(work_mode, ''), COALESCE(seniority, ''), details, COALESCE(requirements, ''), \
                    CAST(COALESCE(salary_min, 0) AS CHAR), CAST(COALESCE(salary_max, 0) AS CHAR), COALESCE(salary_currency, ''), \
                    COALESCE(is_published, false), is_active, CAST(created_at AS DATETIME), CAST(updated_at AS DATETIME) \
             FROM careers WHERE business_id = ? AND is_active = true AND is_published = true \
             ORDER BY created_at DESC, id DESC LIMIT 100"
        } else {
            "SELECT id, owner_id, business_id, COALESCE(slug, ''), title, \
                    COALESCE(department, ''), COALESCE(location, ''), COALESCE(employment_type, ''), \
                    COALESCE(work_mode, ''), COALESCE(seniority, ''), details, COALESCE(requirements, ''), \
                    CAST(COALESCE(salary_min, 0) AS CHAR), CAST(COALESCE(salary_max, 0) AS CHAR), COALESCE(salary_currency, ''), \
                    COALESCE(is_published, false), is_active, CAST(created_at AS DATETIME), CAST(updated_at AS DATETIME) \
             FROM careers WHERE business_id = ? AND is_active = true \
             ORDER BY created_at DESC, id DESC"
        };
        let rows = sqlx::query(sql)
            .bind(business_id)
            .fetch_all(&self.pool)
            .await?;
        rows.into_iter().map(career_from_row).collect()
    }

    pub async fn get_career_by_slug(
        &self,
        business_id: i64,
        slug: &str,
    ) -> AppResult<RecruitCareer> {
        let row = sqlx::query(
            "SELECT id, owner_id, business_id, COALESCE(slug, ''), title, \
                    COALESCE(department, ''), COALESCE(location, ''), COALESCE(employment_type, ''), \
                    COALESCE(work_mode, ''), COALESCE(seniority, ''), details, COALESCE(requirements, ''), \
                    CAST(COALESCE(salary_min, 0) AS CHAR), CAST(COALESCE(salary_max, 0) AS CHAR), COALESCE(salary_currency, ''), \
                    COALESCE(is_published, false), is_active, CAST(created_at AS DATETIME), CAST(updated_at AS DATETIME) \
             FROM careers WHERE business_id = ? AND slug = ? AND is_active = true AND is_published = true \
             ORDER BY created_at DESC, id DESC LIMIT 1",
        )
        .bind(business_id)
        .bind(slug)
        .fetch_optional(&self.pool)
        .await?;
        match row {
            Some(row) => career_from_row(row),
            None => Err(Error(ERR_NOT_FOUND.into())),
        }
    }

    pub async fn get_career_by_id(&self, business_id: i64, id: i64) -> AppResult<RecruitCareer> {
        let row = sqlx::query(
            "SELECT id, owner_id, business_id, COALESCE(slug, ''), title, \
                    COALESCE(department, ''), COALESCE(location, ''), COALESCE(employment_type, ''), \
                    COALESCE(work_mode, ''), COALESCE(seniority, ''), details, COALESCE(requirements, ''), \
                    CAST(COALESCE(salary_min, 0) AS CHAR), CAST(COALESCE(salary_max, 0) AS CHAR), COALESCE(salary_currency, ''), \
                    COALESCE(is_published, false), is_active, CAST(created_at AS DATETIME), CAST(updated_at AS DATETIME) \
             FROM careers WHERE id = ? AND business_id = ? LIMIT 1",
        )
        .bind(id)
        .bind(business_id)
        .fetch_optional(&self.pool)
        .await?;
        match row {
            Some(row) => career_from_row(row),
            None => Err(Error(ERR_NOT_FOUND.into())),
        }
    }

    pub async fn create_career(&self, input: &RecruitCareerInput) -> AppResult<i64> {
        let result = sqlx::query(
            "INSERT INTO careers (owner_id, business_id, slug, title, department, location, \
                employment_type, work_mode, seniority, details, requirements, salary_min, salary_max, \
                salary_currency, is_published, is_active) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, true)",
        )
        .bind(input.owner_id)
        .bind(input.business_id)
        .bind(&input.slug)
        .bind(&input.title)
        .bind(opt_string(&input.department))
        .bind(opt_string(&input.location))
        .bind(opt_string(&input.employment_type))
        .bind(opt_string(&input.work_mode))
        .bind(opt_string(&input.seniority))
        .bind(&input.details)
        .bind(opt_string(&input.requirements))
        .bind(opt_decimal(input.salary_min_cents))
        .bind(opt_decimal(input.salary_max_cents))
        .bind(opt_string(&input.salary_currency))
        .bind(input.is_published)
        .execute(&self.pool)
        .await?;
        Ok(result.last_insert_id() as i64)
    }

    pub async fn update_career(
        &self,
        input: &RecruitCareerInput,
        may_change_live: bool,
    ) -> AppResult<bool> {
        let business_id = if input.business_id == 0 {
            input.owner_id
        } else {
            input.business_id
        };
        let result = sqlx::query(
            "UPDATE careers SET slug = ?, title = ?, department = ?, location = ?, \
                employment_type = ?, work_mode = ?, seniority = ?, details = ?, requirements = ?, \
                salary_min = ?, salary_max = ?, salary_currency = ?, is_published = ? \
             WHERE id = ? AND business_id = ? AND is_published <= ?",
        )
        .bind(&input.slug)
        .bind(&input.title)
        .bind(opt_string(&input.department))
        .bind(opt_string(&input.location))
        .bind(opt_string(&input.employment_type))
        .bind(opt_string(&input.work_mode))
        .bind(opt_string(&input.seniority))
        .bind(&input.details)
        .bind(opt_string(&input.requirements))
        .bind(opt_decimal(input.salary_min_cents))
        .bind(opt_decimal(input.salary_max_cents))
        .bind(opt_string(&input.salary_currency))
        .bind(input.is_published)
        .bind(input.id)
        .bind(business_id)
        .bind(may_change_live)
        .execute(&self.pool)
        .await?;
        Ok(result.rows_affected() > 0)
    }

    pub async fn delete_career(&self, business_id: i64, id: i64) -> AppResult<bool> {
        let result = sqlx::query(
            "UPDATE careers SET is_active = false, is_published = false WHERE id = ? AND business_id = ?",
        )
        .bind(id)
        .bind(business_id)
        .execute(&self.pool)
        .await?;
        Ok(result.rows_affected() > 0)
    }

    // ── customization ─────────────────────────────────────────────────

    pub async fn get_customization_by_owner(&self, business_id: i64) -> AppResult<Customization> {
        let row = sqlx::query(
            "SELECT id, owner_id, business_id, slug, brand_name, COALESCE(tagline, ''), \
                COALESCE(about_blurb, ''), COALESCE(logo_url, ''), COALESCE(primary_color, ''), \
                COALESCE(accent_color, ''), COALESCE(bg_color, ''), COALESCE(text_color, ''), \
                COALESCE(muted_text_color, ''), COALESCE(font_pairing, ''), COALESCE(hero_image_url, ''), \
                COALESCE(favicon_url, ''), template, COALESCE(header_html, ''), COALESCE(meta_title, ''), \
                COALESCE(meta_description, ''), COALESCE(privacy_url, ''), COALESCE(terms_url, ''), \
                COALESCE(ga_measurement_id, ''), COALESCE(meta_pixel_id, ''), require_consent, \
                COALESCE(notification_email, ''), email_notifications, CAST(created_at AS DATETIME), \
                CAST(updated_at AS DATETIME) \
             FROM careers_customizations WHERE business_id = ? ORDER BY business_id ASC LIMIT 1",
        )
        .bind(business_id)
        .fetch_optional(&self.pool)
        .await?;
        match row {
            Some(row) => customization_from_row(row),
            None => Err(Error(ERR_NOT_FOUND.into())),
        }
    }

    pub async fn get_customization_by_slug(&self, slug: &str) -> AppResult<Customization> {
        let row = sqlx::query(
            "SELECT id, owner_id, business_id, slug, brand_name, COALESCE(tagline, ''), \
                COALESCE(about_blurb, ''), COALESCE(logo_url, ''), COALESCE(primary_color, ''), \
                COALESCE(accent_color, ''), COALESCE(bg_color, ''), COALESCE(text_color, ''), \
                COALESCE(muted_text_color, ''), COALESCE(font_pairing, ''), COALESCE(hero_image_url, ''), \
                COALESCE(favicon_url, ''), template, COALESCE(header_html, ''), COALESCE(meta_title, ''), \
                COALESCE(meta_description, ''), COALESCE(privacy_url, ''), COALESCE(terms_url, ''), \
                COALESCE(ga_measurement_id, ''), COALESCE(meta_pixel_id, ''), require_consent, \
                COALESCE(notification_email, ''), email_notifications, CAST(created_at AS DATETIME), \
                CAST(updated_at AS DATETIME) \
             FROM careers_customizations WHERE slug = ? ORDER BY slug ASC LIMIT 1",
        )
        .bind(slug)
        .fetch_optional(&self.pool)
        .await?;
        match row {
            Some(row) => customization_from_row(row),
            None => Err(Error(ERR_NOT_FOUND.into())),
        }
    }

    pub async fn upsert_customization(&self, input: &CustomizationInput) -> AppResult<()> {
        let mut tx = self.pool.begin().await?;
        let conflicts = sqlx::query_scalar::<_, i64>(
            "SELECT business_id FROM careers_customizations WHERE slug = ? OR owner_id = ? FOR UPDATE",
        )
        .bind(&input.slug)
        .bind(input.owner_id)
        .fetch_all(&mut *tx)
        .await?;
        if conflicts
            .iter()
            .any(|existing| *existing != input.business_id)
        {
            return Err(Error(ERR_CUSTOMIZATION_CONFLICT.into()));
        }
        sqlx::query(
            "INSERT INTO careers_customizations (owner_id, business_id, slug, brand_name, tagline, \
                about_blurb, logo_url, primary_color, accent_color, bg_color, text_color, muted_text_color, \
                font_pairing, hero_image_url, favicon_url, template, header_html, meta_title, meta_description, \
                privacy_url, terms_url, ga_measurement_id, meta_pixel_id, require_consent, notification_email, \
                email_notifications) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?) \
             ON DUPLICATE KEY UPDATE \
                slug = VALUES(slug), brand_name = VALUES(brand_name), tagline = VALUES(tagline), \
                about_blurb = VALUES(about_blurb), logo_url = VALUES(logo_url), \
                primary_color = VALUES(primary_color), accent_color = VALUES(accent_color), \
                bg_color = VALUES(bg_color), text_color = VALUES(text_color), \
                muted_text_color = VALUES(muted_text_color), font_pairing = VALUES(font_pairing), \
                hero_image_url = VALUES(hero_image_url), favicon_url = VALUES(favicon_url), \
                template = VALUES(template), header_html = VALUES(header_html), \
                meta_title = VALUES(meta_title), meta_description = VALUES(meta_description), \
                privacy_url = VALUES(privacy_url), terms_url = VALUES(terms_url), \
                ga_measurement_id = VALUES(ga_measurement_id), meta_pixel_id = VALUES(meta_pixel_id), \
                require_consent = VALUES(require_consent), notification_email = VALUES(notification_email), \
                email_notifications = VALUES(email_notifications)",
        )
        .bind(input.owner_id)
        .bind(input.business_id)
        .bind(&input.slug)
        .bind(&input.brand_name)
        .bind(opt_string(&input.tagline))
        .bind(opt_string(&input.about_blurb))
        .bind(opt_string(&input.logo_url))
        .bind(opt_string(&input.primary_color))
        .bind(opt_string(&input.accent_color))
        .bind(opt_string(&input.bg_color))
        .bind(opt_string(&input.text_color))
        .bind(opt_string(&input.muted_text_color))
        .bind(opt_string(&input.font_pairing))
        .bind(opt_string(&input.hero_image_url))
        .bind(opt_string(&input.favicon_url))
        .bind(&input.template)
        .bind(opt_string(&input.header_html))
        .bind(opt_string(&input.meta_title))
        .bind(opt_string(&input.meta_description))
        .bind(opt_string(&input.privacy_url))
        .bind(opt_string(&input.terms_url))
        .bind(opt_string(&input.ga_measurement_id))
        .bind(opt_string(&input.meta_pixel_id))
        .bind(input.require_consent)
        .bind(opt_string(&input.notification_email))
        .bind(input.email_notifications)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }

    // ── submissions ───────────────────────────────────────────────────

    pub async fn create_submission(&self, input: &SubmissionInput) -> AppResult<i64> {
        self.validate_required_answers(input.career_id, &input.answers_json)
            .await?;
        let result = sqlx::query(
            "INSERT INTO careers_submissions (career_id, owner_id, business_id, candidate_name, email, \
                phone, resume_url, cover_letter, answers_json) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(input.career_id)
        .bind(input.owner_id)
        .bind(input.business_id)
        .bind(&input.candidate_name)
        .bind(&input.email)
        .bind(opt_string(&input.phone))
        .bind(opt_string(&input.resume_url))
        .bind(opt_string(&input.cover_letter))
        .bind(opt_string(&input.answers_json))
        .execute(&self.pool)
        .await?;
        Ok(result.last_insert_id() as i64)
    }

    async fn validate_required_answers(&self, career_id: i64, answers_json: &str) -> AppResult<()> {
        let field_ids = sqlx::query_scalar::<_, i64>(
            "SELECT id FROM careers_form_fields WHERE career_id = ? AND required = true",
        )
        .bind(career_id)
        .fetch_all(&self.pool)
        .await?;
        let trimmed = answers_json.trim();
        let mut answers = std::collections::HashMap::new();
        if !trimmed.is_empty() && trimmed != "null" {
            match serde_json::from_str::<serde_json::Map<String, Value>>(trimmed) {
                Ok(map) => answers = map.into_iter().collect(),
                Err(_) => return Err(Error(ERR_INVALID_SUBMISSION_ANSWERS.into())),
            }
        }
        for field_id in field_ids {
            let Some(answer) = answers.get(&field_id.to_string()) else {
                return Err(Error(ERR_REQUIRED_ANSWER_MISSING.into()));
            };
            if empty_answer(answer) {
                return Err(Error(ERR_REQUIRED_ANSWER_MISSING.into()));
            }
        }
        Ok(())
    }

    pub async fn list_submissions(
        &self,
        business_id: i64,
        status: &str,
    ) -> AppResult<Vec<Submission>> {
        let rows = if !status.is_empty() {
            sqlx::query(
                "SELECT s.id, s.career_id, s.owner_id, s.business_id, s.candidate_name, s.email, \
                        COALESCE(s.phone, ''), COALESCE(s.resume_url, ''), COALESCE(s.cover_letter, ''), \
                        s.status, COALESCE(CAST(s.answers_json AS CHAR), ''), CAST(s.created_at AS DATETIME), \
                        CAST(s.updated_at AS DATETIME), COALESCE(c.title, '') \
                 FROM careers_submissions s LEFT JOIN careers c ON c.id = s.career_id \
                 WHERE s.business_id = ? AND s.status = ? ORDER BY s.created_at DESC, s.id DESC LIMIT 100",
            )
            .bind(business_id)
            .bind(status)
            .fetch_all(&self.pool)
            .await?
        } else {
            sqlx::query(
                "SELECT s.id, s.career_id, s.owner_id, s.business_id, s.candidate_name, s.email, \
                        COALESCE(s.phone, ''), COALESCE(s.resume_url, ''), COALESCE(s.cover_letter, ''), \
                        s.status, COALESCE(CAST(s.answers_json AS CHAR), ''), CAST(s.created_at AS DATETIME), \
                        CAST(s.updated_at AS DATETIME), COALESCE(c.title, '') \
                 FROM careers_submissions s LEFT JOIN careers c ON c.id = s.career_id \
                 WHERE s.business_id = ? ORDER BY s.created_at DESC, s.id DESC LIMIT 100",
            )
            .bind(business_id)
            .fetch_all(&self.pool)
            .await?
        };
        rows.into_iter().map(submission_from_row).collect()
    }

    pub async fn list_submissions_page(
        &self,
        business_id: i64,
        status: &str,
        limit: i32,
        offset: i32,
    ) -> AppResult<Vec<Submission>> {
        let rows = if !status.is_empty() {
            sqlx::query(
                "SELECT s.id, s.career_id, s.owner_id, s.business_id, s.candidate_name, s.email, \
                        COALESCE(s.phone, ''), COALESCE(s.resume_url, ''), COALESCE(s.cover_letter, ''), \
                        s.status, COALESCE(CAST(s.answers_json AS CHAR), ''), CAST(s.created_at AS DATETIME), \
                        CAST(s.updated_at AS DATETIME), COALESCE(c.title, '') \
                 FROM careers_submissions s LEFT JOIN careers c ON c.id = s.career_id \
                 WHERE s.business_id = ? AND s.status = ? \
                 ORDER BY s.created_at DESC, s.id DESC LIMIT ? OFFSET ?",
            )
            .bind(business_id)
            .bind(status)
            .bind(limit)
            .bind(offset)
            .fetch_all(&self.pool)
            .await?
        } else {
            sqlx::query(
                "SELECT s.id, s.career_id, s.owner_id, s.business_id, s.candidate_name, s.email, \
                        COALESCE(s.phone, ''), COALESCE(s.resume_url, ''), COALESCE(s.cover_letter, ''), \
                        s.status, COALESCE(CAST(s.answers_json AS CHAR), ''), CAST(s.created_at AS DATETIME), \
                        CAST(s.updated_at AS DATETIME), COALESCE(c.title, '') \
                 FROM careers_submissions s LEFT JOIN careers c ON c.id = s.career_id \
                 WHERE s.business_id = ? ORDER BY s.created_at DESC, s.id DESC LIMIT ? OFFSET ?",
            )
            .bind(business_id)
            .bind(limit)
            .bind(offset)
            .fetch_all(&self.pool)
            .await?
        };
        rows.into_iter().map(submission_from_row).collect()
    }

    /// Every submission in one read, so rows arriving mid-export can't shift or repeat others.
    pub async fn list_submissions_for_export(
        &self,
        business_id: i64,
        status: &str,
    ) -> AppResult<Vec<Submission>> {
        let mut query = QueryBuilder::<MySql>::new(
            "SELECT id, career_id, candidate_name, email, COALESCE(phone, ''), \
                    COALESCE(resume_url, ''), status, CAST(created_at AS DATETIME) \
             FROM careers_submissions WHERE business_id = ",
        );
        query.push_bind(business_id);
        if !status.is_empty() {
            query.push(" AND status = ").push_bind(status);
        }
        query.push(" ORDER BY careers_submissions.created_at DESC, id DESC");
        let rows = query.build().fetch_all(&self.pool).await?;
        rows.into_iter()
            .map(|row| {
                Ok(Submission {
                    id: row.try_get(0)?,
                    career_id: row.try_get(1)?,
                    candidate_name: row.try_get(2)?,
                    email: row.try_get(3)?,
                    phone: row.try_get(4)?,
                    resume_url: row.try_get(5)?,
                    status: row.try_get(6)?,
                    created_at: time_or_zero(row.try_get::<Option<NaiveDateTime>, _>(7)?),
                    ..Default::default()
                })
            })
            .collect()
    }

    pub async fn get_submission_resume_url(
        &self,
        business_id: i64,
        submission_id: i64,
    ) -> AppResult<String> {
        let value = sqlx::query_scalar::<_, String>(
            "SELECT COALESCE(resume_url, '') FROM careers_submissions WHERE id = ? AND business_id = ? LIMIT 1",
        )
        .bind(submission_id)
        .bind(business_id)
        .fetch_optional(&self.pool)
        .await?;
        value.ok_or_else(|| Error(ERR_NOT_FOUND.into()))
    }

    pub async fn update_submission_status(
        &self,
        business_id: i64,
        submission_id: i64,
        status: &str,
    ) -> AppResult<bool> {
        let result = sqlx::query(
            "UPDATE careers_submissions SET status = ? WHERE id = ? AND business_id = ?",
        )
        .bind(status)
        .bind(submission_id)
        .bind(business_id)
        .execute(&self.pool)
        .await?;
        Ok(result.rows_affected() > 0)
    }

    // ── form fields ───────────────────────────────────────────────────

    pub async fn list_form_fields(
        &self,
        business_id: i64,
        career_id: i64,
    ) -> AppResult<Vec<FormField>> {
        let rows = sqlx::query(
            "SELECT id, career_id, owner_id, business_id, kind, label, COALESCE(placeholder, ''), \
                    required, COALESCE(CAST(options_json AS CHAR), ''), position, \
                    CAST(created_at AS DATETIME), CAST(updated_at AS DATETIME) \
             FROM careers_form_fields WHERE business_id = ? AND career_id = ? \
             ORDER BY position ASC, id ASC LIMIT 100",
        )
        .bind(business_id)
        .bind(career_id)
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter().map(form_field_from_row).collect()
    }

    pub async fn list_form_fields_by_career(&self, career_id: i64) -> AppResult<Vec<FormField>> {
        let rows = sqlx::query(
            "SELECT id, career_id, owner_id, business_id, kind, label, COALESCE(placeholder, ''), \
                    required, COALESCE(CAST(options_json AS CHAR), ''), position, \
                    CAST(created_at AS DATETIME), CAST(updated_at AS DATETIME) \
             FROM careers_form_fields WHERE career_id = ? ORDER BY position ASC, id ASC LIMIT 100",
        )
        .bind(career_id)
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter().map(form_field_from_row).collect()
    }

    pub async fn get_form_field(&self, business_id: i64, field_id: i64) -> AppResult<FormField> {
        let row = sqlx::query(
            "SELECT id, career_id, owner_id, business_id, kind, label, COALESCE(placeholder, ''), \
                    required, COALESCE(CAST(options_json AS CHAR), ''), position, \
                    CAST(created_at AS DATETIME), CAST(updated_at AS DATETIME) \
             FROM careers_form_fields WHERE id = ? AND business_id = ? ORDER BY id ASC LIMIT 1",
        )
        .bind(field_id)
        .bind(business_id)
        .fetch_optional(&self.pool)
        .await?;
        match row {
            Some(row) => form_field_from_row(row),
            None => Err(Error(ERR_NOT_FOUND.into())),
        }
    }

    pub async fn create_form_field(&self, input: &FormFieldInput) -> AppResult<i64> {
        if input.draft_only {
            let mut tx = self.pool.begin().await?;
            lock_career_for_questions(&mut tx, input.business_id, input.career_id).await?;
            let id = insert_form_field(&mut tx, input).await?;
            tx.commit().await?;
            Ok(id)
        } else {
            let mut tx = self.pool.begin().await?;
            let id = insert_form_field(&mut tx, input).await?;
            tx.commit().await?;
            Ok(id)
        }
    }

    pub async fn update_form_field(&self, input: &FormFieldInput) -> AppResult<()> {
        let mut tx = self.pool.begin().await?;
        if input.draft_only {
            lock_career_for_questions(&mut tx, input.business_id, input.career_id).await?;
        }
        sqlx::query(
            "UPDATE careers_form_fields SET kind = ?, label = ?, placeholder = ?, required = ?, \
                options_json = ?, position = ? WHERE id = ? AND business_id = ?",
        )
        .bind(&input.kind)
        .bind(&input.label)
        .bind(opt_string(&input.placeholder))
        .bind(input.required)
        .bind(opt_string(&input.options_json))
        .bind(input.position)
        .bind(input.id)
        .bind(input.business_id)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }

    pub async fn delete_form_field(&self, field: &FormField, draft_only: bool) -> AppResult<()> {
        let mut tx = self.pool.begin().await?;
        if draft_only {
            lock_career_for_questions(&mut tx, field.business_id, field.career_id).await?;
        }
        let result =
            sqlx::query("DELETE FROM careers_form_fields WHERE id = ? AND business_id = ?")
                .bind(field.id)
                .bind(field.business_id)
                .execute(&mut *tx)
                .await?;
        if result.rows_affected() == 0 {
            return Err(Error(ERR_NOT_FOUND.into()));
        }
        tx.commit().await?;
        Ok(())
    }

    // ── sections ──────────────────────────────────────────────────────

    pub async fn list_sections(
        &self,
        business_id: i64,
        enabled_only: bool,
    ) -> AppResult<Vec<Section>> {
        let sql = if enabled_only {
            "SELECT id, owner_id, business_id, kind, COALESCE(title, ''), COALESCE(body, ''), \
                    COALESCE(media_url, ''), COALESCE(CAST(items_json AS CHAR), ''), position, enabled, \
                    CAST(created_at AS DATETIME), CAST(updated_at AS DATETIME) \
             FROM careers_sections WHERE business_id = ? AND enabled = true \
             ORDER BY position ASC, id ASC LIMIT 100"
        } else {
            "SELECT id, owner_id, business_id, kind, COALESCE(title, ''), COALESCE(body, ''), \
                    COALESCE(media_url, ''), COALESCE(CAST(items_json AS CHAR), ''), position, enabled, \
                    CAST(created_at AS DATETIME), CAST(updated_at AS DATETIME) \
             FROM careers_sections WHERE business_id = ? \
             ORDER BY position ASC, id ASC LIMIT 100"
        };
        let rows = sqlx::query(sql)
            .bind(business_id)
            .fetch_all(&self.pool)
            .await?;
        rows.into_iter().map(section_from_row).collect()
    }

    pub async fn get_section(&self, business_id: i64, section_id: i64) -> AppResult<Section> {
        let row = sqlx::query(
            "SELECT id, owner_id, business_id, kind, COALESCE(title, ''), COALESCE(body, ''), \
                    COALESCE(media_url, ''), COALESCE(CAST(items_json AS CHAR), ''), position, enabled, \
                    CAST(created_at AS DATETIME), CAST(updated_at AS DATETIME) \
             FROM careers_sections WHERE id = ? AND business_id = ? ORDER BY id ASC LIMIT 1",
        )
        .bind(section_id)
        .bind(business_id)
        .fetch_optional(&self.pool)
        .await?;
        match row {
            Some(row) => section_from_row(row),
            None => Err(Error(ERR_NOT_FOUND.into())),
        }
    }

    pub async fn create_section(&self, input: &SectionInput) -> AppResult<i64> {
        let result = sqlx::query(
            "INSERT INTO careers_sections (owner_id, business_id, kind, title, body, media_url, \
                items_json, position, enabled) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(input.owner_id)
        .bind(input.business_id)
        .bind(&input.kind)
        .bind(opt_string(&input.title))
        .bind(opt_string(&input.body))
        .bind(opt_string(&input.media_url))
        .bind(opt_string(&input.items_json))
        .bind(input.position)
        .bind(input.enabled)
        .execute(&self.pool)
        .await?;
        Ok(result.last_insert_id() as i64)
    }

    pub async fn update_section(&self, input: &SectionInput) -> AppResult<()> {
        sqlx::query(
            "UPDATE careers_sections SET kind = ?, title = ?, body = ?, media_url = ?, \
                items_json = ?, position = ?, enabled = ? WHERE id = ? AND business_id = ?",
        )
        .bind(&input.kind)
        .bind(opt_string(&input.title))
        .bind(opt_string(&input.body))
        .bind(opt_string(&input.media_url))
        .bind(opt_string(&input.items_json))
        .bind(input.position)
        .bind(input.enabled)
        .bind(input.id)
        .bind(input.business_id)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn reorder_sections(&self, business_id: i64, ordered_ids: &[i64]) -> AppResult<()> {
        // An id listed twice keeps its last position.
        let positions: BTreeMap<i64, i32> = ordered_ids
            .iter()
            .enumerate()
            .map(|(index, id)| (*id, index as i32))
            .collect();
        if positions.is_empty() {
            return Ok(());
        }
        let mut update =
            QueryBuilder::<MySql>::new("UPDATE careers_sections SET position = CASE id");
        for (id, position) in &positions {
            update.push(" WHEN ").push_bind(*id);
            update.push(" THEN ").push_bind(*position);
        }
        update
            .push(" ELSE position END WHERE business_id = ")
            .push_bind(business_id)
            .push(" AND id IN (");
        let mut ids = update.separated(", ");
        for id in positions.keys() {
            ids.push_bind(*id);
        }
        update.push(")");
        update.build().execute(&self.pool).await?;
        Ok(())
    }

    pub async fn delete_section(&self, business_id: i64, section_id: i64) -> AppResult<bool> {
        let result = sqlx::query("DELETE FROM careers_sections WHERE id = ? AND business_id = ?")
            .bind(section_id)
            .bind(business_id)
            .execute(&self.pool)
            .await?;
        Ok(result.rows_affected() > 0)
    }

    // ── career pages ──────────────────────────────────────────────────

    pub async fn get_active_careers(&self) -> AppResult<Vec<LegacyCareer>> {
        let result = sqlx::query(
            "SELECT id, title, COALESCE(department, ''), COALESCE(location, ''),                     COALESCE(employment_type, ''), COALESCE(work_mode, ''), COALESCE(seniority, ''),                     details, is_active FROM careers              WHERE is_active = true AND is_published = true              ORDER BY created_at DESC LIMIT 100",
        )
        .fetch_all(&self.pool)
        .await;
        let rows = match result {
            Ok(rows) => rows,
            Err(error) => {
                let text = error.to_string();
                if text.contains("doesn't exist") || text.contains("Unknown table") {
                    return Ok(Vec::new());
                }
                return Err(error.into());
            }
        };
        rows.into_iter()
            .map(|row| {
                Ok(LegacyCareer {
                    id: row.try_get(0)?,
                    title: row.try_get(1)?,
                    department: row.try_get(2)?,
                    location: row.try_get(3)?,
                    employment_type: row.try_get(4)?,
                    work_mode: row.try_get(5)?,
                    seniority: row.try_get(6)?,
                    details: row.try_get(7)?,
                    is_active: row.try_get(8)?,
                })
            })
            .collect()
    }

    pub async fn save_application(&self, input: &ApplicationInput) -> AppResult<i64> {
        let result = sqlx::query(
            "INSERT INTO voxire_career_applications                 (job_id, name, email, phone, work_history, education, experience_summary, cover_letter, cv_key)              VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(input.job_id)
        .bind(&input.name)
        .bind(&input.email)
        .bind(&input.phone)
        .bind(&input.work_history)
        .bind(&input.education)
        .bind(&input.experience_summary)
        .bind(&input.cover_letter)
        .bind(&input.cv_key)
        .execute(&self.pool)
        .await?;
        Ok(result.last_insert_id() as i64)
    }

    pub async fn count_career_jobs(&self, owner_id: i64) -> AppResult<i64> {
        Ok(sqlx::query_scalar::<_, i64>(
            "SELECT CAST(COUNT(*) AS SIGNED) FROM careers WHERE owner_id = ?",
        )
        .bind(owner_id)
        .fetch_one(&self.pool)
        .await?)
    }
}

fn empty_answer(answer: &Value) -> bool {
    match answer {
        Value::Null => true,
        Value::String(value) => value.trim().is_empty(),
        Value::Array(values) => values.is_empty(),
        Value::Object(values) => values.is_empty(),
        _ => false,
    }
}

async fn lock_career_for_questions(
    tx: &mut Transaction<'_, MySql>,
    business_id: i64,
    career_id: i64,
) -> AppResult<()> {
    let live = sqlx::query_scalar::<_, i64>(
        "SELECT CAST(is_published AS SIGNED) FROM careers WHERE id = ? AND business_id = ? FOR UPDATE",
    )
    .bind(career_id)
    .bind(business_id)
    .fetch_optional(&mut **tx)
    .await?;
    match live {
        None => Err(Error(ERR_NOT_FOUND.into())),
        Some(value) if value != 0 => Err(Error(ERR_CAREER_LIVE.into())),
        Some(_) => Ok(()),
    }
}

async fn insert_form_field(
    tx: &mut Transaction<'_, MySql>,
    input: &FormFieldInput,
) -> AppResult<i64> {
    let result = sqlx::query(
        "INSERT INTO careers_form_fields (career_id, owner_id, business_id, kind, label, \
            placeholder, required, options_json, position) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(input.career_id)
    .bind(input.owner_id)
    .bind(input.business_id)
    .bind(&input.kind)
    .bind(&input.label)
    .bind(opt_string(&input.placeholder))
    .bind(input.required)
    .bind(opt_string(&input.options_json))
    .bind(input.position)
    .execute(&mut **tx)
    .await?;
    Ok(result.last_insert_id() as i64)
}

fn career_from_row(row: MySqlRow) -> AppResult<RecruitCareer> {
    Ok(RecruitCareer {
        id: row.try_get(0)?,
        owner_id: row.try_get(1)?,
        business_id: row.try_get(2)?,
        slug: row.try_get(3)?,
        title: row.try_get(4)?,
        department: row.try_get(5)?,
        location: row.try_get(6)?,
        employment_type: row.try_get(7)?,
        work_mode: row.try_get(8)?,
        seniority: row.try_get(9)?,
        details: row.try_get(10)?,
        requirements: row.try_get(11)?,
        salary_min_cents: cents_from_opt(row.try_get::<Option<String>, _>(12)?),
        salary_max_cents: cents_from_opt(row.try_get::<Option<String>, _>(13)?),
        salary_currency: row.try_get(14)?,
        is_published: row.try_get::<bool, _>(15)?,
        is_active: row.try_get::<bool, _>(16)?,
        created_at: time_or_zero(row.try_get::<Option<NaiveDateTime>, _>(17)?),
        updated_at: time_or_zero(row.try_get::<Option<NaiveDateTime>, _>(18)?),
    })
}

fn customization_from_row(row: MySqlRow) -> AppResult<Customization> {
    Ok(Customization {
        id: row.try_get(0)?,
        owner_id: row.try_get(1)?,
        business_id: row.try_get(2)?,
        slug: row.try_get(3)?,
        brand_name: row.try_get(4)?,
        tagline: row.try_get(5)?,
        about_blurb: row.try_get(6)?,
        logo_url: row.try_get(7)?,
        primary_color: row.try_get(8)?,
        accent_color: row.try_get(9)?,
        bg_color: row.try_get(10)?,
        text_color: row.try_get(11)?,
        muted_text_color: row.try_get(12)?,
        font_pairing: row.try_get(13)?,
        hero_image_url: row.try_get(14)?,
        favicon_url: row.try_get(15)?,
        template: row.try_get(16)?,
        header_html: row.try_get(17)?,
        meta_title: row.try_get(18)?,
        meta_description: row.try_get(19)?,
        privacy_url: row.try_get(20)?,
        terms_url: row.try_get(21)?,
        ga_measurement_id: row.try_get(22)?,
        meta_pixel_id: row.try_get(23)?,
        require_consent: row.try_get(24)?,
        notification_email: row.try_get(25)?,
        email_notifications: row.try_get(26)?,
        created_at: time_or_zero(row.try_get::<Option<NaiveDateTime>, _>(27)?),
        updated_at: time_or_zero(row.try_get::<Option<NaiveDateTime>, _>(28)?),
    })
}

fn submission_from_row(row: MySqlRow) -> AppResult<Submission> {
    Ok(Submission {
        id: row.try_get(0)?,
        career_id: row.try_get(1)?,
        owner_id: row.try_get(2)?,
        business_id: row.try_get(3)?,
        candidate_name: row.try_get(4)?,
        email: row.try_get(5)?,
        phone: row.try_get(6)?,
        resume_url: row.try_get(7)?,
        cover_letter: row.try_get(8)?,
        status: row.try_get(9)?,
        answers_json: row.try_get(10)?,
        created_at: time_or_zero(row.try_get::<Option<NaiveDateTime>, _>(11)?),
        updated_at: time_or_zero(row.try_get::<Option<NaiveDateTime>, _>(12)?),
        career_title: row.try_get(13)?,
    })
}

fn form_field_from_row(row: MySqlRow) -> AppResult<FormField> {
    Ok(FormField {
        id: row.try_get(0)?,
        career_id: row.try_get(1)?,
        owner_id: row.try_get(2)?,
        business_id: row.try_get(3)?,
        kind: row.try_get(4)?,
        label: row.try_get(5)?,
        placeholder: row.try_get(6)?,
        required: row.try_get(7)?,
        options_json: row.try_get(8)?,
        position: row.try_get(9)?,
        created_at: time_or_zero(row.try_get::<Option<NaiveDateTime>, _>(10)?),
        updated_at: time_or_zero(row.try_get::<Option<NaiveDateTime>, _>(11)?),
    })
}

fn section_from_row(row: MySqlRow) -> AppResult<Section> {
    Ok(Section {
        id: row.try_get(0)?,
        owner_id: row.try_get(1)?,
        business_id: row.try_get(2)?,
        kind: row.try_get(3)?,
        title: row.try_get(4)?,
        body: row.try_get(5)?,
        media_url: row.try_get(6)?,
        items_json: row.try_get(7)?,
        position: row.try_get(8)?,
        enabled: row.try_get(9)?,
        created_at: time_or_zero(row.try_get::<Option<NaiveDateTime>, _>(10)?),
        updated_at: time_or_zero(row.try_get::<Option<NaiveDateTime>, _>(11)?),
    })
}

#[cfg(test)]
mod submission_tests;
