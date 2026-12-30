use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use chrono::Duration;
use onion_platform::authorization::{resolve, AssignmentSource, EffectiveAccess};
use onion_platform::backplane::Backplane;
use onion_platform::email::same_address;
use onion_platform::tenant::TenantResolver;

use crate::authorization::{
    can_delegate_permissions, get_business_apps, get_effective_access_for_profile,
    is_tenant_app_id, load_snapshot, scope_signature, RoleGrant,
};
use crate::email;
use crate::notification::{create_notifications, record_team_audit, record_team_audits};
use crate::security_crypto::{hash_password, random_hex, validate_password_strength};
use crate::team::domain::{
    AccessRequest, AppRoleAssignmentInput, BulkInviteInput, BulkInviteResult, DelegationCurrent,
    Group, GroupDetail, GroupSummary, InviteDetails, InviteUserInput, StaffUser, TeamError,
    UpdatePermissionsInput,
};
use crate::team::repo::{check_member_access, InviteTokenLookup, InviteTokenRow, TeamRepository};

#[derive(Clone)]
pub struct TeamService {
    pub repo: TeamRepository,
    pub backplane: Arc<Backplane>,
    pub tenant: Arc<dyn TenantResolver>,
    pub auth_app_url: String,
}

fn member_label(name: &str, email: &str) -> String {
    let name = name.trim();
    let email = email.trim();
    match (name.is_empty(), email.is_empty()) {
        (false, false) => format!("{name} ({email})"),
        (false, true) => name.to_string(),
        (true, false) => email.to_string(),
        (true, true) => "a member".to_string(),
    }
}

fn source_is_explicit(source: &AssignmentSource) -> bool {
    matches!(source, AssignmentSource::Explicit)
}

fn grants_of_assignments(
    assignments: &[onion_platform::authorization::RoleAssignment],
) -> Vec<RoleGrant> {
    let mut grants = Vec::new();
    for assignment in assignments {
        if assignment.group_id.is_some() || !source_is_explicit(&assignment.source) {
            continue;
        }
        for role_id in &assignment.role_ids {
            grants.push(RoleGrant::new(
                assignment.app_id.clone(),
                *role_id,
                scope_signature(&assignment.scopes),
            ));
        }
    }
    grants
}

fn grants_of_inputs(inputs: &[AppRoleAssignmentInput]) -> Vec<RoleGrant> {
    let mut grants = Vec::new();
    for input in inputs {
        for role_id in &input.role_ids {
            grants.push(RoleGrant::new(
                input.app_id.clone(),
                *role_id,
                scope_signature(&input.scopes),
            ));
        }
    }
    grants
}

fn grants_of_group_assignments(
    assignments: &[onion_platform::authorization::RoleAssignment],
) -> Vec<RoleGrant> {
    let mut grants = Vec::new();
    for assignment in assignments {
        for role_id in &assignment.role_ids {
            grants.push(RoleGrant::new(
                assignment.app_id.clone(),
                *role_id,
                scope_signature(&assignment.scopes),
            ));
        }
    }
    grants
}

fn diff_grants(current: &[RoleGrant], next: &[RoleGrant]) -> (Vec<RoleGrant>, Vec<RoleGrant>) {
    let have: HashSet<&RoleGrant> = current.iter().collect();
    let want: HashSet<&RoleGrant> = next.iter().collect();
    let added = next
        .iter()
        .filter(|grant| !have.contains(*grant))
        .cloned()
        .collect();
    let removed = current
        .iter()
        .filter(|grant| !want.contains(*grant))
        .cloned()
        .collect();
    (added, removed)
}

fn changed_group_ids(current: &[i64], next: &[i64]) -> Vec<i64> {
    let mut seen: HashMap<i64, u8> = HashMap::new();
    for id in current {
        *seen.entry(*id).or_default() |= 1;
    }
    for id in next {
        *seen.entry(*id).or_default() |= 2;
    }
    let mut changed: Vec<i64> = seen
        .into_iter()
        .filter_map(|(id, mask)| (mask != 3).then_some(id))
        .collect();
    changed.sort_unstable();
    changed
}

impl TeamService {
    pub fn new(
        repo: TeamRepository,
        backplane: Arc<Backplane>,
        tenant: Arc<dyn TenantResolver>,
        auth_app_url: String,
    ) -> Self {
        Self {
            repo,
            backplane,
            tenant,
            auth_app_url,
        }
    }

    pub async fn get_user_info(&self, user_id: i64) -> (String, String) {
        match self.repo.get_user_by_id(user_id).await {
            Ok(Some((email, full_name, _))) => (email, full_name),
            _ => (String::new(), String::new()),
        }
    }

    async fn invalidate_user(&self, user_id: i64) {
        self.backplane
            .invalidate(&[format!("cache:user:{user_id}:*")])
            .await;
    }

    async fn invalidate_business_team(&self, business_id: i64) {
        self.backplane
            .invalidate(&[format!("cache:business:{business_id}:*")])
            .await;
    }

    async fn invalidate_subscription(&self, business_id: i64) {
        self.backplane
            .invalidate(&[
                format!("cache:subscription:business:{business_id}"),
                format!("cache:subscription:business:{business_id}:*"),
            ])
            .await;
    }

    async fn invalidate_member_scopes(&self, business_id: i64, user_ids: &[i64]) {
        for user_id in user_ids {
            if *user_id != 0 {
                self.invalidate_user(*user_id).await;
            }
        }
        if business_id != 0 {
            self.invalidate_business_team(business_id).await;
        }
    }

    pub async fn require_team_manager(
        &self,
        actor_id: i64,
        business_id: i64,
    ) -> Result<i64, TeamError> {
        self.require_team_manager_inner(actor_id, business_id).await
    }

    async fn require_team_manager_inner(
        &self,
        actor_id: i64,
        business_id: i64,
    ) -> Result<i64, TeamError> {
        if actor_id <= 0 || business_id <= 0 {
            return Err(TeamError::Forbidden);
        }
        let business = self
            .repo
            .get_business_by_id(business_id)
            .await
            .map_err(|_| TeamError::Forbidden)?;
        let Some((_, owner_id)) = business else {
            return Err(TeamError::Forbidden);
        };
        if owner_id <= 0 {
            return Err(TeamError::Forbidden);
        }
        if actor_id == owner_id {
            return Ok(owner_id);
        }
        let apps = get_business_apps(&self.repo.pool, business_id)
            .await
            .map_err(|_| TeamError::Forbidden)?;
        let snapshot = load_snapshot(&self.repo.pool, business_id, actor_id, &apps)
            .await
            .map_err(|_| TeamError::Forbidden)?
            .ok_or(TeamError::Forbidden)?;
        if !snapshot.membership_active {
            return Err(TeamError::Forbidden);
        }
        let access = resolve(snapshot);
        if access.is_owner
            || access.is_admin
            || access
                .dash_permissions
                .contains(&"hub:team:edit".to_string())
            || access
                .dash_permissions
                .contains(&"hub:groups:manage".to_string())
        {
            return Ok(owner_id);
        }
        Err(TeamError::Forbidden)
    }

    async fn delegation_access(
        &self,
        actor_id: i64,
        business_id: i64,
    ) -> Result<(EffectiveAccess, bool), TeamError> {
        let business = self
            .repo
            .get_business_by_id(business_id)
            .await
            .map_err(|_| TeamError::DelegationCeiling)?;
        let Some((_, owner_id)) = business else {
            return Err(TeamError::DelegationCeiling);
        };
        if actor_id == owner_id {
            return Ok((EffectiveAccess::default(), true));
        }
        let apps = get_business_apps(&self.repo.pool, business_id)
            .await
            .map_err(|_| TeamError::DelegationCeiling)?;
        let snapshot = load_snapshot(&self.repo.pool, business_id, actor_id, &apps)
            .await
            .map_err(|_| TeamError::DelegationCeiling)?
            .ok_or(TeamError::DelegationCeiling)?;
        if !snapshot.membership_active {
            return Err(TeamError::DelegationCeiling);
        }
        let access = resolve(snapshot);
        let unrestricted = access.is_owner || access.is_admin;
        Ok((access, unrestricted))
    }

    async fn grants_within_ceiling(
        &self,
        business_id: i64,
        access: &EffectiveAccess,
        grants: &[RoleGrant],
    ) -> bool {
        let role_ids: Vec<i64> = grants.iter().map(|grant| grant.role_id).collect();
        let Ok(known) = self.repo.role_grants(business_id, &role_ids).await else {
            return false;
        };
        grants.iter().all(|grant| {
            known
                .get(&grant.role_id)
                .is_some_and(|(app_id, permissions)| {
                    *app_id == grant.app_id
                        && can_delegate_permissions(
                            Some(access),
                            app_id,
                            permissions,
                            &grant.scopes,
                        )
                })
        })
    }

    async fn enforce_authorization_delegation(
        &self,
        actor_id: i64,
        business_id: i64,
        input: &UpdatePermissionsInput,
        current: Option<&DelegationCurrent>,
    ) -> Result<(), TeamError> {
        let (access, unrestricted) = self.delegation_access(actor_id, business_id).await?;
        if unrestricted {
            return Ok(());
        }
        if input.member_type == "admin"
            || current.is_some_and(|current| {
                current.member_type == "admin"
                    && !input.member_type.is_empty()
                    && input.member_type != "admin"
            })
        {
            return Err(TeamError::DelegationCeiling);
        }
        if input.licensed_app_ids.is_some()
            && !access
                .dash_permissions
                .contains(&"hub:licenses:manage".to_string())
        {
            return Err(TeamError::DelegationCeiling);
        }
        if let Some(group_ids) = &input.group_ids {
            if !access
                .dash_permissions
                .contains(&"hub:team:edit".to_string())
            {
                return Err(TeamError::DelegationCeiling);
            }
            let current_groups = current.map(|c| c.group_ids.as_slice()).unwrap_or(&[]);
            for group_id in changed_group_ids(current_groups, group_ids) {
                let Ok(group) = self.repo.get_group(business_id, group_id).await else {
                    return Err(TeamError::DelegationCeiling);
                };
                let grants = grants_of_group_assignments(&group.permission_profile_assignments);
                if !self
                    .grants_within_ceiling(business_id, &access, &grants)
                    .await
                {
                    return Err(TeamError::DelegationCeiling);
                }
            }
        }
        let Some(assignments) = &input.permission_profile_assignments else {
            return Ok(());
        };
        for assignment in assignments {
            if assignment.role_ids.is_empty() {
                return Err(TeamError::DelegationCeiling);
            }
        }
        let current_grants = current.map(|c| c.grants.as_slice()).unwrap_or(&[]);
        let (added, removed) = diff_grants(current_grants, &grants_of_inputs(assignments));
        if added.is_empty() && removed.is_empty() {
            return Ok(());
        }
        if !access
            .dash_permissions
            .contains(&"hub:roles:edit".to_string())
        {
            return Err(TeamError::DelegationCeiling);
        }
        if !self
            .grants_within_ceiling(business_id, &access, &added)
            .await
            || !self
                .grants_within_ceiling(business_id, &access, &removed)
                .await
        {
            return Err(TeamError::DelegationCeiling);
        }
        Ok(())
    }

    async fn enforce_group_membership_delegation(
        &self,
        actor_id: i64,
        business_id: i64,
        group: &Group,
    ) -> Result<(), TeamError> {
        let (access, unrestricted) = self.delegation_access(actor_id, business_id).await?;
        if unrestricted {
            return Ok(());
        }
        let grants = grants_of_group_assignments(&group.permission_profile_assignments);
        if !self
            .grants_within_ceiling(business_id, &access, &grants)
            .await
        {
            return Err(TeamError::DelegationCeiling);
        }
        Ok(())
    }

    pub async fn list_staff_users_by_business(
        &self,
        business_id: i64,
        page: i64,
        page_size: i64,
    ) -> Result<(Vec<StaffUser>, bool), String> {
        let (limit, offset) = paginate_team(page, page_size);
        let mut rows = self
            .repo
            .list_staff_users_by_business(business_id, limit + 1, offset)
            .await?;
        let has_more = rows.len() as i64 > limit;
        if has_more {
            rows.truncate(limit as usize);
        }
        Ok((rows, has_more))
    }

    pub async fn count_staff_users_by_business(&self, business_id: i64) -> Result<i64, String> {
        self.repo.count_staff_users_by_business(business_id).await
    }

    pub async fn get_staff_user(
        &self,
        business_id: i64,
        user_id: i64,
    ) -> Result<StaffUser, TeamError> {
        if user_id == 0 {
            return Err(TeamError::UserNotFound);
        }
        self.repo.get_staff_user(business_id, user_id).await
    }

    pub async fn existing_member_ids(
        &self,
        business_id: i64,
        user_ids: &[i64],
    ) -> Result<HashSet<i64>, String> {
        self.repo.existing_member_ids(business_id, user_ids).await
    }

    pub async fn get_effective_access(
        &self,
        business_id: i64,
        user_id: i64,
    ) -> Result<EffectiveAccess, String> {
        get_effective_access_for_profile(&self.repo.pool, business_id, user_id).await
    }

    /// Names shown in an invitation email: who invited, and to which business.
    pub async fn invite_sender(&self, actor_id: i64, business_id: i64) -> (String, String) {
        let mut inviter_name = String::new();
        if let Ok(Some((email, full_name, _))) = self.repo.get_user_by_id(actor_id).await {
            inviter_name = full_name.trim().to_string();
            if inviter_name.is_empty() {
                inviter_name = email.trim().to_string();
            }
        }
        let mut business_name = String::new();
        if let Ok(Some((name, _))) = self.repo.get_business_by_id(business_id).await {
            business_name = name.trim().to_string();
        }
        (inviter_name, business_name)
    }

    /// Sends the link to the address of the account it is for.
    pub async fn enqueue_invite_email(
        &self,
        (inviter_name, business_name): &(String, String),
        user_id: i64,
        invite_link: &str,
    ) -> Result<(), String> {
        let (to_email, _, _) = self
            .repo
            .get_user_by_id(user_id)
            .await?
            .ok_or("invited user was not found")?;
        email::enqueue_invitation(
            &self.repo.pool,
            to_email.trim(),
            inviter_name,
            business_name,
            invite_link,
        )
        .await
    }

    pub async fn enqueue_access_request_email(
        &self,
        business_id: i64,
        requester_name: &str,
        requester_email: &str,
        app: &str,
    ) -> Result<(), String> {
        let owner_email = match self.repo.get_business_by_id(business_id).await {
            Ok(Some((_, owner_id))) => self
                .repo
                .get_user_by_id(owner_id)
                .await
                .ok()
                .flatten()
                .map(|(email, _, _)| email)
                .unwrap_or_default(),
            _ => String::new(),
        };
        if owner_email.is_empty() {
            return Ok(());
        }
        email::enqueue_access_request(
            &self.repo.pool,
            &owner_email,
            requester_name,
            requester_email,
            app,
        )
        .await
    }

    pub async fn notify_admins_of_access_request(
        &self,
        business_id: i64,
        requester_name: &str,
        app: &str,
    ) {
        let recipients = match self.repo.get_admins_and_owner_user_ids(business_id).await {
            Ok(ids) if !ids.is_empty() => ids,
            _ => return,
        };
        let owner_id = self
            .repo
            .get_business_by_id(business_id)
            .await
            .ok()
            .flatten()
            .map(|(_, owner)| owner)
            .unwrap_or(0);
        let title = format!("{requester_name} wants access to {}", app.to_uppercase());
        let body = "Go to Team to review and approve.";
        let link = format!(
            "{}/team",
            onion_platform::config::HUB_APP_URL.trim_end_matches('/')
        );
        let _ = create_notifications(
            &self.repo.pool,
            &self.backplane,
            owner_id,
            business_id,
            &recipients,
            &title,
            body,
            "info",
            &link,
        )
        .await;
    }

    pub async fn request_access(
        &self,
        business_id: i64,
        user_id: i64,
        app: &str,
    ) -> Result<(), String> {
        self.repo
            .create_access_request(business_id, user_id, app)
            .await
    }

    pub async fn list_access_requests(
        &self,
        actor_id: i64,
        business_id: i64,
    ) -> Result<Vec<AccessRequest>, TeamError> {
        self.require_team_manager(actor_id, business_id).await?;
        self.repo
            .list_access_requests(business_id)
            .await
            .map_err(TeamError::Other)
    }

    pub async fn approve_access_request(
        &self,
        actor_id: i64,
        business_id: i64,
        request_id: i64,
        target_user_id: i64,
        app: &str,
    ) -> Result<(), TeamError> {
        if !is_tenant_app_id(app) {
            return Err(TeamError::PermissionNotFound);
        }
        self.require_team_manager(actor_id, business_id)
            .await
            .map_err(|_| TeamError::Forbidden)?;
        let existing = self
            .repo
            .get_staff_user(business_id, target_user_id)
            .await?;
        let mut apps = existing.licensed_app_ids.clone();
        if apps.iter().any(|licensed| licensed == app) {
            return self
                .repo
                .grant_access_request(business_id, actor_id, target_user_id, request_id, None)
                .await;
        }
        apps.push(app.to_string());
        let assignments: Vec<AppRoleAssignmentInput> = existing
            .permission_profile_assignments
            .iter()
            .filter(|assignment| {
                assignment.group_id.is_none() && source_is_explicit(&assignment.source)
            })
            .map(|assignment| AppRoleAssignmentInput {
                app_id: assignment.app_id.clone(),
                role_ids: assignment.role_ids.clone(),
                primary_role_id: assignment.primary_role_id,
                source: "explicit".into(),
                status: "active".into(),
                scopes: assignment.scopes.clone(),
                group_id: None,
            })
            .collect();
        let group_ids: Vec<i64> = existing.groups.iter().map(|group| group.id).collect();
        let member_type = if existing.member_type.is_empty() {
            "member".to_string()
        } else {
            existing.member_type.clone()
        };
        let access = check_member_access(&apps, &member_type, "active", &assignments, &group_ids)?;
        self.repo
            .grant_access_request(
                business_id,
                actor_id,
                target_user_id,
                request_id,
                Some(&access),
            )
            .await?;
        self.invalidate_user(target_user_id).await;
        if business_id != 0 {
            self.invalidate_business_team(business_id).await;
        }
        record_team_audit(
            &self.repo.pool,
            business_id,
            actor_id,
            "member",
            target_user_id,
            "member.access_granted",
            &format!(
                "Granted {app} access to {}",
                member_label(&existing.full_name, &existing.email)
            ),
        )
        .await;
        Ok(())
    }

    async fn open_invite(&self, token: &str) -> Result<(InviteTokenRow, String), TeamError> {
        let lookup = self
            .repo
            .lookup_invite_token(token)
            .await
            .map_err(TeamError::Other)?;
        let (invite, used) = match lookup {
            InviteTokenLookup::Valid(row) => (row, false),
            InviteTokenLookup::AlreadyUsed(row) => (row, true),
            InviteTokenLookup::Expired => return Err(TeamError::TokenExpired),
            InviteTokenLookup::NotFound => return Err(TeamError::InviteNotFound),
        };
        let business_name = self
            .repo
            .get_inviting_business_name(invite.business_id, invite.user_id)
            .await?;
        // A link sent again while the person was accepting must not work afterwards.
        if used
            || self
                .repo
                .is_active_member(invite.business_id, invite.user_id)
                .await
                .map_err(TeamError::Other)?
        {
            return Err(TeamError::TokenAlreadyUsed);
        }
        Ok((invite, business_name))
    }

    pub async fn verify_invite_token(&self, token: &str) -> Result<InviteDetails, TeamError> {
        let (invite, business_name) = self.open_invite(token).await?;
        let user = self
            .repo
            .get_user_by_id(invite.user_id)
            .await
            .map_err(TeamError::Other)?;
        let Some((email, full_name, _)) = user else {
            return Err(TeamError::InviteNotFound);
        };
        Ok(InviteDetails {
            email,
            full_name,
            business_name,
        })
    }

    pub async fn accept_invite(&self, token: &str, password: &str) -> Result<i64, TeamError> {
        validate_password_strength(password).map_err(TeamError::Other)?;
        let (invite, _) = self.open_invite(token).await?;
        let user_id = invite.user_id;
        let business_id = invite.business_id;
        let hash = hash_password(password).map_err(TeamError::Other)?;
        self.repo
            .consume_invite_token(token)
            .await
            .map_err(|error| match error {
                TeamError::Other(message) => TeamError::Other(message),
                other => other,
            })?;
        if let Err(error) = self.repo.set_password(user_id, &hash).await {
            let _ = self.repo.release_invite_token(token).await;
            return Err(TeamError::Other(error));
        }
        if let Err(error) = self
            .repo
            .upsert_provisioning_state(user_id, business_id, "invitation", "active", true, false)
            .await
        {
            let _ = self.repo.release_invite_token(token).await;
            return Err(TeamError::Other(error));
        }
        if let Err(error) = self
            .repo
            .activate_normalized_authorization(business_id, user_id)
            .await
        {
            let _ = self.repo.release_invite_token(token).await;
            return Err(TeamError::Other(error));
        }
        self.invalidate_user(user_id).await;
        record_team_audit(
            &self.repo.pool,
            business_id,
            user_id,
            "member",
            user_id,
            "member.joined",
            "Accepted their invitation",
        )
        .await;
        Ok(user_id)
    }

    async fn cleanup_created_invite(
        &self,
        created: bool,
        business_id: i64,
        user_id: i64,
        cause: TeamError,
    ) -> TeamError {
        if !created {
            return cause;
        }
        let mut errors: Vec<String> = Vec::new();
        if let Err(error) = self
            .repo
            .delete_provisioned_member(business_id, user_id)
            .await
        {
            errors.push(format!("delete HR records: {error}"));
        }
        if let Err(error) = self.repo.delete_invited_user(business_id, user_id).await {
            errors.push(format!("delete organization records: {error}"));
        }
        if errors.is_empty() {
            cause
        } else {
            TeamError::Other(format!(
                "{cause}; failed to clean up newly created user: {}",
                errors.join("; ")
            ))
        }
    }

    async fn authorize_invite(
        &self,
        actor_id: i64,
        business_id: i64,
        member_type: &str,
        input: &InviteUserInput,
    ) -> Result<(), TeamError> {
        self.require_team_manager(actor_id, business_id).await?;
        self.enforce_authorization_delegation(
            actor_id,
            business_id,
            &UpdatePermissionsInput {
                member_type: member_type.to_string(),
                licensed_app_ids: Some(input.licensed_app_ids.clone()),
                permission_profile_assignments: Some(input.permission_profile_assignments.clone()),
                group_ids: Some(input.group_ids.clone()),
                ..Default::default()
            },
            None,
        )
        .await
    }

    pub async fn invite_user(
        &self,
        actor_id: i64,
        business_id: i64,
        input: InviteUserInput,
    ) -> Result<(i64, String), TeamError> {
        self.invite_one(actor_id, business_id, input, &mut None)
            .await
    }

    /// Makes a new link for someone who has not accepted yet and returns it with
    /// their email. The access they were given stays as it is.
    pub async fn resend_invitation(
        &self,
        actor_id: i64,
        business_id: i64,
        user_id: i64,
    ) -> Result<(String, String), TeamError> {
        self.require_team_manager(actor_id, business_id).await?;
        let member = self.get_staff_user(business_id, user_id).await?;
        if !member.invitation_pending {
            return Err(TeamError::NoPendingInvitation);
        }
        let token = random_hex(32);
        let expires_at = chrono::Utc::now().naive_utc() + Duration::days(7);
        if !self
            .repo
            .replace_invite_token(user_id, business_id, &token, expires_at)
            .await
            .map_err(TeamError::Other)?
        {
            return Err(TeamError::NoPendingInvitation);
        }
        record_team_audit(
            &self.repo.pool,
            business_id,
            actor_id,
            "member",
            user_id,
            "member.invitation_resent",
            &format!(
                "Sent {} a new invitation",
                member_label(&member.full_name, &member.email)
            ),
        )
        .await;
        Ok((member.email, token))
    }

    /// `may_invite` carries the permission check between the people of one bulk
    /// invite, who all get the same access.
    async fn invite_one(
        &self,
        actor_id: i64,
        business_id: i64,
        input: InviteUserInput,
        may_invite: &mut Option<Result<(), TeamError>>,
    ) -> Result<(i64, String), TeamError> {
        if input.email.is_empty() {
            return Err(TeamError::Other("email is required".into()));
        }
        let member_type = if input.member_type.is_empty() {
            "member".to_string()
        } else {
            input.member_type.clone()
        };
        if member_type != "member" && member_type != "admin" {
            return Err(TeamError::Other("invalid member type".into()));
        }
        let provisioning_mode = if input.provisioning_mode.is_empty() {
            if input.password.is_empty() {
                "invitation".to_string()
            } else {
                "direct_credentials".to_string()
            }
        } else {
            input.provisioning_mode.clone()
        };
        if provisioning_mode != "invitation" && provisioning_mode != "direct_credentials" {
            return Err(TeamError::Other("invalid provisioning mode".into()));
        }
        let username = input.username.trim().to_lowercase();
        if provisioning_mode == "direct_credentials" {
            if input.password.is_empty() {
                return Err(TeamError::Other(
                    "password is required for direct credentials".into(),
                ));
            }
            if username.is_empty() {
                return Err(TeamError::Other(
                    "username is required for direct credentials".into(),
                ));
            }
            if username.len() < 3 || username.len() > 64 {
                return Err(TeamError::Other(
                    "username must be between 3 and 64 characters".into(),
                ));
            }
            for character in username.chars() {
                if !(character.is_ascii_lowercase()
                    || character.is_ascii_digit()
                    || matches!(character, '.' | '_' | '-'))
                {
                    return Err(TeamError::Other(
                        "username contains invalid characters".into(),
                    ));
                }
            }
        }
        if !input.password.is_empty() {
            validate_password_strength(&input.password).map_err(TeamError::Other)?;
        }
        if may_invite.is_none() {
            *may_invite = Some(
                self.authorize_invite(actor_id, business_id, &member_type, &input)
                    .await,
            );
        }
        if let Some(Err(error)) = may_invite {
            return Err(error.clone());
        }
        let normalized_email = input.email.trim().to_lowercase();
        let existing = self
            .repo
            .get_user_by_email(&normalized_email)
            .await
            .map_err(TeamError::Other)?;
        if existing
            .as_ref()
            .is_some_and(|row| !same_address(&row.1, &normalized_email))
        {
            return Err(TeamError::AddressRefused);
        }
        let existing_id = existing.as_ref().map(|row| row.0).unwrap_or(0);
        // The invite below replaces all the access a person has in this business.
        if existing_id != 0
            && self
                .repo
                .is_active_member(business_id, existing_id)
                .await
                .map_err(TeamError::Other)?
        {
            return Err(TeamError::AlreadyMember);
        }
        let mut user_id = existing_id;
        let mut created_user = false;
        if user_id == 0 {
            let password_hash = if input.password.is_empty() {
                String::new()
            } else {
                match hash_password(&input.password) {
                    Ok(hash) => hash,
                    Err(error) => return Err(TeamError::Other(error)),
                }
            };
            match self
                .repo
                .create_user(
                    &normalized_email,
                    &username,
                    &password_hash,
                    input.full_name.trim(),
                )
                .await
            {
                Ok(id) => {
                    user_id = id;
                    created_user = true;
                }
                Err(error) => return Err(TeamError::Other(error)),
            }
        }
        if user_id != 0 && existing_id != 0 && !input.password.is_empty() {
            return Err(TeamError::Other(
                "direct credentials require a new user".into(),
            ));
        }
        let (provisioned_email, provisioned_name) = if let Some(row) = &existing {
            (row.1.clone(), row.2.clone())
        } else {
            (normalized_email, input.full_name.trim().to_string())
        };
        let _ = self
            .repo
            .attach_user_to_business(user_id, business_id)
            .await;
        if let Err(error) = self
            .repo
            .upsert_normalized_authorization(
                business_id,
                actor_id,
                user_id,
                &input.licensed_app_ids,
                &member_type,
                "pending",
                &input.permission_profile_assignments,
                &input.group_ids,
            )
            .await
        {
            return Err(self
                .cleanup_created_invite(created_user, business_id, user_id, error)
                .await);
        }
        let (provisioning_state, password_change_required) =
            if provisioning_mode == "direct_credentials" {
                ("pending_activation", true)
            } else {
                ("pending_invitation", false)
            };
        if let Err(error) = self
            .repo
            .start_provisioning(
                user_id,
                business_id,
                &provisioning_mode,
                provisioning_state,
                password_change_required,
            )
            .await
        {
            return Err(self
                .cleanup_created_invite(created_user, business_id, user_id, TeamError::Other(error))
                .await);
        }
        let name_parts: Vec<&str> = provisioned_name.split_whitespace().collect();
        let first_name = name_parts.first().copied().unwrap_or("");
        let last_name = if name_parts.len() > 1 {
            name_parts[1..].join(" ")
        } else {
            String::new()
        };
        if self
            .repo
            .ensure_employee_for_user(
                business_id,
                user_id,
                first_name,
                &last_name,
                &provisioned_email,
            )
            .await
            .is_ok()
        {
            let _ = self
                .repo
                .ensure_staff_for_user(business_id, user_id, "member")
                .await;
        }
        self.invalidate_user(user_id).await;
        if business_id != 0 {
            self.invalidate_business_team(business_id).await;
        }
        let invited_description = format!(
            "Invited {} as {member_type}",
            member_label(&provisioned_name, &provisioned_email)
        );
        if provisioning_mode == "direct_credentials" {
            record_team_audit(
                &self.repo.pool,
                business_id,
                actor_id,
                "member",
                user_id,
                "member.invited",
                &invited_description,
            )
            .await;
            return Ok((user_id, String::new()));
        }
        let token = random_hex(32);
        let expires_at = chrono::Utc::now().naive_utc() + Duration::days(7);
        if let Err(error) = self
            .repo
            .create_invite_token(user_id, business_id, &token, expires_at)
            .await
        {
            return Err(self
                .cleanup_created_invite(created_user, business_id, user_id, TeamError::Other(error))
                .await);
        }
        record_team_audit(
            &self.repo.pool,
            business_id,
            actor_id,
            "member",
            user_id,
            "member.invited",
            &invited_description,
        )
        .await;
        Ok((user_id, token))
    }

    /// Invites everyone on the list who has no account yet, up to 100 at a time.
    /// Whoever is missing from the result still has to be invited one by one, which
    /// also finds out who is to blame when a batch is refused.
    async fn invite_new_people(
        &self,
        actor_id: i64,
        business_id: i64,
        input: &BulkInviteInput,
        may_invite: &mut Option<Result<(), TeamError>>,
    ) -> HashMap<String, (i64, String)> {
        let mut invited = HashMap::new();
        let mut seen = HashSet::new();
        let emails: Vec<String> = input
            .emails
            .iter()
            .map(|email| email.trim().to_lowercase())
            .filter(|email| !email.is_empty() && seen.insert(email.clone()))
            .collect();
        let member_type = match input.member_type.as_str() {
            "" | "member" => "member",
            "admin" => "admin",
            _ => return invited,
        };
        if emails.len() < 2 {
            return invited;
        }
        let allowed = self
            .authorize_invite(
                actor_id,
                business_id,
                member_type,
                &InviteUserInput {
                    licensed_app_ids: input.licensed_app_ids.clone(),
                    permission_profile_assignments: input.permission_profile_assignments.clone(),
                    group_ids: input.group_ids.clone(),
                    ..Default::default()
                },
            )
            .await;
        let refused = allowed.is_err();
        *may_invite = Some(allowed);
        if refused {
            return invited;
        }
        for emails in emails.chunks(100) {
            let Ok(known) = self.repo.known_emails(emails).await else {
                continue;
            };
            let known: HashSet<String> = known.iter().map(|email| email.to_lowercase()).collect();
            let invites: Vec<(String, String)> = emails
                .iter()
                .filter(|email| !known.contains(*email))
                .map(|email| (email.clone(), random_hex(32)))
                .collect();
            if invites.is_empty() {
                continue;
            }
            let expires_at = chrono::Utc::now().naive_utc() + Duration::days(7);
            let Ok(user_ids) = self
                .repo
                .invite_new_people(
                    business_id,
                    actor_id,
                    &invites,
                    input,
                    member_type,
                    expires_at,
                )
                .await
            else {
                continue;
            };
            self.invalidate_member_scopes(business_id, &user_ids).await;
            let audits: Vec<(i64, String)> = user_ids
                .iter()
                .zip(&invites)
                .map(|(user_id, (email, _))| {
                    let label = member_label("", email);
                    (*user_id, format!("Invited {label} as {member_type}"))
                })
                .collect();
            record_team_audits(
                &self.repo.pool,
                business_id,
                actor_id,
                "member",
                "member.invited",
                &audits,
            )
            .await;
            invited.extend(
                invites
                    .into_iter()
                    .zip(user_ids)
                    .map(|((email, token), user_id)| (email, (user_id, token))),
            );
        }
        invited
    }

    pub async fn bulk_invite(
        &self,
        actor_id: i64,
        business_id: i64,
        input: BulkInviteInput,
    ) -> Result<Vec<BulkInviteResult>, TeamError> {
        let mut results = Vec::with_capacity(input.emails.len());
        let mut may_invite = None;
        let mut invited = self
            .invite_new_people(actor_id, business_id, &input, &mut may_invite)
            .await;
        let positive_groups: Vec<i64> = {
            let mut seen = HashSet::new();
            input
                .group_ids
                .iter()
                .copied()
                .filter(|id| *id > 0 && seen.insert(*id))
                .collect()
        };
        let mut seen = HashSet::new();
        for email in &input.emails {
            let email = email.trim().to_lowercase();
            if email.is_empty() {
                continue;
            }
            if !seen.insert(email.clone()) {
                results.push(BulkInviteResult {
                    email,
                    user_id: 0,
                    token: String::new(),
                    status: "error".into(),
                    message: "this address is on the list more than once".into(),
                });
                continue;
            }
            let result = match invited.remove(&email) {
                Some(invite) => Ok(invite),
                None => {
                    self.invite_one(
                        actor_id,
                        business_id,
                        InviteUserInput {
                            email: email.clone(),
                            member_type: input.member_type.clone(),
                            licensed_app_ids: input.licensed_app_ids.clone(),
                            permission_profile_assignments: input
                                .permission_profile_assignments
                                .clone(),
                            group_ids: input.group_ids.clone(),
                            ..Default::default()
                        },
                        &mut may_invite,
                    )
                    .await
                }
            };
            match result {
                Ok((user_id, token)) => results.push(BulkInviteResult {
                    email,
                    user_id,
                    token,
                    status: "invited".into(),
                    message: "Invitation created".into(),
                }),
                Err(error @ TeamError::AlreadyMember) => results.push(BulkInviteResult {
                    email,
                    user_id: 0,
                    token: String::new(),
                    status: "existing".into(),
                    message: error.to_string(),
                }),
                Err(error) => {
                    let mut message = error.to_string();
                    if !positive_groups.is_empty() && message.to_lowercase().contains("group") {
                        message = format!("group assignment failed: {message}");
                    }
                    results.push(BulkInviteResult {
                        email,
                        user_id: 0,
                        token: String::new(),
                        status: "error".into(),
                        message,
                    });
                }
            }
        }
        Ok(results)
    }

    pub async fn update_permissions(
        &self,
        actor_id: i64,
        business_id: i64,
        input: UpdatePermissionsInput,
    ) -> Result<(), TeamError> {
        if input.user_id <= 0 || business_id <= 0 {
            return Err(TeamError::Other("business and user are required".into()));
        }
        let owner_id = self.require_team_manager(actor_id, business_id).await?;
        let existing = self.repo.get_staff_user(business_id, input.user_id).await?;
        if !existing.is_active || input.user_id == owner_id {
            return Err(TeamError::Forbidden);
        }
        let current_group_ids: Vec<i64> = existing.groups.iter().map(|group| group.id).collect();
        self.enforce_authorization_delegation(
            actor_id,
            business_id,
            &input,
            Some(&DelegationCurrent {
                member_type: existing.member_type.clone(),
                grants: grants_of_assignments(&existing.permission_profile_assignments),
                group_ids: current_group_ids.clone(),
            }),
        )
        .await?;
        let member_type = if !input.member_type.is_empty() {
            input.member_type.clone()
        } else if !existing.member_type.is_empty() {
            existing.member_type.clone()
        } else {
            "member".into()
        };
        let licensed_apps = input
            .licensed_app_ids
            .clone()
            .unwrap_or_else(|| existing.licensed_app_ids.clone());
        let mut assignments: Vec<AppRoleAssignmentInput> = existing
            .permission_profile_assignments
            .iter()
            .filter(|assignment| {
                assignment.group_id.is_none() && source_is_explicit(&assignment.source)
            })
            .map(|assignment| AppRoleAssignmentInput {
                app_id: assignment.app_id.clone(),
                role_ids: assignment.role_ids.clone(),
                primary_role_id: assignment.primary_role_id,
                source: "explicit".into(),
                status: "active".into(),
                scopes: assignment.scopes.clone(),
                group_id: None,
            })
            .collect();
        if let Some(input_assignments) = &input.permission_profile_assignments {
            assignments = input_assignments.clone();
        }
        let group_ids = input.group_ids.clone().unwrap_or(current_group_ids);
        if let Some(full_name) = &input.full_name {
            self.repo
                .update_user_profile(input.user_id, full_name)
                .await
                .map_err(TeamError::Other)?;
        }
        self.repo
            .upsert_normalized_authorization(
                business_id,
                actor_id,
                input.user_id,
                &licensed_apps,
                &member_type,
                "active",
                &assignments,
                &group_ids,
            )
            .await?;
        self.invalidate_user(input.user_id).await;
        self.invalidate_business_team(business_id).await;
        record_team_audit(
            &self.repo.pool,
            business_id,
            actor_id,
            "member",
            input.user_id,
            "member.access_updated",
            &format!(
                "Updated access for {}",
                member_label(&existing.full_name, &existing.email)
            ),
        )
        .await;
        Ok(())
    }

    pub async fn deactivate_user(
        &self,
        actor_id: i64,
        business_id: i64,
        user_id: i64,
    ) -> Result<(), TeamError> {
        if user_id == 0 {
            return Err(TeamError::Other("user id is required".into()));
        }
        let owner_id = self.require_team_manager(actor_id, business_id).await?;
        if user_id == owner_id {
            return Err(TeamError::Forbidden);
        }
        let mut label = member_label("", "");
        if let Ok(member) = self.repo.get_staff_user(business_id, user_id).await {
            label = member_label(&member.full_name, &member.email);
        }
        self.repo
            .deactivate_user(business_id, actor_id, user_id)
            .await?;
        self.invalidate_user(user_id).await;
        if business_id != 0 {
            self.invalidate_business_team(business_id).await;
        }
        record_team_audit(
            &self.repo.pool,
            business_id,
            actor_id,
            "member",
            user_id,
            "member.deactivated",
            &format!("Deactivated {label}"),
        )
        .await;
        Ok(())
    }

    pub async fn record_seat_change(&self, business_id: i64) -> Result<(), String> {
        let count = self.repo.count_active_members(business_id).await?;
        self.repo.record_seat_change(business_id, count).await?;
        self.invalidate_subscription(business_id).await;
        Ok(())
    }

    pub async fn revoke_access_for_terminated(
        &self,
        business_id: i64,
        user_id: i64,
    ) -> Result<(), TeamError> {
        if business_id <= 0 || user_id <= 0 {
            return Ok(());
        }
        let rows = self
            .repo
            .revoke_business_user_permissions(business_id, user_id)
            .await
            .map_err(TeamError::Other)?;
        if rows > 0 {
            self.invalidate_user(user_id).await;
            self.invalidate_business_team(business_id).await;
        }
        Ok(())
    }

    pub async fn run_terminated_access_reconciliation(&self) -> Result<(), TeamError> {
        let employees = self
            .repo
            .list_terminated_employees()
            .await
            .map_err(TeamError::Other)?;
        for (business_id, user_id) in employees {
            if business_id <= 0 || user_id <= 0 {
                continue;
            }
            let _ = self
                .repo
                .revoke_business_user_permissions(business_id, user_id)
                .await
                .map_err(TeamError::Other)?;
        }
        Ok(())
    }

    pub async fn create_group(
        &self,
        actor_id: i64,
        business_id: i64,
        name: &str,
        description: &str,
        color: &str,
        apps: &[String],
        assignments: &[AppRoleAssignmentInput],
    ) -> Result<i64, TeamError> {
        if name.is_empty() || business_id <= 0 {
            return Err(TeamError::Other("business and name are required".into()));
        }
        let color = if color.is_empty() { "#6366f1" } else { color };
        self.enforce_authorization_delegation(
            actor_id,
            business_id,
            &UpdatePermissionsInput {
                licensed_app_ids: Some(apps.to_vec()),
                permission_profile_assignments: Some(assignments.to_vec()),
                ..Default::default()
            },
            None,
        )
        .await?;
        let group_id = self
            .repo
            .create_group(
                actor_id,
                business_id,
                name,
                description,
                color,
                apps,
                assignments,
            )
            .await
            .map_err(TeamError::Other)?;
        record_team_audit(
            &self.repo.pool,
            business_id,
            actor_id,
            "group",
            group_id,
            "group.created",
            &format!("Created group {}", quote(name)),
        )
        .await;
        Ok(group_id)
    }

    pub async fn list_groups(&self, business_id: i64) -> Result<Vec<Group>, String> {
        self.repo.list_groups(business_id).await
    }

    pub async fn get_group(&self, business_id: i64, group_id: i64) -> Result<Group, String> {
        self.repo.get_group(business_id, group_id).await
    }

    pub async fn get_group_detail(
        &self,
        business_id: i64,
        group_id: i64,
    ) -> Result<GroupDetail, String> {
        self.repo.get_group_detail(business_id, group_id).await
    }

    pub async fn update_group(
        &self,
        actor_id: i64,
        business_id: i64,
        group_id: i64,
        name: &str,
        description: &str,
        color: &str,
        apps: &[String],
        assignments: &[AppRoleAssignmentInput],
    ) -> Result<(), TeamError> {
        if name.is_empty() || business_id <= 0 {
            return Err(TeamError::Other("business and name are required".into()));
        }
        let group = self
            .repo
            .get_group(business_id, group_id)
            .await
            .map_err(TeamError::Other)?;
        self.enforce_authorization_delegation(
            actor_id,
            business_id,
            &UpdatePermissionsInput {
                licensed_app_ids: Some(apps.to_vec()),
                permission_profile_assignments: Some(assignments.to_vec()),
                ..Default::default()
            },
            Some(&DelegationCurrent {
                grants: grants_of_group_assignments(&group.permission_profile_assignments),
                ..Default::default()
            }),
        )
        .await?;
        self.repo
            .update_group(
                actor_id,
                business_id,
                group_id,
                name,
                description,
                color,
                apps,
                assignments,
            )
            .await?;
        let member_ids = self
            .repo
            .group_member_ids(business_id, group_id)
            .await
            .unwrap_or_default();
        self.invalidate_member_scopes(business_id, &member_ids)
            .await;
        record_team_audit(
            &self.repo.pool,
            business_id,
            actor_id,
            "group",
            group_id,
            "group.updated",
            &format!("Updated group {}", quote(name)),
        )
        .await;
        Ok(())
    }

    pub async fn delete_group(
        &self,
        actor_id: i64,
        business_id: i64,
        group_id: i64,
    ) -> Result<(), TeamError> {
        let group = self.repo.get_group(business_id, group_id).await;
        if let Ok(group) = &group {
            self.enforce_group_membership_delegation(actor_id, business_id, group)
                .await?;
        }
        let member_ids = self
            .repo
            .group_member_ids(business_id, group_id)
            .await
            .unwrap_or_default();
        let description = match group {
            Ok(group) => format!("Deleted group {}", quote(&group.name)),
            Err(_) => "Deleted a group".to_string(),
        };
        self.repo.delete_group(business_id, group_id).await?;
        self.invalidate_member_scopes(business_id, &member_ids)
            .await;
        record_team_audit(
            &self.repo.pool,
            business_id,
            actor_id,
            "group",
            group_id,
            "group.deleted",
            &description,
        )
        .await;
        Ok(())
    }

    pub async fn add_group_members(
        &self,
        group_id: i64,
        business_id: i64,
        caller_id: i64,
        user_ids: &[i64],
    ) -> Result<(), TeamError> {
        if user_ids.is_empty() {
            return Err(TeamError::Other("no user IDs provided".into()));
        }
        let group = self
            .repo
            .get_group(business_id, group_id)
            .await
            .map_err(TeamError::Other)?;
        self.enforce_group_membership_delegation(caller_id, business_id, &group)
            .await?;
        self.repo
            .add_group_members(group_id, business_id, caller_id, user_ids)
            .await
            .map_err(TeamError::Other)?;
        self.invalidate_member_scopes(business_id, user_ids).await;
        let noun = if user_ids.len() == 1 {
            "member"
        } else {
            "members"
        };
        record_team_audit(
            &self.repo.pool,
            business_id,
            caller_id,
            "group",
            group_id,
            "group.members_added",
            &format!(
                "Added {} {noun} to group {}",
                user_ids.len(),
                quote(&group.name)
            ),
        )
        .await;
        Ok(())
    }

    pub async fn remove_group_member(
        &self,
        actor_id: i64,
        business_id: i64,
        group_id: i64,
        user_id: i64,
    ) -> Result<(), TeamError> {
        let group = self
            .repo
            .get_group(business_id, group_id)
            .await
            .map_err(|_| TeamError::PermissionNotFound)?;
        self.enforce_group_membership_delegation(actor_id, business_id, &group)
            .await?;
        self.repo
            .remove_group_member(business_id, group_id, user_id)
            .await
            .map_err(TeamError::Other)?;
        self.invalidate_member_scopes(business_id, &[user_id]).await;
        record_team_audit(
            &self.repo.pool,
            business_id,
            actor_id,
            "group",
            group_id,
            "group.member_removed",
            &format!("Removed a member from group {}", quote(&group.name)),
        )
        .await;
        Ok(())
    }

    pub async fn get_user_groups(
        &self,
        business_id: i64,
        user_id: i64,
    ) -> Result<Vec<GroupSummary>, String> {
        self.repo.get_user_groups(business_id, user_id).await
    }
}

fn paginate_team(page: i64, page_size: i64) -> (i64, i64) {
    let mut page = page;
    let mut page_size = page_size;
    if page < 1 {
        page = 1;
    }
    if page_size < 1 {
        page_size = 50;
    }
    if page_size > 500 {
        page_size = 500;
    }
    (page_size, (page - 1) * page_size)
}

fn quote(value: &str) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| format!("\"{value}\""))
}
