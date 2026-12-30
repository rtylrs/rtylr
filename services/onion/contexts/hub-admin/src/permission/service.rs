use std::sync::Arc;

use onion_platform::backplane::Backplane;
use onion_platform::tenant::TenantResolver;

use crate::authorization::get_role_grants;
use crate::permission::domain::{
    AssignRoleInput, AssignmentFilter, AuditFilter, AuditPage, CreateRoleInput, PermissionEntry,
    PermissionError, PermissionImpact, Role, RoleAssignment, RoleAssignmentPage, RoleFilter,
    RolePage, UpdateRoleInput,
};
use crate::permission::repo::PermissionRepository;

#[derive(Clone)]
pub struct PermissionService {
    pub repo: PermissionRepository,
    pub backplane: Arc<Backplane>,
    pub tenant: Arc<dyn TenantResolver>,
}

fn normalize_role_filter(filter: RoleFilter) -> RoleFilter {
    let mut filter = filter;
    if filter.page < 1 {
        filter.page = 1;
    }
    if filter.page_size < 1 {
        filter.page_size = 50;
    }
    if filter.page_size > 100 {
        filter.page_size = 100;
    }
    filter
}

fn normalize_assignment_filter(filter: AssignmentFilter) -> AssignmentFilter {
    let mut filter = filter;
    if filter.page < 1 {
        filter.page = 1;
    }
    if filter.page_size < 1 {
        filter.page_size = 50;
    }
    if filter.page_size > 100 {
        filter.page_size = 100;
    }
    filter
}

fn normalize_audit_filter(filter: AuditFilter) -> AuditFilter {
    let mut filter = filter;
    if filter.page < 1 {
        filter.page = 1;
    }
    if filter.page_size < 1 {
        filter.page_size = 50;
    }
    if filter.page_size > 100 {
        filter.page_size = 100;
    }
    filter
}

impl PermissionService {
    pub fn new(
        repo: PermissionRepository,
        backplane: Arc<Backplane>,
        tenant: Arc<dyn TenantResolver>,
    ) -> Self {
        Self {
            repo,
            backplane,
            tenant,
        }
    }

    async fn invalidate_roles_scope(&self, business_id: i64) {
        self.backplane
            .invalidate(&[
                format!("cache:roles:{business_id}:*"),
                format!("cache:business:{business_id}:*"),
                format!("cache:user:*:business:{business_id}:me"),
            ])
            .await;
    }

    pub async fn list_permission_catalog(&self) -> Result<Vec<PermissionEntry>, PermissionError> {
        self.repo.list_permission_catalog().await
    }

    pub async fn list_managed_roles(
        &self,
        business_id: i64,
        filter: RoleFilter,
    ) -> Result<RolePage, PermissionError> {
        self.repo
            .list_normalized(business_id, normalize_role_filter(filter))
            .await
    }

    pub async fn get_managed_role(
        &self,
        business_id: i64,
        role_id: i64,
    ) -> Result<Role, PermissionError> {
        self.repo.get_normalized(business_id, role_id).await
    }

    /// These rights together with those that come from the parent role.
    pub async fn full_rights(
        &self,
        business_id: i64,
        own: &[String],
        parent_role_id: Option<i64>,
    ) -> Result<Vec<String>, PermissionError> {
        let mut rights = own.to_vec();
        if let Some(parent) = parent_role_id {
            let mut grants = get_role_grants(&self.repo.pool, business_id, &[parent])
                .await
                .map_err(PermissionError::from)?;
            if let Some((_, inherited)) = grants.remove(&parent) {
                rights.extend(inherited);
            }
        }
        Ok(rights)
    }

    pub async fn create_managed_role(
        &self,
        business_id: i64,
        actor_id: i64,
        mut input: CreateRoleInput,
    ) -> Result<Role, PermissionError> {
        if input.name.is_empty() {
            return Err(PermissionError::Other("name is required".into()));
        }
        if input.app_id.is_empty() {
            input.app_id = "dash".into();
        }
        let role = self
            .repo
            .create_normalized(business_id, actor_id, input)
            .await?;
        self.invalidate_roles_scope(business_id).await;
        Ok(role)
    }

    pub async fn update_managed_role(
        &self,
        business_id: i64,
        actor_id: i64,
        input: UpdateRoleInput,
    ) -> Result<Role, PermissionError> {
        if input.id <= 0 {
            return Err(PermissionError::Other("role id is required".into()));
        }
        if input.name.is_empty() {
            return Err(PermissionError::Other("name is required".into()));
        }
        let role = self
            .repo
            .update_normalized(business_id, actor_id, input)
            .await?;
        self.invalidate_roles_scope(business_id).await;
        Ok(role)
    }

    pub async fn archive_managed_role(
        &self,
        business_id: i64,
        actor_id: i64,
        role_id: i64,
        reason: String,
    ) -> Result<Role, PermissionError> {
        if role_id <= 0 {
            return Err(PermissionError::Other("role id is required".into()));
        }
        let role = self
            .repo
            .archive_normalized(business_id, actor_id, role_id, &reason)
            .await?;
        self.invalidate_roles_scope(business_id).await;
        Ok(role)
    }

    pub async fn clone_managed_role(
        &self,
        business_id: i64,
        actor_id: i64,
        role_id: i64,
        name: String,
        description: String,
    ) -> Result<Role, PermissionError> {
        if role_id <= 0 || name.is_empty() {
            return Err(PermissionError::Other(
                "role id and name are required".into(),
            ));
        }
        let role = self
            .repo
            .clone_normalized(business_id, actor_id, role_id, &name, &description)
            .await?;
        self.invalidate_roles_scope(business_id).await;
        Ok(role)
    }

    pub async fn list_managed_assignments(
        &self,
        business_id: i64,
        filter: AssignmentFilter,
    ) -> Result<RoleAssignmentPage, PermissionError> {
        self.repo
            .list_assignments(business_id, normalize_assignment_filter(filter))
            .await
    }

    pub async fn assign_managed_role(
        &self,
        business_id: i64,
        actor_id: i64,
        input: AssignRoleInput,
    ) -> Result<RoleAssignment, PermissionError> {
        if input.role_id <= 0 || input.app_id.is_empty() {
            return Err(PermissionError::Other(
                "role id and app id are required".into(),
            ));
        }
        if input.user_id.is_none() == input.group_id.is_none() {
            return Err(PermissionError::InvalidAssignmentTarget);
        }
        let assignment = self.repo.assign_role(business_id, actor_id, input).await?;
        self.invalidate_roles_scope(business_id).await;
        Ok(assignment)
    }

    pub async fn get_managed_assignment(
        &self,
        business_id: i64,
        assignment_id: i64,
    ) -> Result<RoleAssignment, PermissionError> {
        if assignment_id <= 0 {
            return Err(PermissionError::RoleNotFound);
        }
        self.repo.get_assignment(business_id, assignment_id).await
    }

    pub async fn remove_managed_assignment(
        &self,
        business_id: i64,
        actor_id: i64,
        assignment_id: i64,
    ) -> Result<(), PermissionError> {
        if assignment_id <= 0 {
            return Err(PermissionError::Other("assignment id is required".into()));
        }
        self.repo
            .remove_assignment(business_id, actor_id, assignment_id)
            .await?;
        self.invalidate_roles_scope(business_id).await;
        Ok(())
    }

    pub async fn preview_managed_permission_impact(
        &self,
        business_id: i64,
        role_id: i64,
        permissions: Vec<String>,
    ) -> Result<PermissionImpact, PermissionError> {
        self.repo
            .preview_permission_impact(business_id, role_id, &permissions)
            .await
    }

    pub async fn list_managed_audit(
        &self,
        business_id: i64,
        filter: AuditFilter,
    ) -> Result<AuditPage, PermissionError> {
        self.repo
            .list_audit(business_id, normalize_audit_filter(filter))
            .await
    }
}
