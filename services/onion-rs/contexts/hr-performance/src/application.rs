use std::sync::Arc;

use async_trait::async_trait;
use onion_platform::auth::AuthUser;
use onion_platform::authorization::APP_HR;
use onion_platform::tenant::TenantResolver;

use crate::domain::{
    default_performance_config, normalize_list_page, parse_date_strict, validate_goal,
    validate_review_cycle, CreateGoalParams, CreateReviewCycleParams, PerformanceConfigRecord,
    PerformanceError, PerformanceReviewRecord, ReviewCycleRecord, ReviewGoalRecord,
    UpdateGoalParams, UpsertConfigParams, PERMISSION_MANAGE_PERFORMANCE,
};

#[async_trait]
pub trait PerformanceRepository: Send + Sync {
    async fn get_config(
        &self,
        owner_id: i64,
    ) -> Result<Option<PerformanceConfigRecord>, PerformanceError>;
    async fn upsert_config(
        &self,
        owner_id: i64,
        params: &UpsertConfigParams,
    ) -> Result<PerformanceConfigRecord, PerformanceError>;

    async fn create_review_cycle(
        &self,
        owner_id: i64,
        params: &CreateReviewCycleParams,
    ) -> Result<ReviewCycleRecord, PerformanceError>;
    async fn get_review_cycle(
        &self,
        owner_id: i64,
        id: i64,
    ) -> Result<ReviewCycleRecord, PerformanceError>;
    async fn list_review_cycles(
        &self,
        owner_id: i64,
        limit: i32,
        offset: i32,
    ) -> Result<(Vec<ReviewCycleRecord>, i64), PerformanceError>;
    async fn open_review_cycle(&self, owner_id: i64, id: i64) -> Result<(), PerformanceError>;

    async fn get_review(
        &self,
        owner_id: i64,
        id: i64,
    ) -> Result<PerformanceReviewRecord, PerformanceError>;
    async fn list_reviews(
        &self,
        owner_id: i64,
        cycle_id: i64,
        limit: i32,
        offset: i32,
    ) -> Result<(Vec<PerformanceReviewRecord>, i64), PerformanceError>;
    async fn list_reviews_by_employee(
        &self,
        owner_id: i64,
        cycle_id: i64,
        employee_id: i64,
        limit: i32,
        offset: i32,
    ) -> Result<(Vec<PerformanceReviewRecord>, i64), PerformanceError>;
    async fn update_review_submission(
        &self,
        owner_id: i64,
        id: i64,
        rating: &str,
        narrative: &str,
    ) -> Result<(), PerformanceError>;
    async fn share_review(&self, owner_id: i64, id: i64) -> Result<(), PerformanceError>;

    async fn create_goal(
        &self,
        owner_id: i64,
        params: &CreateGoalParams,
    ) -> Result<ReviewGoalRecord, PerformanceError>;
    async fn get_goal(&self, owner_id: i64, id: i64) -> Result<ReviewGoalRecord, PerformanceError>;
    async fn update_goal(
        &self,
        owner_id: i64,
        id: i64,
        params: &UpdateGoalParams,
    ) -> Result<(), PerformanceError>;
    async fn list_goals(
        &self,
        owner_id: i64,
        employee_id: i64,
        cycle_id: i64,
        limit: i32,
        offset: i32,
    ) -> Result<(Vec<ReviewGoalRecord>, i64), PerformanceError>;

    async fn employee_belongs_to_business(
        &self,
        business_id: i64,
        employee_id: i64,
    ) -> Result<bool, PerformanceError>;
    async fn employee_id_by_user_id(
        &self,
        business_id: i64,
        user_id: i64,
    ) -> Result<i64, PerformanceError>;
}

pub fn performance_user_can_manage(auth_user: &AuthUser, business_id: i64) -> bool {
    if auth_user.user_id <= 0 || business_id <= 0 {
        return false;
    }
    if auth_user.business_id > 0 && auth_user.business_id != business_id {
        return false;
    }
    if let Some(access) = &auth_user.effective_access {
        if access.business_id > 0 && access.business_id != business_id {
            return false;
        }
    }
    if !auth_user.has_any_app_scope(APP_HR) {
        return false;
    }
    auth_user.is_business_admin()
        || auth_user.has_app_permission(APP_HR, PERMISSION_MANAGE_PERFORMANCE)
}

pub struct PerformanceService {
    repository: Arc<dyn PerformanceRepository>,
    tenant: Arc<dyn TenantResolver>,
}

impl PerformanceService {
    pub fn new(
        repository: Arc<dyn PerformanceRepository>,
        tenant: Arc<dyn TenantResolver>,
    ) -> Self {
        Self { repository, tenant }
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn get_performance_config(
        &self,
        owner_id: i64,
    ) -> Result<PerformanceConfigRecord, PerformanceError> {
        Ok(self
            .repository
            .get_config(owner_id)
            .await?
            .unwrap_or_else(default_performance_config))
    }

    pub async fn upsert_performance_config(
        &self,
        owner_id: i64,
        mut params: UpsertConfigParams,
    ) -> Result<PerformanceConfigRecord, PerformanceError> {
        if params.rating_scale_type.is_empty() {
            params.rating_scale_type = "numeric".to_string();
        }
        if params.rating_min == 0 && params.rating_max == 0 {
            params.rating_min = 1;
            params.rating_max = 5;
        }
        self.repository.upsert_config(owner_id, &params).await
    }

    pub async fn create_review_cycle(
        &self,
        auth_user: &AuthUser,
        business_id: i64,
        mut params: CreateReviewCycleParams,
    ) -> Result<ReviewCycleRecord, PerformanceError> {
        if business_id <= 0 || !performance_user_can_manage(auth_user, business_id) {
            return Err(PerformanceError::AccessDenied);
        }
        params.name = params.name.trim().to_string();
        if params.cycle_type.is_empty() {
            params.cycle_type = "annual".to_string();
        }
        validate_review_cycle(&params)?;
        let start = parse_date_strict(&params.period_start)
            .ok_or_else(|| PerformanceError::Other("invalid period_start".to_string()))?;
        let end = parse_date_strict(&params.period_end)
            .ok_or_else(|| PerformanceError::Other("invalid period_end".to_string()))?;
        if end < start {
            return Err(PerformanceError::Other(
                "period_end must not be before period_start".to_string(),
            ));
        }
        self.repository
            .create_review_cycle(business_id, &params)
            .await
    }

    pub async fn get_review_cycle(
        &self,
        owner_id: i64,
        cycle_id: i64,
    ) -> Result<ReviewCycleRecord, PerformanceError> {
        self.repository.get_review_cycle(owner_id, cycle_id).await
    }

    pub async fn open_review_cycle(
        &self,
        owner_id: i64,
        cycle_id: i64,
    ) -> Result<(), PerformanceError> {
        let cycle = self.repository.get_review_cycle(owner_id, cycle_id).await?;
        if cycle.status == "open" {
            return Err(PerformanceError::CycleAlreadyOpen);
        }
        if cycle.status != "draft" {
            return Err(PerformanceError::CycleNotDraft);
        }
        self.repository.open_review_cycle(owner_id, cycle_id).await
    }

    pub async fn list_review_cycles(
        &self,
        business_id: i64,
        limit: i32,
        offset: i32,
    ) -> Result<(Vec<ReviewCycleRecord>, i64), PerformanceError> {
        let (limit, offset) = normalize_list_page(limit, offset);
        self.repository
            .list_review_cycles(business_id, limit, offset)
            .await
    }

    pub async fn create_goal(
        &self,
        auth_user: &AuthUser,
        business_id: i64,
        params: CreateGoalParams,
    ) -> Result<ReviewGoalRecord, PerformanceError> {
        if business_id <= 0 {
            return Err(PerformanceError::AccessDenied);
        }
        if params.employee_id <= 0 {
            return Err(PerformanceError::EmployeeNotFound);
        }
        if params.review_cycle_id <= 0 {
            return Err(PerformanceError::ReviewCycleNotFound);
        }
        validate_goal(&params)?;
        self.authorize_goal_subject(auth_user, business_id, params.employee_id)
            .await?;
        let _ = self
            .repository
            .get_review_cycle(business_id, params.review_cycle_id)
            .await?;
        self.repository.create_goal(business_id, &params).await
    }

    async fn authorize_goal_subject(
        &self,
        auth_user: &AuthUser,
        business_id: i64,
        employee_id: i64,
    ) -> Result<(), PerformanceError> {
        if !self
            .repository
            .employee_belongs_to_business(business_id, employee_id)
            .await?
        {
            return Err(PerformanceError::EmployeeNotFound);
        }
        if auth_user.user_id <= 0 {
            return Err(PerformanceError::GoalSubjectNotAllowed);
        }
        match self
            .repository
            .employee_id_by_user_id(business_id, auth_user.user_id)
            .await
        {
            Ok(actor_id) if actor_id == employee_id => return Ok(()),
            Ok(_) => {}
            Err(PerformanceError::EmployeeNotFound) => {}
            Err(error) => return Err(error),
        }
        if performance_user_can_manage(auth_user, business_id) {
            return Ok(());
        }
        Err(PerformanceError::GoalSubjectNotAllowed)
    }

    pub async fn update_goal(
        &self,
        owner_id: i64,
        goal_id: i64,
        mut params: UpdateGoalParams,
    ) -> Result<(), PerformanceError> {
        let _ = self.repository.get_goal(owner_id, goal_id).await?;
        if params.status.is_empty() {
            params.status = "active".to_string();
        }
        self.repository
            .update_goal(owner_id, goal_id, &params)
            .await
    }

    pub async fn list_goals(
        &self,
        business_id: i64,
        employee_id: i64,
        cycle_id: i64,
        limit: i32,
        offset: i32,
    ) -> Result<(Vec<ReviewGoalRecord>, i64), PerformanceError> {
        let (limit, offset) = normalize_list_page(limit, offset);
        let employee_id = if employee_id < 0 { 0 } else { employee_id };
        let cycle_id = if cycle_id < 0 { 0 } else { cycle_id };
        self.repository
            .list_goals(business_id, employee_id, cycle_id, limit, offset)
            .await
    }

    pub async fn list_reviews(
        &self,
        owner_id: i64,
        cycle_id: i64,
        employee_id: i64,
        mut limit: i32,
        offset: i32,
    ) -> Result<(Vec<PerformanceReviewRecord>, i64), PerformanceError> {
        if limit <= 0 {
            limit = 20;
        }
        if limit > 100 {
            limit = 100;
        }
        if employee_id > 0 {
            self.repository
                .list_reviews_by_employee(owner_id, cycle_id, employee_id, limit, offset)
                .await
        } else {
            self.repository
                .list_reviews(owner_id, cycle_id, limit, offset)
                .await
        }
    }

    pub async fn submit_review(
        &self,
        owner_id: i64,
        review_id: i64,
        rating: &str,
        narrative: &str,
    ) -> Result<(), PerformanceError> {
        let review = self.repository.get_review(owner_id, review_id).await?;
        if matches!(review.status.as_str(), "submitted" | "completed" | "shared") {
            return Err(PerformanceError::ReviewAlreadySubmitted);
        }
        let cfg = self.get_performance_config(owner_id).await?;
        validate_rating(&cfg, rating)?;
        self.repository
            .update_review_submission(owner_id, review_id, rating, narrative)
            .await
    }

    pub async fn share_review(
        &self,
        owner_id: i64,
        review_id: i64,
    ) -> Result<(), PerformanceError> {
        let review = self.repository.get_review(owner_id, review_id).await?;
        if review.shared_with_employee_at.is_some() {
            return Ok(());
        }
        if review.status != "submitted" && review.status != "completed" {
            return Err(PerformanceError::ReviewNotSubmitted);
        }
        self.repository.share_review(owner_id, review_id).await
    }
}

fn validate_rating(config: &PerformanceConfigRecord, rating: &str) -> Result<(), PerformanceError> {
    match config.rating_scale_type.as_str() {
        "numeric" => {
            let value: i64 = rating
                .parse()
                .map_err(|_| PerformanceError::InvalidRating)?;
            if value < i64::from(config.rating_min) || value > i64::from(config.rating_max) {
                return Err(PerformanceError::InvalidRating);
            }
        }
        "descriptive" => {
            if config.rating_labels.is_empty() {
                return Err(PerformanceError::InvalidRating);
            }
            let labels: Vec<String> = serde_json::from_str(&config.rating_labels)
                .map_err(|_| PerformanceError::InvalidRating)?;
            if !labels.iter().any(|label| label == rating) {
                return Err(PerformanceError::InvalidRating);
            }
        }
        _ => return Err(PerformanceError::InvalidRating),
    }
    Ok(())
}
