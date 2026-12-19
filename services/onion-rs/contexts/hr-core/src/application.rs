use std::sync::Arc;

use async_trait::async_trait;
use chrono::{Duration, Utc};
use onion_platform::auth::AuthUser;
use onion_platform::authorization::APP_HR;
use onion_platform::tenant::TenantResolver;

use crate::domain::{
    all_permissions, default_roles, same_email_address, ApprovalChainRecord, CoreError,
    DepartmentRecord, EmployeeRecord, HrConfigRecord, InviteRecord, ListEmployeesParams,
    LocationRecord, PermissionRecord, RoleRecord,
};

#[async_trait]
pub trait CoreRepository: Send + Sync {
    async fn list_employees(
        &self,
        business_id: i64,
        params: &ListEmployeesParams,
    ) -> Result<(Vec<EmployeeRecord>, i64), CoreError>;
    async fn get_employee(
        &self,
        business_id: i64,
        employee_id: i64,
    ) -> Result<EmployeeRecord, CoreError>;
    async fn get_employee_id_by_user_id(
        &self,
        business_id: i64,
        user_id: i64,
    ) -> Result<i64, CoreError>;
    async fn is_business_owner(&self, user_id: i64) -> Result<bool, CoreError>;
    async fn has_permission(
        &self,
        business_id: i64,
        employee_id: i64,
        permission_key: &str,
    ) -> Result<bool, CoreError>;
    async fn has_role(
        &self,
        business_id: i64,
        employee_id: i64,
        role_id: i64,
    ) -> Result<bool, CoreError>;
    async fn list_active_leave_type_ids(&self, business_id: i64) -> Result<Vec<i64>, CoreError>;
    async fn create_employee_with_balances(
        &self,
        business_id: i64,
        employee: &EmployeeRecord,
        leave_type_ids: &[i64],
    ) -> Result<EmployeeRecord, CoreError>;
    async fn create_employee(
        &self,
        business_id: i64,
        employee: &EmployeeRecord,
    ) -> Result<EmployeeRecord, CoreError>;
    async fn update_employee(
        &self,
        business_id: i64,
        employee: &EmployeeRecord,
    ) -> Result<EmployeeRecord, CoreError>;
    async fn deactivate_employee(
        &self,
        business_id: i64,
        employee_id: i64,
        end_date: chrono::NaiveDate,
    ) -> Result<(), CoreError>;
    async fn revoke_access_for_terminated(&self, business_id: i64, user_id: i64);
    async fn seed_default_roles(&self, business_id: i64) -> Result<(), CoreError>;
    async fn assign_default_employee_role(
        &self,
        business_id: i64,
        employee_id: i64,
    ) -> Result<(), CoreError>;
    async fn create_invite_token(
        &self,
        business_id: i64,
        employee_id: i64,
        expires_at: chrono::NaiveDateTime,
    ) -> Result<String, CoreError>;
    async fn get_invite_by_token(&self, token: &str) -> Result<InviteRecord, CoreError>;
    async fn get_account_email(&self, user_id: i64) -> Result<String, CoreError>;
    async fn accept_invite(
        &self,
        business_id: i64,
        employee_id: i64,
        user_id: i64,
        token: &str,
    ) -> Result<(), CoreError>;

    async fn list_departments(
        &self,
        business_id: i64,
        location_id: i64,
    ) -> Result<Vec<DepartmentRecord>, CoreError>;
    async fn create_department(
        &self,
        business_id: i64,
        department: &DepartmentRecord,
    ) -> Result<DepartmentRecord, CoreError>;
    async fn update_department(
        &self,
        business_id: i64,
        department: &DepartmentRecord,
    ) -> Result<DepartmentRecord, CoreError>;

    async fn list_locations(&self, business_id: i64) -> Result<Vec<LocationRecord>, CoreError>;
    async fn get_location(
        &self,
        business_id: i64,
        location_id: i64,
    ) -> Result<LocationRecord, CoreError>;
    async fn create_location(
        &self,
        business_id: i64,
        location: &LocationRecord,
    ) -> Result<LocationRecord, CoreError>;
    async fn update_location(
        &self,
        business_id: i64,
        location: &LocationRecord,
    ) -> Result<LocationRecord, CoreError>;
    async fn update_location_details(
        &self,
        business_id: i64,
        location: &LocationRecord,
    ) -> Result<(), CoreError>;

    async fn list_roles(&self, business_id: i64) -> Result<Vec<RoleRecord>, CoreError>;
    async fn get_role(&self, business_id: i64, role_id: i64) -> Result<RoleRecord, CoreError>;
    async fn create_role(
        &self,
        business_id: i64,
        role: &RoleRecord,
    ) -> Result<RoleRecord, CoreError>;
    async fn update_role(
        &self,
        business_id: i64,
        role: &RoleRecord,
    ) -> Result<RoleRecord, CoreError>;
    async fn assign_role(
        &self,
        business_id: i64,
        employee_id: i64,
        role_id: i64,
    ) -> Result<(), CoreError>;

    async fn get_hr_config(&self, business_id: i64) -> Result<HrConfigRecord, CoreError>;
    async fn upsert_hr_config(
        &self,
        business_id: i64,
        config: &HrConfigRecord,
    ) -> Result<HrConfigRecord, CoreError>;
    async fn get_business_name(&self, business_id: i64) -> Result<String, CoreError>;

    async fn get_approval_chain(
        &self,
        business_id: i64,
        request_type: &str,
    ) -> Result<Option<ApprovalChainRecord>, CoreError>;
    async fn upsert_approval_chain(
        &self,
        business_id: i64,
        chain: &ApprovalChainRecord,
    ) -> Result<ApprovalChainRecord, CoreError>;
}

pub struct CoreService {
    repository: Arc<dyn CoreRepository>,
    tenant: Arc<dyn TenantResolver>,
}

impl CoreService {
    pub fn new(repository: Arc<dyn CoreRepository>, tenant: Arc<dyn TenantResolver>) -> Self {
        Self { repository, tenant }
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn get_employee_id_by_user_id(
        &self,
        business_id: i64,
        user_id: i64,
    ) -> Result<i64, CoreError> {
        self.repository
            .get_employee_id_by_user_id(business_id, user_id)
            .await
    }

    pub async fn has_permission(
        &self,
        business_id: i64,
        employee_id: i64,
        permission_key: &str,
    ) -> Result<bool, CoreError> {
        self.repository
            .has_permission(business_id, employee_id, permission_key)
            .await
    }

    pub async fn has_role(
        &self,
        business_id: i64,
        employee_id: i64,
        role_id: i64,
    ) -> Result<bool, CoreError> {
        self.repository
            .has_role(business_id, employee_id, role_id)
            .await
    }

    pub async fn is_directory_enabled(&self, business_id: i64) -> Result<bool, CoreError> {
        match self.repository.get_hr_config(business_id).await {
            Ok(config) => Ok(config.directory_enabled),
            Err(CoreError::SetupNotComplete) => Ok(false),
            Err(error) => Err(error),
        }
    }

    pub fn has_dash_hr_permission(auth_user: &AuthUser, keys: &[&str]) -> bool {
        if !auth_user.has_any_app_scope(APP_HR) {
            return false;
        }
        for key in keys {
            let dash_permission = match *key {
                "manage_employees" => "hr:employees:manage",
                "manage_roles" => "hr:roles:manage",
                "manage_payroll" => "hr:payroll:manage",
                "view_directory" => "hr:employees:view",
                _ => continue,
            };
            if auth_user.has_app_permission(APP_HR, dash_permission) {
                return true;
            }
        }
        false
    }

    pub async fn has_any_permission(
        &self,
        auth_user: &AuthUser,
        owner_id: i64,
        keys: &[&str],
    ) -> bool {
        if auth_user.user_id <= 0 {
            return false;
        }
        if Self::has_dash_hr_permission(auth_user, keys) {
            return true;
        }
        let Ok(employee_id) = self
            .repository
            .get_employee_id_by_user_id(owner_id, auth_user.user_id)
            .await
        else {
            return false;
        };
        if employee_id <= 0 {
            return false;
        }
        for key in keys {
            if matches!(
                self.repository
                    .has_permission(owner_id, employee_id, key)
                    .await,
                Ok(true)
            ) {
                return true;
            }
        }
        false
    }

    pub async fn can_manage(
        &self,
        auth_user: &AuthUser,
        owner_id: i64,
        permission_key: &str,
    ) -> bool {
        if auth_user.user_id <= 0 {
            return false;
        }
        if matches!(
            self.repository.is_business_owner(auth_user.user_id).await,
            Ok(true)
        ) {
            return true;
        }
        self.has_any_permission(auth_user, owner_id, &[permission_key])
            .await
    }

    pub fn can_view_personal_details(auth_user: &AuthUser) -> bool {
        if !auth_user.has_any_app_scope(APP_HR) {
            return false;
        }
        auth_user.has_app_permission(APP_HR, "hr:employees:manage")
            || auth_user.has_app_permission(APP_HR, "hr:employees:sensitive_view")
    }

    pub async fn can_view_all_compensation(&self, auth_user: &AuthUser, owner_id: i64) -> bool {
        if auth_user.user_id <= 0 {
            return false;
        }
        if auth_user.has_any_app_scope(APP_HR) {
            if auth_user.has_app_permission(APP_HR, "hr:employees:sensitive_view")
                || auth_user.has_app_permission(APP_HR, "hr:payroll:manage")
            {
                return true;
            }
            let Ok(employee_id) = self
                .repository
                .get_employee_id_by_user_id(owner_id, auth_user.user_id)
                .await
            else {
                return false;
            };
            if employee_id <= 0 {
                return false;
            }
            for key in ["manage_employees", "manage_payroll"] {
                if matches!(
                    self.repository
                        .has_permission(owner_id, employee_id, key)
                        .await,
                    Ok(true)
                ) {
                    return true;
                }
            }
            return false;
        }
        self.has_any_permission(auth_user, owner_id, &["manage_employees", "manage_payroll"])
            .await
    }

    fn mask_compensation(
        employee: &EmployeeRecord,
        viewer_user_id: i64,
        can_view_all: bool,
    ) -> EmployeeRecord {
        let mut result = employee.clone();
        let own = viewer_user_id > 0 && employee.user_id == viewer_user_id;
        if !can_view_all && !own {
            result.salary_cents = 0;
            result.hourly_rate_cents = 0;
            result.overtime_rate_cents = 0;
        }
        result
    }

    fn mask_personal_details(
        employee: &EmployeeRecord,
        viewer_user_id: i64,
        can_view_all: bool,
    ) -> EmployeeRecord {
        let mut result = employee.clone();
        let own = viewer_user_id > 0 && employee.user_id == viewer_user_id;
        if !can_view_all && !own {
            result.address.clear();
            result.emergency_contact_name.clear();
            result.emergency_contact_phone.clear();
        }
        if !can_view_all || own {
            result.notes.clear();
        }
        result
    }

    pub async fn list_employees_for_viewer(
        &self,
        auth_user: &AuthUser,
        owner_id: i64,
        mut params: ListEmployeesParams,
    ) -> Result<(Vec<EmployeeRecord>, i64), CoreError> {
        if params.limit <= 0 {
            params.limit = 20;
        }
        if params.limit > 100 {
            params.limit = 100;
        }
        if params.offset < 0 {
            params.offset = 0;
        }
        let (employees, total) = self.repository.list_employees(owner_id, &params).await?;
        let can_view_all = self.can_view_all_compensation(auth_user, owner_id).await;
        let can_view_personal = Self::can_view_personal_details(auth_user);
        let gated = employees
            .into_iter()
            .map(|employee| {
                let masked = Self::mask_compensation(&employee, auth_user.user_id, can_view_all);
                Self::mask_personal_details(&masked, auth_user.user_id, can_view_personal)
            })
            .collect();
        Ok((gated, total))
    }

    pub async fn get_employee_for_viewer(
        &self,
        auth_user: &AuthUser,
        owner_id: i64,
        employee_id: i64,
    ) -> Result<EmployeeRecord, CoreError> {
        let employee = self.repository.get_employee(owner_id, employee_id).await?;
        let can_view_all = self.can_view_all_compensation(auth_user, owner_id).await;
        let can_view_personal = Self::can_view_personal_details(auth_user);
        let masked = Self::mask_compensation(&employee, auth_user.user_id, can_view_all);
        Ok(Self::mask_personal_details(
            &masked,
            auth_user.user_id,
            can_view_personal,
        ))
    }

    fn keep_withheld_fields(
        auth_user: &AuthUser,
        mut incoming: EmployeeRecord,
        stored: &EmployeeRecord,
    ) -> EmployeeRecord {
        let has_sensitive = auth_user.has_any_app_scope(APP_HR)
            && auth_user.has_app_permission(APP_HR, "hr:employees:sensitive_view");
        if !has_sensitive {
            incoming.salary_cents = stored.salary_cents;
            incoming.hourly_rate_cents = stored.hourly_rate_cents;
            incoming.overtime_rate_cents = stored.overtime_rate_cents;
        }
        let own = auth_user.user_id > 0 && stored.user_id == auth_user.user_id;
        if !Self::can_view_personal_details(auth_user) {
            if !own {
                incoming.address = stored.address.clone();
                incoming.emergency_contact_name = stored.emergency_contact_name.clone();
                incoming.emergency_contact_phone = stored.emergency_contact_phone.clone();
            }
            incoming.notes = stored.notes.clone();
        }
        if own {
            incoming.notes = stored.notes.clone();
        }
        incoming
    }

    pub async fn create_employee(
        &self,
        owner_id: i64,
        mut employee: EmployeeRecord,
    ) -> Result<EmployeeRecord, CoreError> {
        let _ = self.repository.seed_default_roles(owner_id).await;
        if employee.status.is_empty() {
            employee.status = "active".to_string();
        }
        if employee.employment_type.is_empty() {
            employee.employment_type = "full_time".to_string();
        }
        let leave_type_ids = self.repository.list_active_leave_type_ids(owner_id).await?;
        self.repository
            .create_employee_with_balances(owner_id, &employee, &leave_type_ids)
            .await
    }

    pub async fn create_employee_for_writer(
        &self,
        auth_user: &AuthUser,
        owner_id: i64,
        employee: EmployeeRecord,
    ) -> Result<EmployeeRecord, CoreError> {
        if !self
            .can_manage(auth_user, owner_id, "manage_employees")
            .await
        {
            return Err(CoreError::PermissionDenied);
        }
        self.create_employee(owner_id, employee).await
    }

    pub async fn update_employee_for_writer(
        &self,
        auth_user: &AuthUser,
        owner_id: i64,
        mut employee: EmployeeRecord,
    ) -> Result<EmployeeRecord, CoreError> {
        if !self
            .can_manage(auth_user, owner_id, "manage_employees")
            .await
        {
            return Err(CoreError::PermissionDenied);
        }
        let stored = self.repository.get_employee(owner_id, employee.id).await?;
        employee = Self::keep_withheld_fields(auth_user, employee, &stored);
        let updated = self.repository.update_employee(owner_id, &employee).await?;
        if updated.status == "terminated" {
            let user_id = if updated.user_id > 0 {
                updated.user_id
            } else {
                match self.repository.get_employee(owner_id, updated.id).await {
                    Ok(record) if record.user_id > 0 => record.user_id,
                    _ => 0,
                }
            };
            if user_id > 0 {
                let business_id = if updated.business_id > 0 {
                    updated.business_id
                } else {
                    owner_id
                };
                self.repository
                    .revoke_access_for_terminated(business_id, user_id)
                    .await;
            }
        }
        let can_view_personal = Self::can_view_personal_details(auth_user);
        Ok(Self::mask_personal_details(
            &updated,
            auth_user.user_id,
            can_view_personal,
        ))
    }

    pub async fn deactivate_employee_for_writer(
        &self,
        auth_user: &AuthUser,
        owner_id: i64,
        employee_id: i64,
    ) -> Result<(), CoreError> {
        if !self
            .can_manage(auth_user, owner_id, "manage_employees")
            .await
        {
            return Err(CoreError::PermissionDenied);
        }
        let existing = self.repository.get_employee(owner_id, employee_id).await?;
        let today = Utc::now().date_naive();
        self.repository
            .deactivate_employee(owner_id, employee_id, today)
            .await?;
        if existing.user_id > 0 {
            self.repository
                .revoke_access_for_terminated(owner_id, existing.user_id)
                .await;
        }
        Ok(())
    }

    pub async fn invite_employee_for_writer(
        &self,
        auth_user: &AuthUser,
        owner_id: i64,
        mut employee: EmployeeRecord,
    ) -> Result<String, CoreError> {
        if !self
            .can_manage(auth_user, owner_id, "manage_employees")
            .await
        {
            return Err(CoreError::PermissionDenied);
        }
        employee.status = "invited".to_string();
        if employee.employment_type.is_empty() {
            employee.employment_type = "full_time".to_string();
        }
        let created = self.repository.create_employee(owner_id, &employee).await?;
        self.repository
            .assign_default_employee_role(owner_id, created.id)
            .await?;
        let expires_at = Utc::now() + Duration::hours(72);
        self.repository
            .create_invite_token(owner_id, created.id, expires_at.naive_utc())
            .await
    }

    pub async fn verify_invite_token(&self, token: &str) -> Result<InviteRecord, CoreError> {
        let invite = self.repository.get_invite_by_token(token).await?;
        if let Some(expires_at) = invite.expires_at {
            if Utc::now().naive_utc() > expires_at {
                return Err(CoreError::InviteTokenExpired);
            }
        }
        Ok(invite)
    }

    pub async fn accept_invite_for_caller(
        &self,
        token: &str,
        caller_user_id: i64,
    ) -> Result<(), CoreError> {
        let invite = self.verify_invite_token(token).await?;
        let invited = self
            .repository
            .get_employee(invite.owner_id, invite.employee_id)
            .await?;
        let caller_email = self.repository.get_account_email(caller_user_id).await?;
        if !same_email_address(&invited.email, &caller_email) {
            return Err(CoreError::InviteRecipientMismatch);
        }
        self.repository
            .accept_invite(invite.owner_id, invite.employee_id, caller_user_id, token)
            .await
    }

    pub async fn create_invite_for_employee(
        &self,
        auth_user: &AuthUser,
        owner_id: i64,
        employee_id: i64,
    ) -> Result<(String, i64), CoreError> {
        if !self
            .can_manage(auth_user, owner_id, "manage_employees")
            .await
        {
            return Err(CoreError::PermissionDenied);
        }
        let _employee = self.repository.get_employee(owner_id, employee_id).await?;
        let expires_at = Utc::now() + Duration::hours(72);
        let token = self
            .repository
            .create_invite_token(owner_id, employee_id, expires_at.naive_utc())
            .await?;
        Ok((token, expires_at.timestamp()))
    }

    pub async fn list_departments(
        &self,
        owner_id: i64,
        location_id: i64,
    ) -> Result<Vec<DepartmentRecord>, CoreError> {
        self.repository
            .list_departments(owner_id, location_id)
            .await
    }

    pub async fn create_department(
        &self,
        owner_id: i64,
        department: DepartmentRecord,
    ) -> Result<DepartmentRecord, CoreError> {
        self.repository
            .create_department(owner_id, &department)
            .await
    }

    pub async fn update_department(
        &self,
        owner_id: i64,
        department: DepartmentRecord,
    ) -> Result<DepartmentRecord, CoreError> {
        self.repository
            .update_department(owner_id, &department)
            .await
    }

    pub async fn list_locations(&self, owner_id: i64) -> Result<Vec<LocationRecord>, CoreError> {
        self.repository.list_locations(owner_id).await
    }

    pub async fn get_location(
        &self,
        owner_id: i64,
        location_id: i64,
    ) -> Result<LocationRecord, CoreError> {
        self.repository.get_location(owner_id, location_id).await
    }

    pub async fn create_location(
        &self,
        owner_id: i64,
        location: LocationRecord,
    ) -> Result<LocationRecord, CoreError> {
        self.repository.create_location(owner_id, &location).await
    }

    pub async fn update_location(
        &self,
        owner_id: i64,
        location: LocationRecord,
    ) -> Result<LocationRecord, CoreError> {
        self.repository.update_location(owner_id, &location).await
    }

    pub async fn update_location_details(
        &self,
        owner_id: i64,
        location: LocationRecord,
    ) -> Result<(), CoreError> {
        self.repository
            .update_location_details(owner_id, &location)
            .await
    }

    pub async fn list_roles(&self, owner_id: i64) -> Result<Vec<RoleRecord>, CoreError> {
        self.repository.list_roles(owner_id).await
    }

    pub async fn create_role(
        &self,
        owner_id: i64,
        role: RoleRecord,
    ) -> Result<RoleRecord, CoreError> {
        self.repository.create_role(owner_id, &role).await
    }

    pub async fn get_role(&self, owner_id: i64, role_id: i64) -> Result<RoleRecord, CoreError> {
        self.repository.get_role(owner_id, role_id).await
    }

    pub async fn update_role(
        &self,
        owner_id: i64,
        role: RoleRecord,
    ) -> Result<RoleRecord, CoreError> {
        self.repository.update_role(owner_id, &role).await
    }

    pub async fn assign_role(
        &self,
        owner_id: i64,
        employee_id: i64,
        role_id: i64,
    ) -> Result<(), CoreError> {
        self.repository
            .assign_role(owner_id, employee_id, role_id)
            .await
    }

    pub async fn create_role_for_writer(
        &self,
        auth_user: &AuthUser,
        owner_id: i64,
        role: RoleRecord,
    ) -> Result<RoleRecord, CoreError> {
        if !self.can_manage(auth_user, owner_id, "manage_roles").await {
            return Err(CoreError::PermissionDenied);
        }
        self.create_role(owner_id, role).await
    }

    pub async fn update_role_for_writer(
        &self,
        auth_user: &AuthUser,
        owner_id: i64,
        role: RoleRecord,
    ) -> Result<RoleRecord, CoreError> {
        if !self.can_manage(auth_user, owner_id, "manage_roles").await {
            return Err(CoreError::PermissionDenied);
        }
        self.update_role(owner_id, role).await
    }

    pub async fn assign_role_for_writer(
        &self,
        auth_user: &AuthUser,
        owner_id: i64,
        employee_id: i64,
        role_id: i64,
    ) -> Result<(), CoreError> {
        if !self.can_manage(auth_user, owner_id, "manage_roles").await {
            return Err(CoreError::PermissionDenied);
        }
        self.assign_role(owner_id, employee_id, role_id).await
    }

    pub fn list_permission_catalog(&self) -> Vec<PermissionRecord> {
        all_permissions()
    }

    pub async fn get_hr_config(&self, owner_id: i64) -> Result<HrConfigRecord, CoreError> {
        let mut config = self.repository.get_hr_config(owner_id).await?;
        config.company_name = self.repository.get_business_name(owner_id).await?;
        Ok(config)
    }

    pub async fn get_raw_hr_config(&self, owner_id: i64) -> Result<HrConfigRecord, CoreError> {
        self.repository.get_hr_config(owner_id).await
    }

    pub async fn upsert_hr_config(
        &self,
        owner_id: i64,
        config: HrConfigRecord,
    ) -> Result<HrConfigRecord, CoreError> {
        self.repository.upsert_hr_config(owner_id, &config).await
    }

    pub async fn upsert_hr_config_resolved(
        &self,
        owner_id: i64,
        config: HrConfigRecord,
    ) -> Result<HrConfigRecord, CoreError> {
        self.repository.upsert_hr_config(owner_id, &config).await?;
        self.get_hr_config(owner_id).await
    }

    pub async fn get_approval_chain(
        &self,
        owner_id: i64,
        request_type: &str,
    ) -> Result<Option<ApprovalChainRecord>, CoreError> {
        self.repository
            .get_approval_chain(owner_id, request_type)
            .await
    }

    pub async fn upsert_approval_chain(
        &self,
        owner_id: i64,
        chain: ApprovalChainRecord,
    ) -> Result<ApprovalChainRecord, CoreError> {
        self.repository
            .upsert_approval_chain(owner_id, &chain)
            .await
    }

    pub async fn can_manage_approval_chain(&self, auth_user: &AuthUser, owner_id: i64) -> bool {
        if self
            .can_manage(auth_user, owner_id, "manage_approval_chains")
            .await
        {
            return true;
        }
        if Self::has_dash_hr_permission(auth_user, &["manage_employees"]) {
            return true;
        }
        self.has_any_permission(
            auth_user,
            owner_id,
            &["manage_approval_chains", "manage_employees"],
        )
        .await
    }

    pub fn seed_default_roles_snapshot() -> Vec<RoleRecord> {
        default_roles()
    }
}
