use std::collections::{HashMap, HashSet};

use chrono::{Duration as ChronoDuration, NaiveDateTime, Utc};
use sqlx::mysql::MySqlRow;
use sqlx::{MySql, MySqlPool, QueryBuilder, Row};

use onion_platform::email::same_address;

use crate::domain::*;

#[derive(Clone)]
pub struct Repository {
    pool: MySqlPool,
}

fn opt(value: &str) -> Option<&str> {
    if value.is_empty() {
        None
    } else {
        Some(value)
    }
}

fn opt_string(value: &str) -> Option<String> {
    if value.is_empty() {
        None
    } else {
        Some(value.to_string())
    }
}

fn opt_decimal(value: f64) -> Option<String> {
    if value == 0.0 {
        None
    } else {
        Some(format!("{value:.2}"))
    }
}

fn time_or_zero(value: Option<NaiveDateTime>) -> NaiveDateTime {
    value.unwrap_or_else(zero_time)
}

fn duplicate_key(error: &sqlx::Error) -> bool {
    if let Some(db) = error.as_database_error() {
        if db.code().as_deref() == Some("1062") {
            return true;
        }
        if db.message().contains("Duplicate entry") {
            return true;
        }
    }
    false
}

fn optional_schema_error(error: &sqlx::Error) -> bool {
    if let Some(db) = error.as_database_error() {
        matches!(db.code().as_deref(), Some("1054" | "1146"))
    } else {
        false
    }
}

/// The total when this page is the last one, so no separate count is needed.
fn total_from_page(rows: usize, limit: i32, offset: i32) -> Option<i64> {
    let rows = rows as i64;
    let complete = rows < i64::from(limit) && (rows > 0 || offset <= 0);
    complete.then_some(i64::from(offset.max(0)) + rows)
}

impl Repository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }
    pub fn pool(&self) -> &MySqlPool {
        &self.pool
    }

    pub async fn create_company_lead(&self, input: &CompanyLeadInput) -> AppResult<i64> {
        let result = sqlx::query(
            "INSERT INTO voxhire_company_leads (company_name, contact_name, contact_title, work_email, \
                phone, role, headcount, timeline, service, message, agency_opt_in) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&input.company_name)
        .bind(&input.contact_name)
        .bind(opt_string(&input.contact_title))
        .bind(&input.work_email)
        .bind(opt_string(&input.phone))
        .bind(&input.role)
        .bind(opt_string(&input.headcount))
        .bind(opt_string(&input.timeline))
        .bind(opt_string(&input.service))
        .bind(opt_string(&input.message))
        .bind(input.agency_opt_in)
        .execute(&self.pool)
        .await?;
        Ok(result.last_insert_id() as i64)
    }

    pub async fn create_talent_application(
        &self,
        input: &TalentApplicationInput,
    ) -> AppResult<i64> {
        let cv_status = if input.cv_upload_failed {
            "upload_failed"
        } else {
            "pending"
        };
        let cv_error = if input.cv_upload_failed && !input.cv_upload_error.is_empty() {
            Some(input.cv_upload_error.clone())
        } else {
            None
        };
        let result = sqlx::query(
            "INSERT INTO voxhire_talent_applications (full_name, email, phone, country_of_residence, \
                nationality, track, years_experience, notice_period, open_to, `current_role`, desired_roles, \
                salary_expectation, work_authorization, work_history, education, linkedin_url, portfolio_url, \
                pitch, consent, cv_key, cv_processing_status, cv_processing_error) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&input.full_name)
        .bind(&input.email)
        .bind(opt_string(&input.phone))
        .bind(opt_string(&input.country_of_residence))
        .bind(opt_string(&input.nationality))
        .bind(opt_string(&input.track))
        .bind(opt_string(&input.years_experience))
        .bind(opt_string(&input.notice_period))
        .bind(opt_string(&input.open_to))
        .bind(opt_string(&input.current_role))
        .bind(opt_string(&input.desired_roles))
        .bind(opt_string(&input.salary_expectation))
        .bind(opt_string(&input.work_authorization))
        .bind(opt_string(&input.work_history))
        .bind(opt_string(&input.education))
        .bind(opt_string(&input.linkedin_url))
        .bind(opt_string(&input.portfolio_url))
        .bind(opt_string(&input.pitch))
        .bind(input.consent)
        .bind(opt_string(&input.cv_key))
        .bind(cv_status)
        .bind(cv_error)
        .execute(&self.pool)
        .await?;
        Ok(result.last_insert_id() as i64)
    }

    pub async fn find_recent_talent_application_id(&self, email: &str) -> AppResult<i64> {
        let id = sqlx::query_scalar::<_, i64>(
            "SELECT id FROM voxhire_talent_applications \
             WHERE email = ? AND created_at >= NOW() - INTERVAL 10 MINUTE \
             ORDER BY id DESC LIMIT 1",
        )
        .bind(email)
        .fetch_optional(&self.pool)
        .await?;
        Ok(id.unwrap_or(0))
    }

    pub async fn create_career_application(
        &self,
        input: &CareerApplicationInput,
    ) -> AppResult<i64> {
        let cv_status = if input.cv_upload_failed {
            "upload_failed"
        } else {
            "pending"
        };
        let cv_error = if input.cv_upload_failed && !input.cv_upload_error.is_empty() {
            Some(input.cv_upload_error.clone())
        } else {
            None
        };
        let result = sqlx::query(
            "INSERT INTO voxire_career_applications (job_id, name, email, phone, location, \
                salary_expectation, work_history, education, experience_summary, cover_letter, \
                cv_key, status, cv_processing_status, cv_processing_error) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 'new', ?, ?)",
        )
        .bind(input.job_id)
        .bind(&input.name)
        .bind(&input.email)
        .bind(opt_string(&input.phone))
        .bind(opt_string(&input.location))
        .bind(opt_decimal(input.salary_expectation))
        .bind(opt_string(&input.work_history))
        .bind(opt_string(&input.education))
        .bind(opt_string(&input.experience_summary))
        .bind(opt_string(&input.cover_letter))
        .bind(opt_string(&input.cv_key))
        .bind(cv_status)
        .bind(cv_error)
        .execute(&self.pool)
        .await?;
        Ok(result.last_insert_id() as i64)
    }

    pub async fn find_recent_career_application_id(
        &self,
        job_id: i64,
        email: &str,
    ) -> AppResult<i64> {
        let id = sqlx::query_scalar::<_, i64>(
            "SELECT id FROM voxire_career_applications \
             WHERE job_id = ? AND email = ? AND created_at >= NOW() - INTERVAL 10 MINUTE \
             ORDER BY id DESC LIMIT 1",
        )
        .bind(job_id)
        .bind(email)
        .fetch_optional(&self.pool)
        .await?;
        Ok(id.unwrap_or(0))
    }

    // ── admins ────────────────────────────────────────────────────────

    pub async fn create_admin(
        &self,
        email: &str,
        password_hash: &str,
        name: &str,
    ) -> AppResult<i64> {
        let result =
            sqlx::query("INSERT INTO voxhire_admins (email, password_hash, name) VALUES (?, ?, ?)")
                .bind(email)
                .bind(password_hash)
                .bind(opt(name))
                .execute(&self.pool)
                .await;
        match result {
            Ok(result) => Ok(result.last_insert_id() as i64),
            Err(error) if duplicate_key(&error) => Err(AppError::AdminExists),
            Err(error) => Err(error.into()),
        }
    }

    pub async fn get_admin_by_email(&self, email: &str) -> AppResult<Admin> {
        let row = sqlx::query(
            "SELECT id, email, COALESCE(name, ''), password_hash, CAST(created_at AS DATETIME) \
             FROM voxhire_admins WHERE email = ?",
        )
        .bind(email)
        .fetch_optional(&self.pool)
        .await?;
        let admin = row.as_ref().map(admin_from_row).transpose()?;
        admin
            .filter(|admin| same_address(&admin.email, email))
            .ok_or(AppError::AdminNotFound)
    }

    pub async fn get_admin_by_id(&self, id: i64) -> AppResult<Admin> {
        let row = sqlx::query(
            "SELECT id, email, COALESCE(name, ''), password_hash, CAST(created_at AS DATETIME) \
             FROM voxhire_admins WHERE id = ?",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        match row {
            Some(row) => admin_from_row(&row),
            None => Err(AppError::AdminNotFound),
        }
    }

    pub async fn list_admins(&self) -> AppResult<Vec<Admin>> {
        let rows = sqlx::query(
            "SELECT id, email, COALESCE(name, ''), CAST(created_at AS DATETIME) \
             FROM voxhire_admins ORDER BY created_at DESC LIMIT 100",
        )
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|row| {
                Ok(Admin {
                    id: row.try_get(0)?,
                    email: row.try_get(1)?,
                    name: row.try_get(2)?,
                    password_hash: String::new(),
                    created_at: time_or_zero(row.try_get::<Option<NaiveDateTime>, _>(3)?),
                })
            })
            .collect()
    }

    pub async fn count_admins(&self) -> AppResult<i64> {
        Ok(
            sqlx::query_scalar::<_, i64>("SELECT CAST(COUNT(*) AS SIGNED) FROM voxhire_admins")
                .fetch_one(&self.pool)
                .await?,
        )
    }

    // ── openings ──────────────────────────────────────────────────────

    pub async fn list_openings_page(
        &self,
        owner_id: i64,
        limit: i32,
        offset: i32,
    ) -> AppResult<OpeningPage> {
        let rows = sqlx::query(
            "SELECT c.id, COALESCE(c.slug, ''), c.title, COALESCE(c.department, ''), \
                    COALESCE(c.location, ''), COALESCE(c.employment_type, ''), \
                    COALESCE(c.work_mode, ''), COALESCE(c.seniority, ''), COALESCE(c.details, ''), \
                    CAST(COALESCE(c.salary_min, 0) AS DOUBLE), CAST(COALESCE(c.salary_max, 0) AS DOUBLE), \
                    COALESCE(c.salary_currency, 'USD'), c.is_active, \
                    CAST(COALESCE(SUM(CASE WHEN a.status = 'new' THEN 1 ELSE 0 END), 0) AS SIGNED), \
                    CAST(COALESCE(COUNT(a.id), 0) AS SIGNED) \
             FROM (SELECT * FROM careers WHERE owner_id = ? \
                   ORDER BY is_active DESC, created_at DESC, id DESC LIMIT ? OFFSET ?) c \
             LEFT JOIN voxire_career_applications a ON a.job_id = c.id \
             GROUP BY c.id, c.slug, c.title, c.department, c.location, c.employment_type, \
                c.work_mode, c.seniority, c.details, c.salary_min, c.salary_max, \
                c.salary_currency, c.is_active, c.created_at \
             ORDER BY c.is_active DESC, c.created_at DESC, c.id DESC",
        )
        .bind(owner_id)
        .bind(limit)
        .bind(offset)
        .fetch_all(&self.pool)
        .await?;
        let openings = rows
            .into_iter()
            .map(|row| opening_from_row(&row))
            .collect::<AppResult<Vec<_>>>()?;
        let total = match total_from_page(openings.len(), limit, offset) {
            Some(total) => total,
            None => {
                sqlx::query_scalar::<_, i64>(
                    "SELECT CAST(COUNT(*) AS SIGNED) FROM careers WHERE owner_id = ?",
                )
                .bind(owner_id)
                .fetch_one(&self.pool)
                .await?
            }
        };
        Ok(OpeningPage {
            openings,
            total,
            limit,
            offset,
        })
    }

    async fn get_career_opening_by_id(&self, owner_id: i64, id: i64) -> AppResult<Opening> {
        let row = sqlx::query(
            "SELECT c.id, COALESCE(c.slug, ''), c.title, COALESCE(c.department, ''), \
                    COALESCE(c.location, ''), COALESCE(c.employment_type, ''), \
                    COALESCE(c.work_mode, ''), COALESCE(c.seniority, ''), COALESCE(c.details, ''), \
                    CAST(COALESCE(c.salary_min, 0) AS DOUBLE), CAST(COALESCE(c.salary_max, 0) AS DOUBLE), \
                    COALESCE(c.salary_currency, 'USD'), c.is_active, \
                    CAST(COALESCE(SUM(CASE WHEN a.status = 'new' THEN 1 ELSE 0 END), 0) AS SIGNED), \
                    CAST(COALESCE(COUNT(a.id), 0) AS SIGNED) \
             FROM careers c LEFT JOIN voxire_career_applications a ON a.job_id = c.id \
             WHERE c.owner_id = ? AND c.id = ? \
             GROUP BY c.id, c.slug, c.title, c.department, c.location, c.employment_type, \
                c.work_mode, c.seniority, c.details, c.salary_min, c.salary_max, \
                c.salary_currency, c.is_active",
        )
        .bind(owner_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        match row {
            Some(row) => opening_from_row(&row),
            None => Err(AppError::CareerNotFound),
        }
    }

    pub async fn get_opening(&self, owner_id: i64, id: i64) -> AppResult<Opening> {
        self.get_career_opening_by_id(owner_id, id).await
    }

    async fn unique_career_slug(
        &self,
        owner_id: i64,
        title: &str,
        exclude_id: i64,
    ) -> AppResult<String> {
        let base = slugify_career_title(title);
        let mut taken = HashSet::new();
        for index in 0..1000 {
            let slug = if index == 0 {
                base.clone()
            } else {
                format!("{base}-{}", index + 1)
            };
            if taken.contains(&slug) {
                continue;
            }
            let count = if exclude_id > 0 {
                sqlx::query_scalar::<_, i64>(
                    "SELECT CAST(COUNT(*) AS SIGNED) FROM careers WHERE owner_id = ? AND slug = ? AND id <> ?",
                )
                .bind(owner_id)
                .bind(&slug)
                .bind(exclude_id)
                .fetch_one(&self.pool)
                .await?
            } else {
                sqlx::query_scalar::<_, i64>(
                    "SELECT CAST(COUNT(*) AS SIGNED) FROM careers WHERE owner_id = ? AND slug = ?",
                )
                .bind(owner_id)
                .bind(&slug)
                .fetch_one(&self.pool)
                .await?
            };
            if count == 0 {
                return Ok(slug);
            }
            if index == 0 {
                // Slugs only hold letters, digits and dashes, so there is nothing to escape.
                taken = sqlx::query_scalar::<_, String>(
                    "SELECT slug FROM careers WHERE owner_id = ? AND id <> ? AND slug LIKE ?",
                )
                .bind(owner_id)
                .bind(exclude_id)
                .bind(format!("{base}-%"))
                .fetch_all(&self.pool)
                .await?
                .into_iter()
                .collect();
            }
        }
        Err(AppError::Other(format!(
            "could not generate unique career slug for {title:?}"
        )))
    }

    pub async fn create_career(&self, owner_id: i64, input: &CareerInput) -> AppResult<Opening> {
        let slug = self.unique_career_slug(owner_id, &input.title, 0).await?;
        let result = sqlx::query(
            "INSERT INTO careers (owner_id, slug, title, department, location, employment_type, \
                work_mode, seniority, details, salary_min, salary_max, salary_currency, is_active, is_published) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, TRUE, TRUE)",
        )
        .bind(owner_id)
        .bind(&slug)
        .bind(&input.title)
        .bind(opt_string(&input.department))
        .bind(opt_string(&input.location))
        .bind(opt_string(&input.employment_type))
        .bind(opt_string(&input.work_mode))
        .bind(opt_string(&input.seniority))
        .bind(&input.details)
        .bind(opt_decimal(input.salary_min))
        .bind(opt_decimal(input.salary_max))
        .bind(opt_string(&input.salary_currency))
        .execute(&self.pool)
        .await?;
        let id = result.last_insert_id() as i64;
        self.get_career_opening_by_id(owner_id, id).await
    }

    pub async fn update_career(&self, owner_id: i64, input: &CareerInput) -> AppResult<Opening> {
        let slug = self
            .unique_career_slug(owner_id, &input.title, input.id)
            .await?;
        sqlx::query(
            "UPDATE careers SET slug = ?, title = ?, department = ?, location = ?, \
                employment_type = ?, work_mode = ?, seniority = ?, details = ?, \
                salary_min = ?, salary_max = ?, salary_currency = ? \
             WHERE id = ? AND owner_id = ?",
        )
        .bind(&slug)
        .bind(&input.title)
        .bind(opt_string(&input.department))
        .bind(opt_string(&input.location))
        .bind(opt_string(&input.employment_type))
        .bind(opt_string(&input.work_mode))
        .bind(opt_string(&input.seniority))
        .bind(&input.details)
        .bind(opt_decimal(input.salary_min))
        .bind(opt_decimal(input.salary_max))
        .bind(opt_string(&input.salary_currency))
        .bind(input.id)
        .bind(owner_id)
        .execute(&self.pool)
        .await?;
        self.get_career_opening_by_id(owner_id, input.id).await
    }

    pub async fn set_career_active(
        &self,
        owner_id: i64,
        id: i64,
        active: bool,
    ) -> AppResult<Opening> {
        sqlx::query(
            "UPDATE careers SET is_active = ?, is_published = ? WHERE id = ? AND owner_id = ?",
        )
        .bind(active)
        .bind(active)
        .bind(id)
        .bind(owner_id)
        .execute(&self.pool)
        .await?;
        self.get_career_opening_by_id(owner_id, id).await
    }

    // ── leads / applications / candidates ─────────────────────────────

    pub async fn list_company_leads(&self) -> AppResult<Vec<Lead>> {
        let rows = sqlx::query(
            "SELECT id, company_name, contact_name, COALESCE(contact_title,''), work_email, \
                    COALESCE(phone,''), role, COALESCE(headcount,''), COALESCE(timeline,''), \
                    COALESCE(service,''), COALESCE(message,''), agency_opt_in, status, \
                    CAST(created_at AS DATETIME) \
             FROM voxhire_company_leads ORDER BY created_at DESC LIMIT 100",
        )
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter().map(|row| lead_from_row(&row)).collect()
    }

    pub async fn list_applications(
        &self,
        owner_id: i64,
        filter: &ApplicationFilter,
    ) -> AppResult<(Vec<Application>, i64)> {
        let mut where_parts: Vec<String> = vec![
            "job_id = ?".into(),
            "job_id IN (SELECT id FROM careers WHERE owner_id = ?)".into(),
        ];
        let mut args: Vec<String> = Vec::new();
        if !filter.location.trim().is_empty() {
            where_parts.push("location LIKE ?".into());
            args.push(format!("%{}%", filter.location.trim()));
        }
        if !filter.query.trim().is_empty() {
            let (clause, search_args) = application_search_predicate(filter.query.trim());
            where_parts.push(clause);
            args.extend(search_args);
        }
        let where_sql = where_parts.join(" AND ");
        let order = match filter.sort.as_str() {
            "salary_asc" => {
                "salary_expectation IS NULL, salary_expectation ASC, created_at DESC, id DESC"
            }
            "salary_desc" => "salary_expectation DESC, created_at DESC, id DESC",
            _ => "created_at DESC, id DESC",
        };
        let limit = if filter.limit <= 0 {
            20
        } else if filter.limit > 100 {
            100
        } else {
            filter.limit
        };
        let list_sql = format!(
            "SELECT id, job_id, name, email, COALESCE(phone,''), COALESCE(location,''), \
                    CAST(COALESCE(salary_expectation,0) AS DOUBLE), COALESCE(salary_currency,'USD'), \
                    status, COALESCE(work_history,''), COALESCE(education,''), \
                    COALESCE(experience_summary,''), COALESCE(cover_letter,''), \
                    CAST((cv_key IS NOT NULL AND cv_key <> '') AS SIGNED), \
                    COALESCE(cv_processing_status,'pending'), COALESCE(cv_processing_error,''), \
                    COALESCE(cv_summary,''), COALESCE(cv_extracted_text,''), COALESCE(cv_profile_json,''), \
                    CAST(cv_processed_at AS DATETIME), COALESCE(review_rating,0), COALESCE(review_notes,''), \
                    COALESCE(next_step,''), CAST(reviewed_at AS DATETIME), CAST(created_at AS DATETIME) \
             FROM voxire_career_applications WHERE {where_sql} ORDER BY {order} LIMIT ? OFFSET ?"
        );
        let mut list_query = sqlx::query(sqlx::AssertSqlSafe(list_sql.as_str()))
            .bind(filter.job_id)
            .bind(owner_id);
        for value in &args {
            list_query = list_query.bind(value.as_str());
        }
        let rows = list_query
            .bind(limit)
            .bind(filter.offset)
            .fetch_all(&self.pool)
            .await?;
        let total = match total_from_page(rows.len(), limit, filter.offset) {
            Some(total) => total,
            None => {
                let count_sql = format!(
                    "SELECT CAST(COUNT(*) AS SIGNED) FROM voxire_career_applications WHERE {where_sql}"
                );
                let mut count_query =
                    sqlx::query_scalar::<_, i64>(sqlx::AssertSqlSafe(count_sql.as_str()))
                        .bind(filter.job_id)
                        .bind(owner_id);
                for value in &args {
                    count_query = count_query.bind(value.as_str());
                }
                count_query.fetch_one(&self.pool).await?
            }
        };
        let mut apps = Vec::with_capacity(rows.len());
        for row in rows {
            let salary: f64 = row.try_get(6)?;
            let has_cv: i64 = row.try_get(13)?;
            let cv_processed_at: Option<NaiveDateTime> = row.try_get(19)?;
            let reviewed_at: Option<NaiveDateTime> = row.try_get(23)?;
            let created_at: Option<NaiveDateTime> = row.try_get(24)?;
            let cv_extracted: String = row.try_get(17)?;
            let cv_summary: String = row.try_get(16)?;
            apps.push(Application {
                id: row.try_get(0)?,
                job_id: row.try_get(1)?,
                name: row.try_get(2)?,
                email: row.try_get(3)?,
                phone: row.try_get(4)?,
                location: row.try_get(5)?,
                salary_expectation: salary,
                salary_currency: row.try_get(7)?,
                status: row.try_get(8)?,
                work_history: row.try_get(9)?,
                education: row.try_get(10)?,
                experience_summary: row.try_get(11)?,
                cover_letter: row.try_get(12)?,
                has_cv: has_cv != 0,
                cv_processing_status: row.try_get(14)?,
                cv_processing_error: row.try_get(15)?,
                cv_summary: cv_summary.clone(),
                cv_search_excerpt: cv_search_excerpt(
                    filter.query.trim(),
                    &cv_summary,
                    &cv_extracted,
                ),
                cv_profile: parse_cv_profile_json(&row.try_get::<String, _>(18)?),
                cv_processed_at,
                review_rating: row.try_get(20)?,
                review_notes: row.try_get(21)?,
                next_step: row.try_get(22)?,
                reviewed_at,
                created_at: time_or_zero(created_at),
                ..Default::default()
            });
        }
        Ok((apps, total))
    }

    pub async fn update_application_status(
        &self,
        owner_id: i64,
        id: i64,
        status: &str,
    ) -> AppResult<()> {
        sqlx::query(
            "UPDATE voxire_career_applications a JOIN careers c ON c.id = a.job_id AND c.owner_id = ? \
             SET a.status = ? WHERE a.id = ?",
        )
        .bind(owner_id)
        .bind(status)
        .bind(id)
        .execute(&self.pool)
        .await?;
        if !self.application_exists(owner_id, id).await? {
            return Err(AppError::ApplicationNotFound);
        }
        let _ = self
            .record_application_event(id, "status", "Status changed", status)
            .await;
        Ok(())
    }

    pub async fn update_application_review(
        &self,
        owner_id: i64,
        id: i64,
        input: &ApplicationReviewInput,
    ) -> AppResult<()> {
        sqlx::query(
            "UPDATE voxire_career_applications a JOIN careers c ON c.id = a.job_id AND c.owner_id = ? \
             SET a.status = CASE WHEN ? <> '' THEN ? ELSE a.status END, \
                 a.review_rating = ?, a.review_notes = ?, a.next_step = ?, \
                 a.reviewed_at = CURRENT_TIMESTAMP WHERE a.id = ?",
        )
        .bind(owner_id)
        .bind(&input.status)
        .bind(&input.status)
        .bind(input.review_rating)
        .bind(opt_string(&input.review_notes))
        .bind(opt_string(&input.next_step))
        .bind(id)
        .execute(&self.pool)
        .await?;
        if !self.application_exists(owner_id, id).await? {
            return Err(AppError::ApplicationNotFound);
        }
        let detail = if input.review_notes.trim().is_empty() {
            input.next_step.clone()
        } else {
            input.review_notes.clone()
        };
        let _ = self
            .record_application_event(id, "review", "Recruiter review saved", &detail)
            .await;
        Ok(())
    }

    pub async fn get_application_cv_key(&self, owner_id: i64, id: i64) -> AppResult<String> {
        let key = sqlx::query_scalar::<_, String>(
            "SELECT COALESCE(a.cv_key, '') FROM voxire_career_applications a \
             JOIN careers c ON c.id = a.job_id AND c.owner_id = ? WHERE a.id = ?",
        )
        .bind(owner_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        key.ok_or(AppError::ApplicationNotFound)
    }

    pub async fn list_application_timeline(
        &self,
        owner_id: i64,
        id: i64,
    ) -> AppResult<Vec<TimelineEvent>> {
        let meta = sqlx::query(
            "SELECT CAST(a.created_at AS DATETIME), COALESCE(a.cv_processing_status, 'pending'), \
                    COALESCE(a.cv_processing_error, ''), CAST(a.cv_processed_at AS DATETIME), \
                    CAST(a.reviewed_at AS DATETIME) \
             FROM voxire_career_applications a JOIN careers c ON c.id = a.job_id AND c.owner_id = ? \
             WHERE a.id = ?",
        )
        .bind(owner_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        let Some(meta) = meta else {
            return Err(AppError::ApplicationNotFound);
        };
        let created_at: Option<NaiveDateTime> = meta.try_get(0)?;
        let cv_status: String = meta.try_get(1)?;
        let cv_error: String = meta.try_get(2)?;
        let cv_processed_at: Option<NaiveDateTime> = meta.try_get(3)?;
        let reviewed_at: Option<NaiveDateTime> = meta.try_get(4)?;
        let mut events = vec![TimelineEvent {
            kind: "application".into(),
            title: "Application submitted".into(),
            detail: String::new(),
            created_at: time_or_zero(created_at),
        }];
        if let Some(processed_at) = cv_processed_at {
            let title = if cv_status == "error" {
                "CV extraction failed"
            } else {
                "CV processed"
            };
            events.push(TimelineEvent {
                kind: "cv".into(),
                title: title.into(),
                detail: cv_error,
                created_at: processed_at,
            });
        }
        if let Some(reviewed_at) = reviewed_at {
            events.push(TimelineEvent {
                kind: "review".into(),
                title: "Recruiter review saved".into(),
                detail: String::new(),
                created_at: reviewed_at,
            });
        }
        let recorded_rows = sqlx::query(
            "SELECT e.kind, e.title, COALESCE(e.detail, ''), CAST(e.created_at AS DATETIME) \
             FROM voxhire_application_events e \
             JOIN voxire_career_applications a ON a.id = e.application_id \
             JOIN careers c ON c.id = a.job_id AND c.owner_id = ? \
             WHERE e.application_id = ? ORDER BY e.created_at DESC",
        )
        .bind(owner_id)
        .bind(id)
        .fetch_all(&self.pool)
        .await?;
        for row in recorded_rows {
            events.push(TimelineEvent {
                kind: row.try_get(0)?,
                title: row.try_get(1)?,
                detail: row.try_get(2)?,
                created_at: time_or_zero(row.try_get::<Option<NaiveDateTime>, _>(3)?),
            });
        }
        let task_rows = sqlx::query(
            "SELECT t.title, t.status, CAST(t.created_at AS DATETIME), CAST(t.completed_at AS DATETIME) \
             FROM voxhire_follow_up_tasks t \
             JOIN voxire_career_applications a ON a.id = t.application_id \
             JOIN careers c ON c.id = a.job_id AND c.owner_id = ? \
             WHERE t.application_id = ?",
        )
        .bind(owner_id)
        .bind(id)
        .fetch_all(&self.pool)
        .await?;
        for row in task_rows {
            let title: String = row.try_get(0)?;
            let status: String = row.try_get(1)?;
            let created_at: Option<NaiveDateTime> = row.try_get(2)?;
            let completed_at: Option<NaiveDateTime> = row.try_get(3)?;
            events.push(TimelineEvent {
                kind: "task".into(),
                title: "Task opened".into(),
                detail: title.clone(),
                created_at: time_or_zero(created_at),
            });
            if let Some(completed_at) = completed_at {
                events.push(TimelineEvent {
                    kind: "task".into(),
                    title: "Task completed".into(),
                    detail: title,
                    created_at: completed_at,
                });
            } else if status != "open" {
                if let Some(last) = events.last_mut() {
                    last.title = format!("Task {status}");
                }
            }
        }
        let shortlist_rows = sqlx::query(
            "SELECT s.name, i.sort_order, CAST(i.created_at AS DATETIME) \
             FROM voxhire_shortlist_items i \
             JOIN voxhire_shortlists s ON s.id = i.shortlist_id \
             JOIN voxire_career_applications a ON a.id = i.application_id \
             JOIN careers c ON c.id = a.job_id AND c.owner_id = ? \
             WHERE i.application_id = ?",
        )
        .bind(owner_id)
        .bind(id)
        .fetch_all(&self.pool)
        .await?;
        for row in shortlist_rows {
            let name: String = row.try_get(0)?;
            let sort_order: i32 = row.try_get(1)?;
            let created_at: Option<NaiveDateTime> = row.try_get(2)?;
            events.push(TimelineEvent {
                kind: "shortlist".into(),
                title: "Added to shortlist".into(),
                detail: format!("{name} · rank {sort_order}"),
                created_at: time_or_zero(created_at),
            });
        }
        events.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        Ok(events)
    }

    pub async fn list_candidates(
        &self,
        owner_id: i64,
        filter: &CandidateFilter,
    ) -> AppResult<(Vec<Candidate>, i64)> {
        let limit = if filter.limit <= 0 {
            50
        } else if filter.limit > 200 {
            200
        } else {
            filter.limit
        };
        let offset = filter.offset.max(0);
        // Pick the page from small columns first: CV text is large and only the page needs it.
        let keys = self
            .candidate_page_keys(owner_id, filter, limit, offset)
            .await?;
        let total = match total_from_page(keys.len(), limit, offset) {
            Some(total) => total,
            None => self.count_candidates(owner_id, filter).await?,
        };
        if keys.is_empty() {
            return Ok((Vec::new(), total));
        }
        let mut list = QueryBuilder::<MySql>::new(
            "SELECT source, id, application_id, job_id, opening_title, name, email, phone, location, \
                    track, current_role, desired_roles, status, cv_processing_status, cv_processing_error, \
                    cv_summary, cv_extracted_text, cv_profile_json, CAST(created_at AS DATETIME), \
                    CAST(cv_processed_at AS DATETIME) FROM (",
        );
        push_with_owner(&mut list, CANDIDATE_UNION, owner_id);
        list.push(") candidates WHERE ");
        push_source_keys(&mut list, &keys);
        list.push(" ORDER BY candidates.created_at DESC, source, id DESC");
        let rows = list.build().fetch_all(&self.pool).await?;
        let mut candidates = Vec::with_capacity(rows.len());
        for row in rows {
            let cv_summary: String = row.try_get(15)?;
            let extracted: String = row.try_get(16)?;
            let profile: String = row.try_get(17)?;
            let created_at: Option<NaiveDateTime> = row.try_get(18)?;
            let cv_processed_at: Option<NaiveDateTime> = row.try_get(19)?;
            candidates.push(Candidate {
                source: row.try_get(0)?,
                id: row.try_get(1)?,
                application_id: row.try_get(2)?,
                job_id: row.try_get(3)?,
                opening_title: row.try_get(4)?,
                name: row.try_get(5)?,
                email: row.try_get(6)?,
                phone: row.try_get(7)?,
                location: row.try_get(8)?,
                track: row.try_get(9)?,
                current_role: row.try_get(10)?,
                desired_roles: row.try_get(11)?,
                status: row.try_get(12)?,
                cv_processing_status: row.try_get(13)?,
                cv_processing_error: row.try_get(14)?,
                cv_summary: cv_summary.clone(),
                cv_search_excerpt: cv_search_excerpt(filter.query.trim(), &cv_summary, &extracted),
                cv_profile: parse_cv_profile_json(&profile),
                created_at: time_or_zero(created_at),
                cv_processed_at,
                ..Default::default()
            });
        }
        Ok((candidates, total))
    }

    async fn candidate_page_keys(
        &self,
        owner_id: i64,
        filter: &CandidateFilter,
        limit: i32,
        offset: i32,
    ) -> AppResult<Vec<(String, i64)>> {
        let mut query = QueryBuilder::<MySql>::new("SELECT source, id FROM (");
        if let Some(branches) = CandidateBranches::from_filter(filter) {
            // Each side only needs its own newest rows to fill the page.
            branches.push(&mut query, owner_id, |query, alias| {
                query
                    .push(format!(
                        " ORDER BY {alias}.created_at DESC, {alias}.id DESC LIMIT "
                    ))
                    .push_bind(i64::from(limit) + i64::from(offset));
            });
            query.push(") candidates");
        } else {
            push_with_owner(&mut query, CANDIDATE_UNION, owner_id);
            query.push(") candidates WHERE ");
            push_candidate_filter(&mut query, filter);
        }
        query
            .push(" ORDER BY created_at DESC, source, id DESC LIMIT ")
            .push_bind(limit)
            .push(" OFFSET ")
            .push_bind(offset);
        Ok(query.build_query_as().fetch_all(&self.pool).await?)
    }

    async fn count_candidates(&self, owner_id: i64, filter: &CandidateFilter) -> AppResult<i64> {
        let mut query = QueryBuilder::<MySql>::new("SELECT CAST(COUNT(*) AS SIGNED) FROM (");
        if let Some(branches) = CandidateBranches::from_filter(filter) {
            branches.push(&mut query, owner_id, |_, _| {});
            query.push(") candidates");
        } else {
            push_with_owner(&mut query, CANDIDATE_UNION, owner_id);
            query.push(") candidates WHERE ");
            push_candidate_filter(&mut query, filter);
        }
        Ok(query.build_query_scalar().fetch_one(&self.pool).await?)
    }

    pub async fn list_cv_jobs(
        &self,
        owner_id: i64,
        filter: &CandidateFilter,
    ) -> AppResult<Vec<CVJob>> {
        let limit = if filter.limit <= 0 {
            100
        } else if filter.limit > 250 {
            250
        } else {
            filter.limit
        };
        let order = " ORDER BY \
             CASE cv_processing_status WHEN 'error' THEN 0 WHEN 'pending' THEN 1 ELSE 2 END, \
             cv_jobs.created_at ASC, source, id";
        let mut query = QueryBuilder::<MySql>::new("SELECT source, id FROM (");
        if let Some(branches) = CandidateBranches::from_filter(filter) {
            branches.push(&mut query, owner_id, |query, alias| {
                query.push(format!(" AND {alias}.cv_key <> ''"));
            });
            query.push(") cv_jobs");
        } else {
            push_with_owner(&mut query, CV_JOB_UNION, owner_id);
            query.push(") cv_jobs WHERE ");
            push_candidate_filter(&mut query, filter);
            query.push(" AND cv_key <> ''");
        }
        query.push(order).push(" LIMIT ").push_bind(limit);
        let keys: Vec<(String, i64)> = query.build_query_as().fetch_all(&self.pool).await?;
        if keys.is_empty() {
            return Ok(Vec::new());
        }
        let mut list = QueryBuilder::<MySql>::new(
            "SELECT source, id, name, email, role, cv_key, cv_processing_status, \
                    cv_processing_error, cv_summary, cv_profile_json, CAST(created_at AS DATETIME), \
                    CAST(cv_processed_at AS DATETIME) FROM (",
        );
        push_with_owner(&mut list, CV_JOB_UNION, owner_id);
        list.push(") cv_jobs WHERE ");
        push_source_keys(&mut list, &keys);
        list.push(order);
        let rows = list.build().fetch_all(&self.pool).await?;
        let mut jobs = Vec::with_capacity(rows.len());
        for row in rows {
            let profile: String = row.try_get(9)?;
            let created_at: Option<NaiveDateTime> = row.try_get(10)?;
            let processed_at: Option<NaiveDateTime> = row.try_get(11)?;
            jobs.push(CVJob {
                source: row.try_get(0)?,
                id: row.try_get(1)?,
                name: row.try_get(2)?,
                email: row.try_get(3)?,
                role: row.try_get(4)?,
                cv_key: row.try_get(5)?,
                cv_processing_status: row.try_get(6)?,
                cv_processing_error: row.try_get(7)?,
                cv_summary: row.try_get(8)?,
                cv_profile: parse_cv_profile_json(&profile),
                created_at: time_or_zero(created_at),
                cv_processed_at: processed_at,
            });
        }
        Ok(jobs)
    }

    pub async fn retry_cv_processing(&self, owner_id: i64, source: &str, id: i64) -> AppResult<()> {
        let affected = match source {
            "talent" => sqlx::query(
                "UPDATE voxhire_talent_applications \
                     SET cv_processing_status = 'pending', cv_processing_error = NULL, \
                         cv_extracted_text = NULL, cv_summary = NULL, cv_profile_json = NULL, \
                         cv_processed_at = NULL \
                     WHERE id = ? AND cv_key IS NOT NULL AND cv_key <> ''",
            )
            .bind(id)
            .execute(&self.pool)
            .await?
            .rows_affected(),
            "career" => {
                let affected = sqlx::query(
                    "UPDATE voxire_career_applications a \
                     JOIN careers c ON c.id = a.job_id AND c.owner_id = ? \
                     SET a.cv_processing_status = 'pending', a.cv_processing_error = NULL, \
                         a.cv_extracted_text = NULL, a.cv_summary = NULL, a.cv_profile_json = NULL, \
                         a.cv_processed_at = NULL \
                     WHERE a.id = ? AND a.cv_key IS NOT NULL AND a.cv_key <> ''",
                )
                .bind(owner_id)
                .bind(id)
                .execute(&self.pool)
                .await?
                .rows_affected();
                if affected > 0 {
                    let _ = self
                        .record_application_event(id, "cv_retry", "CV queued for reprocessing", "")
                        .await;
                }
                affected
            }
            _ => return Err(AppError::InvalidInput("invalid cv source")),
        };
        if affected == 0 {
            return Err(AppError::ApplicationNotFound);
        }
        Ok(())
    }

    // ── tasks ─────────────────────────────────────────────────────────

    pub async fn list_tasks(&self, owner_id: i64, status: &str) -> AppResult<Vec<Task>> {
        let filter_status = if status.is_empty() || status == "all" {
            None
        } else {
            Some(status.to_string())
        };
        let rows = sqlx::query(
            "SELECT t.id, t.application_id, a.job_id, COALESCE(c.title, ''), a.name, a.email, \
                    t.title, t.status, CAST(t.due_at AS DATETIME), CAST(t.completed_at AS DATETIME), \
                    CAST(t.created_at AS DATETIME) \
             FROM voxhire_follow_up_tasks t \
             JOIN voxire_career_applications a ON a.id = t.application_id \
             JOIN careers c ON c.id = a.job_id AND c.owner_id = ? \
             WHERE (? IS NULL OR t.status = ?) \
             ORDER BY CASE t.status WHEN 'open' THEN 0 WHEN 'done' THEN 2 ELSE 1 END, \
                      t.due_at IS NULL, t.due_at ASC, t.created_at DESC",
        )
        .bind(owner_id)
        .bind(filter_status.clone())
        .bind(filter_status)
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter().map(|row| task_from_row(&row)).collect()
    }

    pub async fn upsert_task(&self, owner_id: i64, input: &TaskInput) -> AppResult<Task> {
        if !self
            .application_exists(owner_id, input.application_id)
            .await?
        {
            return Err(AppError::ApplicationNotFound);
        }
        let status = if input.status.is_empty() {
            "open"
        } else {
            &input.status
        };
        let result = sqlx::query(
            "INSERT INTO voxhire_follow_up_tasks (application_id, title, status, due_at) \
             VALUES (?, ?, ?, ?) \
             ON DUPLICATE KEY UPDATE \
                status = VALUES(status), due_at = VALUES(due_at), \
                completed_at = CASE WHEN VALUES(status) = 'done' THEN COALESCE(completed_at, CURRENT_TIMESTAMP) ELSE NULL END, \
                id = LAST_INSERT_ID(id)",
        )
        .bind(input.application_id)
        .bind(&input.title)
        .bind(status)
        .bind(input.due_at)
        .execute(&self.pool)
        .await?;
        let id = result.last_insert_id() as i64;
        let _ = self
            .record_application_event(
                input.application_id,
                "task",
                "Follow-up task set",
                &input.title,
            )
            .await;
        self.get_task_by_id(owner_id, id).await
    }

    pub async fn update_task(&self, owner_id: i64, input: &TaskInput) -> AppResult<Task> {
        sqlx::query(
            "UPDATE voxhire_follow_up_tasks t \
             JOIN voxire_career_applications a ON a.id = t.application_id \
             JOIN careers c ON c.id = a.job_id AND c.owner_id = ? \
             SET t.title = CASE WHEN ? <> '' THEN ? ELSE t.title END, \
                 t.status = CASE WHEN ? <> '' THEN ? ELSE t.status END, \
                 t.due_at = CASE WHEN ? THEN ? ELSE t.due_at END, \
                 t.completed_at = CASE \
                   WHEN ? = 'done' THEN COALESCE(t.completed_at, CURRENT_TIMESTAMP) \
                   WHEN ? = 'open' THEN NULL \
                   ELSE t.completed_at \
                 END \
             WHERE t.id = ?",
        )
        .bind(owner_id)
        .bind(&input.title)
        .bind(&input.title)
        .bind(&input.status)
        .bind(&input.status)
        .bind(input.due_at_set)
        .bind(input.due_at)
        .bind(&input.status)
        .bind(&input.status)
        .bind(input.id)
        .execute(&self.pool)
        .await?;
        let count = sqlx::query_scalar::<_, i64>(
            "SELECT CAST(COUNT(*) AS SIGNED) FROM voxhire_follow_up_tasks t \
             JOIN voxire_career_applications a ON a.id = t.application_id \
             JOIN careers c ON c.id = a.job_id AND c.owner_id = ? \
             WHERE t.id = ?",
        )
        .bind(owner_id)
        .bind(input.id)
        .fetch_one(&self.pool)
        .await?;
        if count == 0 {
            return Err(AppError::ApplicationNotFound);
        }
        let task = self.get_task_by_id(owner_id, input.id).await?;
        let _ = self
            .record_application_event(
                task.application_id,
                "task",
                "Follow-up task updated",
                &task.title,
            )
            .await;
        Ok(task)
    }

    async fn get_task_by_id(&self, owner_id: i64, id: i64) -> AppResult<Task> {
        let row = sqlx::query(
            "SELECT t.id, t.application_id, a.job_id, COALESCE(c.title, ''), a.name, a.email, \
                    t.title, t.status, CAST(t.due_at AS DATETIME), CAST(t.completed_at AS DATETIME), \
                    CAST(t.created_at AS DATETIME) \
             FROM voxhire_follow_up_tasks t \
             JOIN voxire_career_applications a ON a.id = t.application_id \
             JOIN careers c ON c.id = a.job_id AND c.owner_id = ? \
             WHERE t.id = ?",
        )
        .bind(owner_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        match row {
            Some(row) => task_from_row(&row),
            None => Err(AppError::ApplicationNotFound),
        }
    }

    // ── shortlists ────────────────────────────────────────────────────

    pub async fn list_shortlists(&self, owner_id: i64, job_id: i64) -> AppResult<Vec<Shortlist>> {
        self.find_shortlists(owner_id, job_id, None).await
    }

    async fn find_shortlists(
        &self,
        owner_id: i64,
        job_id: i64,
        shortlist_id: Option<i64>,
    ) -> AppResult<Vec<Shortlist>> {
        let job_filter = if job_id > 0 { Some(job_id) } else { None };
        let rows = sqlx::query(
            "SELECT s.id, s.job_id, COALESCE(c.title, ''), s.name, s.status, \
                    COALESCE(s.notes, ''), CAST(s.created_at AS DATETIME), CAST(s.updated_at AS DATETIME) \
             FROM voxhire_shortlists s \
             JOIN careers c ON c.id = s.job_id AND c.owner_id = ? \
             WHERE (? IS NULL OR s.job_id = ?) AND (? IS NULL OR s.id = ?) \
             ORDER BY s.updated_at DESC, s.id",
        )
        .bind(owner_id)
        .bind(job_filter)
        .bind(job_filter)
        .bind(shortlist_id)
        .bind(shortlist_id)
        .fetch_all(&self.pool)
        .await?;
        let mut shortlists = Vec::with_capacity(rows.len());
        for row in rows {
            let id: i64 = row.try_get(0)?;
            let created_at: Option<NaiveDateTime> = row.try_get(6)?;
            let updated_at: Option<NaiveDateTime> = row.try_get(7)?;
            shortlists.push(Shortlist {
                id,
                job_id: row.try_get(1)?,
                job_title: row.try_get(2)?,
                name: row.try_get(3)?,
                status: row.try_get(4)?,
                notes: row.try_get(5)?,
                items: Vec::new(),
                created_at: time_or_zero(created_at),
                updated_at: time_or_zero(updated_at),
            });
        }
        let ids: Vec<i64> = shortlists.iter().map(|shortlist| shortlist.id).collect();
        let mut items = self.list_shortlist_items(owner_id, &ids).await?;
        for shortlist in &mut shortlists {
            shortlist.items = items.remove(&shortlist.id).unwrap_or_default();
        }
        Ok(shortlists)
    }

    async fn list_shortlist_items(
        &self,
        owner_id: i64,
        shortlist_ids: &[i64],
    ) -> AppResult<HashMap<i64, Vec<ShortlistItem>>> {
        let mut items: HashMap<i64, Vec<ShortlistItem>> = HashMap::new();
        for chunk in shortlist_ids.chunks(1000) {
            let mut query = QueryBuilder::<MySql>::new(
                "SELECT i.id, i.shortlist_id, i.application_id, a.name, a.email, \
                        COALESCE(a.status, 'new'), i.sort_order, COALESCE(i.notes, ''), \
                        COALESCE(a.cv_profile_json, ''), CAST(i.created_at AS DATETIME) \
                 FROM voxhire_shortlist_items i \
                 JOIN voxhire_shortlists s ON s.id = i.shortlist_id \
                 JOIN careers c ON c.id = s.job_id AND c.owner_id = ",
            );
            query.push_bind(owner_id).push(
                " JOIN voxire_career_applications a ON a.id = i.application_id \
                 WHERE i.shortlist_id IN (",
            );
            let mut ids = query.separated(", ");
            for id in chunk {
                ids.push_bind(*id);
            }
            query.push(") ORDER BY i.sort_order ASC, i.created_at ASC, i.id ASC");
            for row in query.build().fetch_all(&self.pool).await? {
                let item = shortlist_item_from_row(&row)?;
                items.entry(item.shortlist_id).or_default().push(item);
            }
        }
        Ok(items)
    }

    pub async fn create_shortlist(
        &self,
        owner_id: i64,
        input: &ShortlistInput,
    ) -> AppResult<Shortlist> {
        let count = sqlx::query_scalar::<_, i64>(
            "SELECT CAST(COUNT(*) AS SIGNED) FROM careers WHERE id = ? AND owner_id = ?",
        )
        .bind(input.job_id)
        .bind(owner_id)
        .fetch_one(&self.pool)
        .await?;
        if count == 0 {
            return Err(AppError::CareerNotFound);
        }
        let result = sqlx::query(
            "INSERT INTO voxhire_shortlists (job_id, name, status, notes) VALUES (?, ?, ?, ?)",
        )
        .bind(input.job_id)
        .bind(&input.name)
        .bind(&input.status)
        .bind(opt_string(&input.notes))
        .execute(&self.pool)
        .await?;
        let id = result.last_insert_id() as i64;
        self.find_shortlists(owner_id, input.job_id, Some(id))
            .await?
            .pop()
            .ok_or(AppError::ApplicationNotFound)
    }

    pub async fn add_shortlist_item(
        &self,
        owner_id: i64,
        input: &ShortlistItemInput,
    ) -> AppResult<ShortlistItem> {
        let shortlist_exists = sqlx::query_scalar::<_, i64>(
            "SELECT CAST(COUNT(*) AS SIGNED) FROM voxhire_shortlists s \
             JOIN careers c ON c.id = s.job_id AND c.owner_id = ? WHERE s.id = ?",
        )
        .bind(owner_id)
        .bind(input.shortlist_id)
        .fetch_one(&self.pool)
        .await?;
        if shortlist_exists == 0 {
            return Err(AppError::ApplicationNotFound);
        }
        if !self
            .application_exists(owner_id, input.application_id)
            .await?
        {
            return Err(AppError::ApplicationNotFound);
        }
        let result = sqlx::query(
            "INSERT INTO voxhire_shortlist_items (shortlist_id, application_id, sort_order, notes) \
             VALUES (?, ?, ?, ?) \
             ON DUPLICATE KEY UPDATE sort_order = VALUES(sort_order), notes = VALUES(notes), id = LAST_INSERT_ID(id)",
        )
        .bind(input.shortlist_id)
        .bind(input.application_id)
        .bind(input.rank)
        .bind(opt_string(&input.notes))
        .execute(&self.pool)
        .await?;
        let id = result.last_insert_id() as i64;
        let item = self.get_shortlist_item_by_id(owner_id, id).await?;
        let _ = self
            .record_application_event(
                input.application_id,
                "shortlist",
                "Added to shortlist",
                &format!("Rank {}", item.rank),
            )
            .await;
        Ok(item)
    }

    async fn get_shortlist_item_by_id(&self, owner_id: i64, id: i64) -> AppResult<ShortlistItem> {
        let row = sqlx::query(
            "SELECT i.id, i.shortlist_id, i.application_id, a.name, a.email, \
                    COALESCE(a.status, 'new'), i.sort_order, COALESCE(i.notes, ''), \
                    COALESCE(a.cv_profile_json, ''), CAST(i.created_at AS DATETIME) \
             FROM voxhire_shortlist_items i \
             JOIN voxhire_shortlists s ON s.id = i.shortlist_id \
             JOIN careers c ON c.id = s.job_id AND c.owner_id = ? \
             JOIN voxire_career_applications a ON a.id = i.application_id \
             WHERE i.id = ?",
        )
        .bind(owner_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        match row {
            Some(row) => shortlist_item_from_row(&row),
            None => Err(AppError::ApplicationNotFound),
        }
    }

    pub async fn application_exists(&self, owner_id: i64, id: i64) -> AppResult<bool> {
        let count = sqlx::query_scalar::<_, i64>(
            "SELECT CAST(COUNT(*) AS SIGNED) FROM voxire_career_applications a \
             JOIN careers c ON c.id = a.job_id AND c.owner_id = ? WHERE a.id = ?",
        )
        .bind(owner_id)
        .bind(id)
        .fetch_one(&self.pool)
        .await?;
        Ok(count > 0)
    }

    async fn record_application_event(
        &self,
        application_id: i64,
        kind: &str,
        title: &str,
        detail: &str,
    ) -> AppResult<()> {
        if application_id <= 0 || kind.is_empty() || title.is_empty() {
            return Ok(());
        }
        sqlx::query(
            "INSERT INTO voxhire_application_events (application_id, kind, title, detail) \
             VALUES (?, ?, ?, ?)",
        )
        .bind(application_id)
        .bind(kind)
        .bind(title)
        .bind(opt(detail))
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    // ── analytics ─────────────────────────────────────────────────────

    pub async fn get_analytics(&self, owner_id: i64) -> AppResult<Analytics> {
        let mut totals = AnalyticsTotals::default();
        let ((), breakdowns, recent) = tokio::try_join!(
            self.load_analytics_totals(owner_id, &mut totals),
            self.analytics_breakdowns(owner_id),
            self.analytics_recent(owner_id),
        )?;
        Ok(Analytics {
            totals,
            recent_days: recent.recent_days,
            top_openings: recent.top_openings,
            recent_activity: recent.recent_activity,
            ..breakdowns
        })
    }

    async fn analytics_breakdowns(&self, owner_id: i64) -> AppResult<Analytics> {
        let mut analytics = Analytics::default();
        let status_rows = sqlx::query(
            "SELECT LOWER(COALESCE(NULLIF(a.status, ''), 'new')) AS bucket, CAST(COUNT(*) AS SIGNED) \
             FROM voxire_career_applications a \
             JOIN careers c ON c.id = a.job_id AND c.owner_id = ? \
             WHERE a.created_at >= DATE_SUB(UTC_TIMESTAMP(), INTERVAL 12 MONTH) \
             GROUP BY bucket ORDER BY COUNT(*) DESC, bucket ASC",
        )
        .bind(owner_id)
        .fetch_all(&self.pool)
        .await?;
        for row in status_rows {
            analytics.applications_by_status.push(AnalyticsBucket {
                key: row.try_get(0)?,
                count: row.try_get(1)?,
            });
        }

        match sqlx::query(
            "SELECT status AS bucket, CAST(COUNT(*) AS SIGNED) FROM ( \
                SELECT LOWER(COALESCE(a.cv_processing_status, 'pending')) AS status \
                  FROM voxire_career_applications a \
                  JOIN careers c ON c.id = a.job_id AND c.owner_id = ? \
                 WHERE a.created_at >= DATE_SUB(UTC_TIMESTAMP(), INTERVAL 12 MONTH) \
                   AND a.cv_key IS NOT NULL AND a.cv_key <> '' \
                UNION ALL \
                SELECT LOWER(COALESCE(cv_processing_status, 'pending')) AS status \
                  FROM voxhire_talent_applications \
                 WHERE created_at >= DATE_SUB(UTC_TIMESTAMP(), INTERVAL 12 MONTH) \
                   AND cv_key IS NOT NULL AND cv_key <> '' \
             ) statuses GROUP BY status ORDER BY COUNT(*) DESC, status ASC",
        )
        .bind(owner_id)
        .fetch_all(&self.pool)
        .await
        {
            Ok(rows) => {
                for row in rows {
                    analytics.cv_status_mix.push(AnalyticsBucket {
                        key: row.try_get(0)?,
                        count: row.try_get(1)?,
                    });
                }
            }
            Err(error) if optional_schema_error(&error) => {}
            Err(error) => return Err(error.into()),
        }

        match sqlx::query(
            "SELECT LOWER(COALESCE(NULLIF(t.status, ''), 'open')), CAST(COUNT(*) AS SIGNED) \
             FROM voxhire_follow_up_tasks t \
             JOIN voxire_career_applications a ON a.id = t.application_id \
             JOIN careers c ON c.id = a.job_id AND c.owner_id = ? \
             GROUP BY LOWER(COALESCE(NULLIF(t.status, ''), 'open')) \
             ORDER BY COUNT(*) DESC, 1 ASC",
        )
        .bind(owner_id)
        .fetch_all(&self.pool)
        .await
        {
            Ok(rows) => {
                for row in rows {
                    analytics.task_status_mix.push(AnalyticsBucket {
                        key: row.try_get(0)?,
                        count: row.try_get(1)?,
                    });
                }
            }
            Err(error) if optional_schema_error(&error) => {}
            Err(error) => return Err(error.into()),
        }

        analytics.profile_functions = match self.analytics_profile_functions(owner_id).await {
            Ok(buckets) => buckets,
            Err(error) if optional_schema_error(&error) => Vec::new(),
            Err(error) => return Err(error.into()),
        };

        let service_rows = sqlx::query(
            "SELECT LOWER(COALESCE(NULLIF(service, ''), 'unsure')) AS bucket, CAST(COUNT(*) AS SIGNED) \
             FROM voxhire_company_leads \
             WHERE created_at >= DATE_SUB(UTC_TIMESTAMP(), INTERVAL 12 MONTH) \
             GROUP BY bucket ORDER BY COUNT(*) DESC, bucket ASC",
        )
        .fetch_all(&self.pool)
        .await?;
        for row in service_rows {
            analytics.lead_service_mix.push(AnalyticsBucket {
                key: row.try_get(0)?,
                count: row.try_get(1)?,
            });
        }
        let timeline_rows = sqlx::query(
            "SELECT LOWER(COALESCE(NULLIF(timeline, ''), 'unknown')) AS bucket, CAST(COUNT(*) AS SIGNED) \
             FROM voxhire_company_leads \
             WHERE created_at >= DATE_SUB(UTC_TIMESTAMP(), INTERVAL 12 MONTH) \
             GROUP BY bucket ORDER BY COUNT(*) DESC, bucket ASC",
        )
        .fetch_all(&self.pool)
        .await?;
        for row in timeline_rows {
            analytics.lead_timeline_mix.push(AnalyticsBucket {
                key: row.try_get(0)?,
                count: row.try_get(1)?,
            });
        }
        Ok(analytics)
    }

    async fn analytics_recent(&self, owner_id: i64) -> AppResult<Analytics> {
        let mut analytics = Analytics::default();
        let app_days = sqlx::query(
            "SELECT DATE_FORMAT(a.created_at, '%Y-%m-%d') AS day, CAST(COUNT(*) AS SIGNED) \
             FROM voxire_career_applications a \
             JOIN careers c ON c.id = a.job_id AND c.owner_id = ? \
             WHERE a.created_at >= DATE_SUB(UTC_DATE(), INTERVAL 13 DAY) GROUP BY day",
        )
        .bind(owner_id)
        .fetch_all(&self.pool)
        .await?;
        let mut app_map = HashMap::new();
        for row in app_days {
            app_map.insert(row.try_get::<String, _>(0)?, row.try_get::<i64, _>(1)?);
        }
        let lead_days = sqlx::query(
            "SELECT DATE_FORMAT(created_at, '%Y-%m-%d') AS day, CAST(COUNT(*) AS SIGNED) \
             FROM voxhire_company_leads \
             WHERE created_at >= DATE_SUB(UTC_DATE(), INTERVAL 13 DAY) GROUP BY day",
        )
        .fetch_all(&self.pool)
        .await?;
        let mut lead_map = HashMap::new();
        for row in lead_days {
            lead_map.insert(row.try_get::<String, _>(0)?, row.try_get::<i64, _>(1)?);
        }
        let start = Utc::now().date_naive() - ChronoDuration::days(13);
        for index in 0..14 {
            let date = (start + ChronoDuration::days(index))
                .format("%Y-%m-%d")
                .to_string();
            analytics.recent_days.push(AnalyticsDay {
                applications: *app_map.get(&date).unwrap_or(&0),
                leads: *lead_map.get(&date).unwrap_or(&0),
                date,
            });
        }

        let top_rows = sqlx::query(
            "SELECT c.id, c.title, c.is_active, CAST(COALESCE(COUNT(a.id), 0) AS SIGNED) AS total_count, \
                    CAST(COALESCE(SUM(CASE WHEN LOWER(COALESCE(a.status, 'new')) = 'new' THEN 1 ELSE 0 END), 0) AS SIGNED) AS new_count, \
                    CAST(COALESCE(SUM(CASE WHEN a.created_at >= DATE_SUB(UTC_TIMESTAMP(), INTERVAL 30 DAY) THEN 1 ELSE 0 END), 0) AS SIGNED) AS recent_count, \
                    CAST(MAX(a.created_at) AS DATETIME) AS last_application_at \
             FROM careers c LEFT JOIN voxire_career_applications a ON a.job_id = c.id \
             WHERE c.owner_id = ? \
             GROUP BY c.id, c.title, c.is_active, c.created_at \
             ORDER BY recent_count DESC, total_count DESC, c.created_at DESC LIMIT 6",
        )
        .bind(owner_id)
        .fetch_all(&self.pool)
        .await?;
        for row in top_rows {
            analytics.top_openings.push(AnalyticsOpening {
                id: row.try_get(0)?,
                title: row.try_get(1)?,
                is_active: row.try_get(2)?,
                total_count: row.try_get(3)?,
                new_count: row.try_get(4)?,
                recent_count: row.try_get(5)?,
                last_application_at: row.try_get(6)?,
            });
        }

        let activity_rows = sqlx::query(
            "SELECT kind, id, primary_text, secondary_text, meta, CAST(created_at AS DATETIME) AS created_at FROM ( \
                (SELECT 'application' AS kind, a.id AS id, c.title AS primary_text, \
                       a.name AS secondary_text, COALESCE(a.status, 'new') AS meta, \
                       CAST(a.created_at AS DATETIME) AS created_at \
                  FROM voxire_career_applications a \
                  JOIN careers c ON c.id = a.job_id AND c.owner_id = ? \
                 ORDER BY a.created_at DESC, a.id DESC LIMIT 10) \
                UNION ALL \
                (SELECT 'lead' AS kind, id, company_name AS primary_text, COALESCE(role, '') AS secondary_text, \
                       COALESCE(timeline, '') AS meta, CAST(created_at AS DATETIME) AS created_at \
                  FROM voxhire_company_leads \
                 ORDER BY voxhire_company_leads.created_at DESC, id DESC LIMIT 10) \
             ) recent ORDER BY created_at DESC, id DESC LIMIT 10",
        )
        .bind(owner_id)
        .fetch_all(&self.pool)
        .await?;
        for row in activity_rows {
            analytics.recent_activity.push(AnalyticsActivity {
                kind: row.try_get(0)?,
                id: row.try_get(1)?,
                primary: row.try_get(2)?,
                secondary: row.try_get(3)?,
                meta: row.try_get(4)?,
                created_at: time_or_zero(row.try_get::<Option<NaiveDateTime>, _>(5)?),
            });
        }
        Ok(analytics)
    }

    async fn load_analytics_totals(
        &self,
        owner_id: i64,
        totals: &mut AnalyticsTotals,
    ) -> AppResult<()> {
        let job_totals = sqlx::query(
            "SELECT CAST(COALESCE(SUM(CASE WHEN is_active = 1 THEN 1 ELSE 0 END), 0) AS SIGNED), \
                    CAST(COALESCE(SUM(CASE WHEN is_active = 0 THEN 1 ELSE 0 END), 0) AS SIGNED) \
             FROM careers WHERE owner_id = ?",
        )
        .bind(owner_id)
        .fetch_one(&self.pool)
        .await?;
        totals.open_jobs = job_totals.try_get(0)?;
        totals.closed_jobs = job_totals.try_get(1)?;

        let app_totals = sqlx::query(
            "SELECT CAST(COUNT(*) AS SIGNED), \
                    CAST(COALESCE(SUM(CASE WHEN a.created_at >= DATE_SUB(UTC_TIMESTAMP(), INTERVAL 7 DAY) THEN 1 ELSE 0 END), 0) AS SIGNED), \
                    CAST(COALESCE(SUM(CASE WHEN a.created_at >= DATE_SUB(UTC_TIMESTAMP(), INTERVAL 30 DAY) THEN 1 ELSE 0 END), 0) AS SIGNED), \
                    CAST(COALESCE(SUM(CASE WHEN LOWER(COALESCE(a.status, 'new')) = 'new' THEN 1 ELSE 0 END), 0) AS SIGNED), \
                    CAST(COALESCE(SUM(CASE WHEN a.cv_key IS NOT NULL AND a.cv_key <> '' THEN 1 ELSE 0 END), 0) AS SIGNED), \
                    CAST(AVG(NULLIF(a.salary_expectation, 0)) AS DOUBLE) \
             FROM voxire_career_applications a \
             JOIN careers c ON c.id = a.job_id AND c.owner_id = ?",
        )
        .bind(owner_id)
        .fetch_one(&self.pool)
        .await?;
        totals.applications_total = app_totals.try_get(0)?;
        totals.applications_7d = app_totals.try_get(1)?;
        totals.applications_30d = app_totals.try_get(2)?;
        totals.new_applications = app_totals.try_get(3)?;
        let cv_count: i64 = app_totals.try_get(4)?;
        if totals.applications_total > 0 {
            totals.cv_rate = cv_count as f64 / totals.applications_total as f64;
        }
        totals.avg_salary_expectation = app_totals.try_get::<Option<f64>, _>(5)?.unwrap_or(0.0);

        match sqlx::query(
            "SELECT CAST(COUNT(*) AS SIGNED), \
                    CAST(COALESCE(SUM(CASE WHEN created_at >= DATE_SUB(UTC_TIMESTAMP(), INTERVAL 7 DAY) THEN 1 ELSE 0 END), 0) AS SIGNED), \
                    CAST(COALESCE(SUM(CASE WHEN created_at >= DATE_SUB(UTC_TIMESTAMP(), INTERVAL 30 DAY) THEN 1 ELSE 0 END), 0) AS SIGNED) \
             FROM voxhire_talent_applications",
        )
        .fetch_one(&self.pool)
        .await
        {
            Ok(row) => {
                totals.talent_pool_total = row.try_get(0)?;
                totals.talent_pool_7d = row.try_get(1)?;
                totals.talent_pool_30d = row.try_get(2)?;
            }
            Err(error) if optional_schema_error(&error) => {}
            Err(error) => return Err(error.into()),
        }

        match sqlx::query(
            "SELECT CAST(COALESCE(SUM(CASE WHEN status = 'processed' THEN 1 ELSE 0 END), 0) AS SIGNED), \
                    CAST(COALESCE(SUM(CASE WHEN status = 'error' THEN 1 ELSE 0 END), 0) AS SIGNED), \
                    CAST(COALESCE(SUM(CASE WHEN status NOT IN ('processed', 'error') THEN 1 ELSE 0 END), 0) AS SIGNED) \
             FROM ( \
                SELECT COALESCE(a.cv_processing_status, 'pending') AS status \
                  FROM voxire_career_applications a \
                  JOIN careers c ON c.id = a.job_id AND c.owner_id = ? \
                 WHERE a.cv_key IS NOT NULL AND a.cv_key <> '' \
                UNION ALL \
                SELECT COALESCE(cv_processing_status, 'pending') AS status \
                  FROM voxhire_talent_applications \
                 WHERE cv_key IS NOT NULL AND cv_key <> '' \
             ) cv_statuses",
        )
        .bind(owner_id)
        .fetch_one(&self.pool)
        .await
        {
            Ok(row) => {
                totals.cv_processed_total = row.try_get(0)?;
                totals.cv_error_total = row.try_get(1)?;
                totals.cv_pending_total = row.try_get(2)?;
            }
            Err(error) if optional_schema_error(&error) => {}
            Err(error) => return Err(error.into()),
        }

        let lead_totals = sqlx::query(
            "SELECT CAST(COUNT(*) AS SIGNED), \
                    CAST(COALESCE(SUM(CASE WHEN created_at >= DATE_SUB(UTC_TIMESTAMP(), INTERVAL 7 DAY) THEN 1 ELSE 0 END), 0) AS SIGNED), \
                    CAST(COALESCE(SUM(CASE WHEN created_at >= DATE_SUB(UTC_TIMESTAMP(), INTERVAL 30 DAY) THEN 1 ELSE 0 END), 0) AS SIGNED) \
             FROM voxhire_company_leads",
        )
        .fetch_one(&self.pool)
        .await?;
        totals.leads_total = lead_totals.try_get(0)?;
        totals.leads_7d = lead_totals.try_get(1)?;
        totals.leads_30d = lead_totals.try_get(2)?;
        totals.admins_total = self.count_admins().await?;

        match sqlx::query(
            "SELECT CAST(COUNT(*) AS SIGNED), CAST(COALESCE(SUM(CASE WHEN t.status = 'open' AND t.due_at IS NOT NULL \
                    AND t.due_at < UTC_TIMESTAMP() THEN 1 ELSE 0 END), 0) AS SIGNED) \
             FROM voxhire_follow_up_tasks t \
             JOIN voxire_career_applications a ON a.id = t.application_id \
             JOIN careers c ON c.id = a.job_id AND c.owner_id = ? \
             WHERE t.status <> 'done'",
        )
        .bind(owner_id)
        .fetch_one(&self.pool)
        .await
        {
            Ok(row) => {
                totals.open_tasks = row.try_get(0)?;
                totals.overdue_tasks = row.try_get(1)?;
            }
            Err(error) if optional_schema_error(&error) => {}
            Err(error) => return Err(error.into()),
        }

        match sqlx::query(
            "SELECT CAST(COUNT(DISTINCT s.id) AS SIGNED), CAST(COUNT(i.id) AS SIGNED) \
             FROM voxhire_shortlists s \
             JOIN careers c ON c.id = s.job_id AND c.owner_id = ? \
             LEFT JOIN voxhire_shortlist_items i ON i.shortlist_id = s.id",
        )
        .bind(owner_id)
        .fetch_one(&self.pool)
        .await
        {
            Ok(row) => {
                totals.shortlists_total = row.try_get(0)?;
                totals.shortlisted_candidates = row.try_get(1)?;
            }
            Err(error) if optional_schema_error(&error) => {}
            Err(error) => return Err(error.into()),
        }
        Ok(())
    }

    async fn analytics_profile_functions(
        &self,
        owner_id: i64,
    ) -> std::result::Result<Vec<AnalyticsBucket>, sqlx::Error> {
        let functions = [
            "Operations",
            "Sales",
            "Customer Support",
            "Finance",
            "HR",
            "Marketing",
            "Product",
            "Design",
            "Engineering",
            "Data",
            "Healthcare",
            "Retail",
            "Logistics",
        ];
        let mut selects = Vec::new();
        for _ in &functions {
            selects.push("CAST(COALESCE(SUM(profile_json LIKE ?), 0) AS SIGNED)");
        }
        let sql = format!(
            "SELECT {} FROM ( \
                SELECT COALESCE(a.cv_profile_json, '') AS profile_json \
                  FROM voxire_career_applications a \
                  JOIN careers c ON c.id = a.job_id AND c.owner_id = ? \
                UNION ALL \
                SELECT COALESCE(cv_profile_json, '') AS profile_json \
                  FROM voxhire_talent_applications \
             ) profiles",
            selects.join(", ")
        );
        let mut query = sqlx::query(sqlx::AssertSqlSafe(sql.as_str()));
        for function in functions {
            query = query.bind(format!("%\"{function}\"%"));
        }
        let row = query.bind(owner_id).fetch_one(&self.pool).await?;
        let mut buckets = Vec::new();
        for (index, function) in functions.iter().enumerate() {
            let count: i64 = row.try_get(index)?;
            if count > 0 {
                buckets.push(AnalyticsBucket {
                    key: function.to_lowercase().replace(' ', "_"),
                    count,
                });
            }
        }
        buckets.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.key.cmp(&b.key)));
        Ok(buckets)
    }
}

// ── mapping helpers ──────────────────────────────────────────────────

const CANDIDATE_UNION: &str = "SELECT 'career' AS source, a.id, a.id AS application_id, a.job_id, \
    COALESCE(c.title, '') AS opening_title, a.name, a.email, COALESCE(a.phone, '') AS phone, \
    COALESCE(a.location, '') AS location, '' AS track, '' AS current_role, '' AS desired_roles, \
    COALESCE(a.status, 'new') AS status, \
    COALESCE(a.cv_processing_status, 'pending') AS cv_processing_status, \
    COALESCE(a.cv_processing_error, '') AS cv_processing_error, \
    COALESCE(a.cv_summary, '') AS cv_summary, \
    COALESCE(a.cv_extracted_text, '') AS cv_extracted_text, \
    COALESCE(a.cv_profile_json, '') AS cv_profile_json, CAST(a.created_at AS DATETIME) AS created_at, CAST(a.cv_processed_at AS DATETIME) AS cv_processed_at \
    FROM voxire_career_applications a LEFT JOIN careers c ON c.id = a.job_id \
    WHERE c.owner_id = ? \
    UNION ALL \
    SELECT 'talent' AS source, t.id, 0 AS application_id, 0 AS job_id, \
    'Talent pool' AS opening_title, t.full_name AS name, t.email, COALESCE(t.phone, '') AS phone, \
    COALESCE(t.country_of_residence, '') AS location, COALESCE(t.track, '') AS track, \
    COALESCE(t.current_role, '') AS current_role, COALESCE(t.desired_roles, '') AS desired_roles, \
    COALESCE(t.status, 'new') AS status, \
    COALESCE(t.cv_processing_status, 'pending') AS cv_processing_status, \
    COALESCE(t.cv_processing_error, '') AS cv_processing_error, \
    COALESCE(t.cv_summary, '') AS cv_summary, \
    COALESCE(t.cv_extracted_text, '') AS cv_extracted_text, \
    COALESCE(t.cv_profile_json, '') AS cv_profile_json, CAST(t.created_at AS DATETIME) AS created_at, CAST(t.cv_processed_at AS DATETIME) AS cv_processed_at \
    FROM voxhire_talent_applications t";

const CV_JOB_UNION: &str = "SELECT 'career' AS source, a.id, a.name, a.email, COALESCE(c.title, '') AS role, \
           COALESCE(a.cv_key, '') AS cv_key, \
           COALESCE(a.cv_processing_status, 'pending') AS cv_processing_status, \
           COALESCE(a.cv_processing_error, '') AS cv_processing_error, \
           COALESCE(a.cv_summary, '') AS cv_summary, \
           COALESCE(a.cv_profile_json, '') AS cv_profile_json, \
           CAST(a.created_at AS DATETIME) AS created_at, CAST(a.cv_processed_at AS DATETIME) AS cv_processed_at, \
           COALESCE(a.cv_extracted_text, '') AS cv_extracted_text, \
           COALESCE(a.phone, '') AS phone, COALESCE(a.location, '') AS location, \
           COALESCE(a.status, 'new') AS status, COALESCE(c.title, '') AS opening_title, \
           '' AS track, '' AS current_role, '' AS desired_roles \
      FROM voxire_career_applications a LEFT JOIN careers c ON c.id = a.job_id \
     WHERE c.owner_id = ? \
    UNION ALL \
    SELECT 'talent' AS source, t.id, t.full_name AS name, t.email, \
           COALESCE(NULLIF(t.current_role, ''), NULLIF(t.track, ''), 'Talent pool') AS role, \
           COALESCE(t.cv_key, '') AS cv_key, \
           COALESCE(t.cv_processing_status, 'pending') AS cv_processing_status, \
           COALESCE(t.cv_processing_error, '') AS cv_processing_error, \
           COALESCE(t.cv_summary, '') AS cv_summary, \
           COALESCE(t.cv_profile_json, '') AS cv_profile_json, \
           CAST(t.created_at AS DATETIME) AS created_at, CAST(t.cv_processed_at AS DATETIME) AS cv_processed_at, \
           COALESCE(t.cv_extracted_text, '') AS cv_extracted_text, \
           COALESCE(t.phone, '') AS phone, \
           COALESCE(t.country_of_residence, '') AS location, \
           COALESCE(t.status, 'new') AS status, 'Talent pool' AS opening_title, \
           COALESCE(t.track, '') AS track, COALESCE(t.current_role, '') AS current_role, \
           COALESCE(t.desired_roles, '') AS desired_roles \
      FROM voxhire_talent_applications t";

/// The sides of the candidate list to read when there is no search text, which is the only
/// filter that needs the CV columns.
struct CandidateBranches<'a> {
    career: bool,
    talent: bool,
    cv_status: Option<&'a str>,
}

impl<'a> CandidateBranches<'a> {
    fn from_filter(filter: &'a CandidateFilter) -> Option<Self> {
        if !filter.query.trim().is_empty() {
            return None;
        }
        let (career, talent) = match filter.source.trim() {
            "" | "all" => (true, true),
            "career" => (true, false),
            "talent" => (false, true),
            _ => return None,
        };
        let cv_status = filter.cv_status.trim();
        Some(Self {
            career,
            talent,
            cv_status: (!cv_status.is_empty() && cv_status != "all").then_some(cv_status),
        })
    }

    fn push(
        &self,
        query: &mut QueryBuilder<MySql>,
        owner_id: i64,
        tail: impl Fn(&mut QueryBuilder<MySql>, &str),
    ) {
        if self.career {
            query
                .push(
                    "(SELECT 'career' AS source, a.id, a.created_at, \
                        COALESCE(a.cv_processing_status, 'pending') AS cv_processing_status \
                     FROM voxire_career_applications a JOIN careers c ON c.id = a.job_id \
                     WHERE c.owner_id = ",
                )
                .push_bind(owner_id);
            self.push_cv_status(query, "a");
            tail(query, "a");
            query.push(")");
        }
        if self.career && self.talent {
            query.push(" UNION ALL ");
        }
        if self.talent {
            query.push(
                "(SELECT 'talent' AS source, t.id, t.created_at, \
                    COALESCE(t.cv_processing_status, 'pending') AS cv_processing_status \
                 FROM voxhire_talent_applications t WHERE TRUE",
            );
            self.push_cv_status(query, "t");
            tail(query, "t");
            query.push(")");
        }
    }

    fn push_cv_status(&self, query: &mut QueryBuilder<MySql>, alias: &str) {
        if let Some(status) = self.cv_status {
            query
                .push(format!(
                    " AND COALESCE({alias}.cv_processing_status, 'pending') = "
                ))
                .push_bind(status);
        }
    }
}

fn push_with_owner(query: &mut QueryBuilder<MySql>, sql: &str, owner_id: i64) {
    let (before, after) = sql.split_once('?').unwrap_or((sql, ""));
    query.push(before).push_bind(owner_id).push(after);
}

fn push_source_keys(query: &mut QueryBuilder<MySql>, keys: &[(String, i64)]) {
    query.push("(FALSE");
    for source in ["career", "talent"] {
        let mut found = keys.iter().filter(|key| key.0 == source).peekable();
        if found.peek().is_none() {
            continue;
        }
        query.push(format!(" OR (source = '{source}' AND id IN ("));
        let mut ids = query.separated(", ");
        for (_, id) in found {
            ids.push_bind(*id);
        }
        query.push("))");
    }
    query.push(")");
}

fn push_candidate_filter<'a>(query: &mut QueryBuilder<MySql>, filter: &'a CandidateFilter) {
    query.push("TRUE");
    let source = filter.source.trim();
    if !source.is_empty() && source != "all" {
        query.push(" AND source = ").push_bind(source);
    }
    let cv_status = filter.cv_status.trim();
    if !cv_status.is_empty() && cv_status != "all" {
        query
            .push(" AND cv_processing_status = ")
            .push_bind(cv_status);
    }
    for term in search_terms(filter.query.trim()) {
        query
            .push(
                " AND LOWER(CONCAT_WS(' ', name, email, phone, location, opening_title, track, \
                 current_role, desired_roles, status, cv_summary, cv_extracted_text, \
                 cv_profile_json)) LIKE ",
            )
            .push_bind(format!("%{}%", term.to_lowercase()));
    }
}

fn application_search_like(pattern: &str) -> (String, Vec<String>) {
    let columns = [
        "name",
        "email",
        "phone",
        "location",
        "work_history",
        "education",
        "experience_summary",
        "cover_letter",
        "cv_summary",
        "cv_extracted_text",
        "review_notes",
        "next_step",
    ];
    let clause = columns
        .iter()
        .map(|column| format!("{column} LIKE ?"))
        .collect::<Vec<_>>()
        .join(" OR ");
    let args = columns.iter().map(|_| pattern.to_string()).collect();
    (format!("({clause})"), args)
}

fn application_search_predicate(query: &str) -> (String, Vec<String>) {
    let exact_pattern = format!("%{query}%");
    let (exact_clause, exact_args) = application_search_like(&exact_pattern);
    let terms = search_terms(query);
    if terms.len() <= 1 {
        return (exact_clause, exact_args);
    }
    let mut all_terms = Vec::new();
    let mut args = exact_args;
    for term in terms {
        let (clause, term_args) = application_search_like(&format!("%{term}%"));
        all_terms.push(clause);
        args.extend(term_args);
    }
    (
        format!("({exact_clause} OR ({}))", all_terms.join(" AND ")),
        args,
    )
}

fn admin_from_row(row: &MySqlRow) -> AppResult<Admin> {
    Ok(Admin {
        id: row.try_get(0)?,
        email: row.try_get(1)?,
        name: row.try_get(2)?,
        password_hash: row.try_get(3)?,
        created_at: time_or_zero(row.try_get::<Option<NaiveDateTime>, _>(4)?),
    })
}

fn opening_from_row(row: &MySqlRow) -> AppResult<Opening> {
    Ok(Opening {
        id: row.try_get(0)?,
        slug: row.try_get(1)?,
        title: row.try_get(2)?,
        department: row.try_get(3)?,
        location: row.try_get(4)?,
        employment_type: row.try_get(5)?,
        work_mode: row.try_get(6)?,
        seniority: row.try_get(7)?,
        details: row.try_get(8)?,
        salary_min: row.try_get(9)?,
        salary_max: row.try_get(10)?,
        salary_currency: row.try_get(11)?,
        is_active: row.try_get(12)?,
        new_count: row.try_get(13)?,
        total_count: row.try_get(14)?,
    })
}

fn lead_from_row(row: &MySqlRow) -> AppResult<Lead> {
    Ok(Lead {
        id: row.try_get(0)?,
        company_name: row.try_get(1)?,
        contact_name: row.try_get(2)?,
        contact_title: row.try_get(3)?,
        work_email: row.try_get(4)?,
        phone: row.try_get(5)?,
        role: row.try_get(6)?,
        headcount: row.try_get(7)?,
        timeline: row.try_get(8)?,
        service: row.try_get(9)?,
        message: row.try_get(10)?,
        agency_opt_in: row.try_get(11)?,
        status: row.try_get(12)?,
        created_at: time_or_zero(row.try_get::<Option<NaiveDateTime>, _>(13)?),
    })
}

fn shortlist_item_from_row(row: &MySqlRow) -> AppResult<ShortlistItem> {
    let sort_order: i32 = row.try_get(6)?;
    Ok(ShortlistItem {
        id: row.try_get(0)?,
        shortlist_id: row.try_get(1)?,
        application_id: row.try_get(2)?,
        candidate_name: row.try_get(3)?,
        candidate_email: row.try_get(4)?,
        status: row.try_get(5)?,
        rank: sort_order,
        notes: row.try_get(7)?,
        cv_profile: parse_cv_profile_json(&row.try_get::<String, _>(8)?),
        created_at: time_or_zero(row.try_get::<Option<NaiveDateTime>, _>(9)?),
        ..Default::default()
    })
}

fn task_from_row(row: &MySqlRow) -> AppResult<Task> {
    let due_at: Option<NaiveDateTime> = row.try_get(8)?;
    let completed_at: Option<NaiveDateTime> = row.try_get(9)?;
    let created_at: Option<NaiveDateTime> = row.try_get(10)?;
    Ok(Task {
        id: row.try_get(0)?,
        application_id: row.try_get(1)?,
        job_id: row.try_get(2)?,
        opening_title: row.try_get(3)?,
        candidate_name: row.try_get(4)?,
        candidate_email: row.try_get(5)?,
        title: row.try_get(6)?,
        status: row.try_get(7)?,
        due_at,
        completed_at,
        created_at: time_or_zero(created_at),
    })
}

#[derive(serde::Deserialize, serde::Serialize, Default)]
struct CVProfileJson {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    skills: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    functions: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    industries: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    role_titles: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    seniority: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    years_experience: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    education: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    languages: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    certifications: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    locations: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    availability: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    salary_signals: Option<Vec<String>>,
}

pub fn parse_cv_profile_json(raw: &str) -> CVProfile {
    if raw.trim().is_empty() {
        return CVProfile::default();
    }
    match serde_json::from_str::<CVProfileJson>(raw) {
        Ok(profile) => CVProfile {
            skills: profile.skills.unwrap_or_default(),
            functions: profile.functions.unwrap_or_default(),
            industries: profile.industries.unwrap_or_default(),
            role_titles: profile.role_titles.unwrap_or_default(),
            seniority: profile.seniority.unwrap_or_default(),
            years_experience: profile.years_experience.unwrap_or_default(),
            education: profile.education.unwrap_or_default(),
            languages: profile.languages.unwrap_or_default(),
            certifications: profile.certifications.unwrap_or_default(),
            locations: profile.locations.unwrap_or_default(),
            availability: profile.availability.unwrap_or_default(),
            salary_signals: profile.salary_signals.unwrap_or_default(),
        },
        Err(_) => CVProfile::default(),
    }
}

pub fn slugify_career_title(title: &str) -> String {
    let lower = title.trim().to_lowercase();
    let mut out = String::new();
    let mut last_dash = false;
    for ch in lower.chars() {
        if ch.is_ascii_lowercase() || ch.is_ascii_digit() {
            out.push(ch);
            last_dash = false;
        } else if !last_dash && !out.is_empty() {
            out.push('-');
            last_dash = true;
        }
    }
    let slug = out.trim_matches('-').to_string();
    if slug.is_empty() {
        "job".into()
    } else {
        slug
    }
}

// Public wrappers used by the API layer without leaking private helpers.
pub fn encode_cv_profile_json(profile: &CVProfile) -> String {
    let profile = CVProfileJson {
        skills: (!profile.skills.is_empty()).then(|| profile.skills.clone()),
        functions: (!profile.functions.is_empty()).then(|| profile.functions.clone()),
        industries: (!profile.industries.is_empty()).then(|| profile.industries.clone()),
        role_titles: (!profile.role_titles.is_empty()).then(|| profile.role_titles.clone()),
        seniority: (!profile.seniority.is_empty()).then(|| profile.seniority.clone()),
        years_experience: (!profile.years_experience.is_empty())
            .then(|| profile.years_experience.clone()),
        education: (!profile.education.is_empty()).then(|| profile.education.clone()),
        languages: (!profile.languages.is_empty()).then(|| profile.languages.clone()),
        certifications: (!profile.certifications.is_empty())
            .then(|| profile.certifications.clone()),
        locations: (!profile.locations.is_empty()).then(|| profile.locations.clone()),
        availability: (!profile.availability.is_empty()).then(|| profile.availability.clone()),
        salary_signals: (!profile.salary_signals.is_empty())
            .then(|| profile.salary_signals.clone()),
    };
    let raw = serde_json::to_string(&profile).unwrap_or_default();
    if raw == "{}" {
        String::new()
    } else {
        raw
    }
}

impl Repository {
    pub async fn list_pending_cv_processing_targets(
        &self,
        limit: i32,
    ) -> AppResult<Vec<CVProcessingTarget>> {
        let limit = if limit <= 0 {
            25
        } else if limit > 100 {
            100
        } else {
            limit
        };
        let per_table = (limit / 2).max(1);
        let mut targets = Vec::new();
        let talent_rows = sqlx::query(
            "SELECT id, cv_key FROM voxhire_talent_applications \
             WHERE cv_key IS NOT NULL AND cv_key <> '' \
               AND COALESCE(cv_processing_status, 'pending') IN ('pending', 'error') \
             ORDER BY (COALESCE(cv_processing_status, 'pending') = 'error'), created_at ASC \
             LIMIT ?",
        )
        .bind(per_table)
        .fetch_all(&self.pool)
        .await?;
        for row in talent_rows {
            targets.push(CVProcessingTarget {
                source: "talent".into(),
                id: row.try_get(0)?,
                cv_key: row.try_get(1)?,
            });
        }
        let remaining = limit - targets.len() as i32;
        if remaining <= 0 {
            return Ok(targets);
        }
        let career_rows = sqlx::query(
            "SELECT id, cv_key FROM voxire_career_applications \
             WHERE cv_key IS NOT NULL AND cv_key <> '' \
               AND COALESCE(cv_processing_status, 'pending') IN ('pending', 'error') \
             ORDER BY (COALESCE(cv_processing_status, 'pending') = 'error'), created_at ASC \
             LIMIT ?",
        )
        .bind(remaining)
        .fetch_all(&self.pool)
        .await?;
        for row in career_rows {
            targets.push(CVProcessingTarget {
                source: "career".into(),
                id: row.try_get(0)?,
                cv_key: row.try_get(1)?,
            });
        }
        Ok(targets)
    }

    pub async fn update_cv_processing_result(&self, result: &CVProcessingResult) -> AppResult<()> {
        let table = match result.source.as_str() {
            "talent" => "voxhire_talent_applications",
            "career" => "voxire_career_applications",
            other => {
                return Err(AppError::Other(format!(
                    "unknown cv processing source {other:?}"
                )))
            }
        };
        let status = if result.status.trim().is_empty() {
            "processed"
        } else {
            result.status.trim()
        };
        let profile_json = encode_cv_profile_json(&result.profile);
        let sql = format!(
            "UPDATE {table} SET cv_processing_status = ?, cv_processing_error = ?, \
                cv_extracted_text = ?, cv_summary = ?, cv_profile_json = ?, \
                cv_processed_at = CURRENT_TIMESTAMP WHERE id = ?"
        );
        sqlx::query(sqlx::AssertSqlSafe(sql.as_str()))
            .bind(status)
            .bind(opt_string(&result.error))
            .bind(opt_string(&result.extracted_text))
            .bind(opt_string(&result.summary))
            .bind(opt_string(&profile_json))
            .bind(result.id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }
}

#[cfg(test)]
mod admin_list_tests;
