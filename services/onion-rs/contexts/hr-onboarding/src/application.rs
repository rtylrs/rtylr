use onion_platform::tenant::TenantResolver;
use std::sync::Arc;

use async_trait::async_trait;
use chrono::NaiveDate;
use onion_platform::auth::AuthUser;
use onion_platform::authorization::APP_HR;

use crate::domain::{
    validate_attachment_url, validate_create_template_params, ChecklistItemRecord,
    ChecklistTemplateRecord, CreateTemplateItemParams, CreateTemplateParams,
    EmployeeChecklistItemRecord, EmployeeChecklistRecord, ListEmployeeChecklistsParams,
    ListTemplatesParams, OnboardingError, UpdateTemplateParams, ITEM_STATUS_COMPLETED,
    ITEM_STATUS_COMPLETED_LEGACY, PERMISSION_MANAGE_EMPLOYEES, TRIGGER_TYPE_ONBOARDING,
};

#[async_trait]
pub trait OnboardingRepository: Send + Sync {
    async fn create_template(
        &self,
        business_id: i64,
        params: &CreateTemplateParams,
    ) -> Result<ChecklistTemplateRecord, OnboardingError>;
    async fn get_template(
        &self,
        business_id: i64,
        id: i64,
    ) -> Result<ChecklistTemplateRecord, OnboardingError>;
    async fn list_templates(
        &self,
        business_id: i64,
        limit: i32,
        offset: i32,
    ) -> Result<(Vec<ChecklistTemplateRecord>, i64), OnboardingError>;
    async fn list_templates_filtered(
        &self,
        business_id: i64,
        params: &ListTemplatesParams,
    ) -> Result<(Vec<ChecklistTemplateRecord>, i64), OnboardingError>;
    async fn update_template(
        &self,
        business_id: i64,
        id: i64,
        params: &UpdateTemplateParams,
    ) -> Result<(), OnboardingError>;

    async fn create_template_item(
        &self,
        business_id: i64,
        template_id: i64,
        params: &CreateTemplateItemParams,
    ) -> Result<ChecklistItemRecord, OnboardingError>;
    async fn list_template_items(
        &self,
        business_id: i64,
        template_id: i64,
    ) -> Result<Vec<ChecklistItemRecord>, OnboardingError>;

    async fn trigger_checklist(
        &self,
        business_id: i64,
        employee_id: i64,
        template_id: i64,
        trigger_date: NaiveDate,
    ) -> Result<EmployeeChecklistRecord, OnboardingError>;
    async fn get_employee_checklist(
        &self,
        business_id: i64,
        employee_id: i64,
        checklist_id: i64,
    ) -> Result<EmployeeChecklistRecord, OnboardingError>;
    async fn get_latest_employee_checklist(
        &self,
        business_id: i64,
        employee_id: i64,
    ) -> Result<EmployeeChecklistRecord, OnboardingError>;
    async fn list_employee_checklists(
        &self,
        business_id: i64,
        employee_id: i64,
        limit: i32,
        offset: i32,
    ) -> Result<(Vec<EmployeeChecklistRecord>, i64), OnboardingError>;
    async fn update_employee_checklist_status(
        &self,
        business_id: i64,
        checklist_id: i64,
        status: &str,
    ) -> Result<(), OnboardingError>;

    async fn create_employee_checklist_item(
        &self,
        business_id: i64,
        employee_checklist_id: i64,
        checklist_item_id: i64,
        assigned_to_employee_id: i64,
        due_date: &str,
    ) -> Result<(), OnboardingError>;
    async fn get_checklist_item(
        &self,
        business_id: i64,
        item_id: i64,
    ) -> Result<EmployeeChecklistItemRecord, OnboardingError>;
    async fn complete_checklist_item(
        &self,
        business_id: i64,
        item_id: i64,
        completed_by: i64,
    ) -> Result<(), OnboardingError>;
    async fn complete_checklist_item_with_attachment(
        &self,
        business_id: i64,
        item_id: i64,
        completed_by: i64,
        attachment_url: Option<&str>,
    ) -> Result<(), OnboardingError>;
    async fn get_checklist_completion_stats(
        &self,
        business_id: i64,
        checklist_id: i64,
    ) -> Result<(i32, i32), OnboardingError>;
    async fn list_employee_checklist_items(
        &self,
        business_id: i64,
        employee_checklist_id: i64,
    ) -> Result<Vec<EmployeeChecklistItemRecord>, OnboardingError>;
    async fn employee_belongs_to_business(
        &self,
        business_id: i64,
        employee_id: i64,
    ) -> Result<bool, OnboardingError>;
    async fn get_employee_id_by_user_id(
        &self,
        business_id: i64,
        user_id: i64,
    ) -> Result<i64, OnboardingError>;
}

pub struct OnboardingService {
    repository: Arc<dyn OnboardingRepository>,
    tenant: Arc<dyn TenantResolver>,
}

pub type HrOnboardingService = OnboardingService;
pub type HrTenantResolver = TenantResolver;

impl OnboardingService {
    pub fn new(repository: Arc<dyn OnboardingRepository>, tenant: Arc<dyn TenantResolver>) -> Self {
        Self { repository, tenant }
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn list_templates(
        &self,
        business_id: i64,
        mut params: ListTemplatesParams,
    ) -> Result<(Vec<ChecklistTemplateRecord>, i64), OnboardingError> {
        if business_id <= 0 {
            return Err(OnboardingError::ChecklistAccessDenied);
        }
        if params.limit <= 0 {
            params.limit = 20;
        }
        if params.limit > 100 {
            params.limit = 100;
        }
        if params.offset < 0 {
            params.offset = 0;
        }
        self.repository
            .list_templates_filtered(business_id, &params)
            .await
    }

    pub async fn create_template(
        &self,
        auth_user: &AuthUser,
        business_id: i64,
        mut params: CreateTemplateParams,
    ) -> Result<ChecklistTemplateRecord, OnboardingError> {
        if business_id <= 0 || !has_onboarding_manage_permission(auth_user, Some(business_id)) {
            return Err(OnboardingError::ChecklistAccessDenied);
        }
        params.name = params.name.trim().to_string();
        if params.trigger_type.is_empty() {
            params.trigger_type = TRIGGER_TYPE_ONBOARDING.to_string();
        }
        validate_create_template_params(&params.name, &params.trigger_type)?;
        self.repository.create_template(business_id, &params).await
    }

    pub async fn update_template(
        &self,
        auth_user: &AuthUser,
        business_id: i64,
        id: i64,
        mut params: UpdateTemplateParams,
    ) -> Result<(), OnboardingError> {
        if business_id <= 0 || !has_onboarding_manage_permission(auth_user, Some(business_id)) {
            return Err(OnboardingError::ChecklistAccessDenied);
        }
        let existing = self.repository.get_template(business_id, id).await?;

        params.name = params.name.trim().to_string();
        if params.name.is_empty() {
            return Err(OnboardingError::EmptyTemplateName);
        }
        if let Some(trigger_type) = &params.trigger_type {
            let trimmed = trigger_type.trim().to_string();
            if trimmed.is_empty() {
                return Err(OnboardingError::InvalidTriggerType);
            }
            params.trigger_type = Some(trimmed);
        }
        if params.trigger_type.is_none() {
            params.trigger_type = Some(existing.trigger_type.clone());
        }
        validate_create_template_params(
            &params.name,
            params.trigger_type.as_deref().unwrap_or_default(),
        )?;
        self.repository
            .update_template(business_id, id, &params)
            .await
    }

    pub async fn add_item_to_template(
        &self,
        auth_user: &AuthUser,
        business_id: i64,
        template_id: i64,
        mut params: CreateTemplateItemParams,
    ) -> Result<ChecklistItemRecord, OnboardingError> {
        if business_id <= 0 || !has_onboarding_manage_permission(auth_user, Some(business_id)) {
            return Err(OnboardingError::ChecklistAccessDenied);
        }
        let _ = self
            .repository
            .get_template(business_id, template_id)
            .await?;
        if params.assignee_role.is_empty() {
            params.assignee_role = "employee".to_string();
        }
        self.repository
            .create_template_item(business_id, template_id, &params)
            .await
    }

    pub async fn trigger_checklist(
        &self,
        auth_user: &AuthUser,
        business_id: i64,
        employee_id: i64,
        template_id: i64,
        trigger_date: NaiveDate,
    ) -> Result<EmployeeChecklistRecord, OnboardingError> {
        if business_id <= 0 || !has_onboarding_manage_permission(auth_user, Some(business_id)) {
            return Err(OnboardingError::ChecklistAccessDenied);
        }
        let belongs = self
            .repository
            .employee_belongs_to_business(business_id, employee_id)
            .await?;
        if !belongs {
            return Err(OnboardingError::EmployeeNotFound);
        }
        let _ = self
            .repository
            .get_template(business_id, template_id)
            .await?;
        self.repository
            .trigger_checklist(business_id, employee_id, template_id, trigger_date)
            .await
    }

    pub async fn complete_checklist_item(
        &self,
        auth_user: &AuthUser,
        business_id: i64,
        item_id: i64,
        completed_by: i64,
        attachment_url: Option<&str>,
    ) -> Result<(), OnboardingError> {
        if business_id <= 0 {
            return Err(OnboardingError::ChecklistAccessDenied);
        }
        let item = self
            .repository
            .get_checklist_item(business_id, item_id)
            .await?;
        let mut normalized_attachment: Option<String> = None;
        if let Some(url) = attachment_url {
            let normalized = url.trim().to_string();
            validate_attachment_url(&normalized)?;
            normalized_attachment = Some(normalized);
        }

        if auth_user.user_id != completed_by {
            return Err(OnboardingError::ChecklistAccessDenied);
        }
        if !has_onboarding_manage_permission(auth_user, Some(business_id)) {
            let caller_employee_id = self
                .repository
                .get_employee_id_by_user_id(business_id, completed_by)
                .await
                .unwrap_or(0);
            if caller_employee_id <= 0 || item.assigned_to_employee_id != caller_employee_id {
                return Err(OnboardingError::ChecklistAccessDenied);
            }
        }
        if item.status == ITEM_STATUS_COMPLETED || item.status == ITEM_STATUS_COMPLETED_LEGACY {
            return Err(OnboardingError::ChecklistAlreadyCompleted);
        }
        self.repository
            .complete_checklist_item_with_attachment(
                business_id,
                item_id,
                completed_by,
                normalized_attachment.as_deref(),
            )
            .await
    }

    pub async fn get_employee_checklist(
        &self,
        business_id: i64,
        employee_id: i64,
        checklist_id: i64,
    ) -> Result<EmployeeChecklistRecord, OnboardingError> {
        self.repository
            .get_employee_checklist(business_id, employee_id, checklist_id)
            .await
    }

    pub async fn get_latest_employee_checklist(
        &self,
        business_id: i64,
        employee_id: i64,
    ) -> Result<EmployeeChecklistRecord, OnboardingError> {
        self.repository
            .get_latest_employee_checklist(business_id, employee_id)
            .await
    }

    pub async fn list_employee_checklists(
        &self,
        business_id: i64,
        employee_id: i64,
        mut params: ListEmployeeChecklistsParams,
    ) -> Result<(Vec<EmployeeChecklistRecord>, i64), OnboardingError> {
        if params.limit <= 0 {
            params.limit = 20;
        }
        if params.limit > 100 {
            params.limit = 100;
        }
        let (items, total) = self
            .repository
            .list_employee_checklists(business_id, employee_id, params.limit, params.offset)
            .await?;
        Ok((items, total))
    }

    pub async fn get_checklist_completion_stats(
        &self,
        business_id: i64,
        checklist_id: i64,
    ) -> Result<(i32, i32), OnboardingError> {
        self.repository
            .get_checklist_completion_stats(business_id, checklist_id)
            .await
    }

    #[allow(dead_code)]
    pub async fn update_employee_checklist_status(
        &self,
        business_id: i64,
        checklist_id: i64,
        status: &str,
    ) -> Result<(), OnboardingError> {
        self.repository
            .update_employee_checklist_status(business_id, checklist_id, status)
            .await
    }

    #[allow(dead_code)]
    pub async fn create_employee_checklist_item(
        &self,
        business_id: i64,
        employee_checklist_id: i64,
        checklist_item_id: i64,
        assigned_to_employee_id: i64,
        due_date: &str,
    ) -> Result<(), OnboardingError> {
        self.repository
            .create_employee_checklist_item(
                business_id,
                employee_checklist_id,
                checklist_item_id,
                assigned_to_employee_id,
                due_date,
            )
            .await
    }

    #[allow(dead_code)]
    pub async fn list_template_items(
        &self,
        business_id: i64,
        template_id: i64,
    ) -> Result<Vec<ChecklistItemRecord>, OnboardingError> {
        self.repository
            .list_template_items(business_id, template_id)
            .await
    }

    #[allow(dead_code)]
    pub async fn list_employee_checklist_items(
        &self,
        business_id: i64,
        employee_checklist_id: i64,
    ) -> Result<Vec<EmployeeChecklistItemRecord>, OnboardingError> {
        self.repository
            .list_employee_checklist_items(business_id, employee_checklist_id)
            .await
    }
}

pub fn has_onboarding_manage_permission(auth_user: &AuthUser, business_id: Option<i64>) -> bool {
    if let Some(business_id) = business_id {
        if business_id > 0 {
            if auth_user.business_id > 0 && auth_user.business_id != business_id {
                return false;
            }
            if let Some(access) = &auth_user.effective_access {
                if access.business_id > 0 && access.business_id != business_id {
                    return false;
                }
            }
        }
    }
    (auth_user.has_app_permission(APP_HR, PERMISSION_MANAGE_EMPLOYEES)
        || auth_user.is_business_admin())
        && auth_user.has_any_app_scope(APP_HR)
}
