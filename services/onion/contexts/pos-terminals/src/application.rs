use onion_platform::tenant::TenantResolver;
use std::sync::Arc;

use async_trait::async_trait;

use crate::domain::{
    validate_terminal_input, validate_terminal_update_input, visible_branches, Branches, Caller,
    Terminal, TerminalError, TerminalInput, TerminalUpdateInput,
};

#[async_trait]
pub trait TerminalRepository: Send + Sync {
    /// Terminals of the business at the given locations.
    async fn list(
        &self,
        business_id: i64,
        branches: &Branches,
    ) -> Result<Vec<Terminal>, TerminalError>;
    async fn create(&self, input: &TerminalInput) -> Result<i64, TerminalError>;
    async fn update(&self, input: &TerminalUpdateInput) -> Result<(), TerminalError>;
    async fn heartbeat(&self, terminal_id: i64, business_id: i64) -> Result<(), TerminalError>;
    async fn location_exists(
        &self,
        business_id: i64,
        location_id: i64,
    ) -> Result<bool, TerminalError>;
    /// The location of a terminal of the business, if it exists.
    async fn branch_of(
        &self,
        business_id: i64,
        terminal_id: i64,
    ) -> Result<Option<i64>, TerminalError>;
    /// Team assignments of the member, `None` when they have none in the business.
    async fn team_locations(
        &self,
        business_id: i64,
        user_id: i64,
    ) -> Result<Option<Vec<i64>>, TerminalError>;
}

pub struct TerminalsService {
    repository: Arc<dyn TerminalRepository>,
    tenant: Arc<dyn TenantResolver>,
}

impl TerminalsService {
    pub fn new(repository: Arc<dyn TerminalRepository>, tenant: Arc<dyn TenantResolver>) -> Self {
        Self { repository, tenant }
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    async fn team_allows(
        &self,
        business_id: i64,
        caller: &Caller,
        branch_ids: &[i64],
    ) -> Result<bool, TerminalError> {
        if caller.every_location {
            return Ok(true);
        }
        let team = self
            .repository
            .team_locations(business_id, caller.user_id)
            .await?;
        Ok(branch_ids
            .iter()
            .all(|id| team.as_ref().is_none_or(|ids| ids.contains(id))))
    }

    /// Only terminals at locations the caller's role covers and Team assigns them to.
    pub async fn list(
        &self,
        business_id: i64,
        caller: &Caller,
    ) -> Result<Vec<Terminal>, TerminalError> {
        let team = if caller.every_location {
            None
        } else {
            self.repository
                .team_locations(business_id, caller.user_id)
                .await?
        };
        let branches = visible_branches(caller.role.clone(), caller.every_location, team);
        if branches == Branches::Only(Vec::new()) {
            return Ok(Vec::new());
        }
        self.repository.list(business_id, &branches).await
    }

    /// Checks the role, then that the location exists, then Team, as opening a drawer does.
    pub async fn create(
        &self,
        input: &TerminalInput,
        caller: &Caller,
    ) -> Result<i64, TerminalError> {
        validate_terminal_input(input).map_err(TerminalError::Validation)?;
        if !caller.role.covers(input.branch_id) {
            return Err(TerminalError::NotAllowed);
        }
        if !self
            .repository
            .location_exists(input.business_id, input.branch_id)
            .await?
        {
            return Err(TerminalError::LocationNotFound);
        }
        if !self
            .team_allows(input.business_id, caller, &[input.branch_id])
            .await?
        {
            return Err(TerminalError::NotAssigned);
        }
        self.repository.create(input).await
    }

    /// The caller must be allowed at the terminal's location and at the one it moves to.
    pub async fn update(
        &self,
        input: &TerminalUpdateInput,
        caller: &Caller,
    ) -> Result<(), TerminalError> {
        validate_terminal_update_input(input).map_err(TerminalError::Validation)?;
        let Some(current) = self
            .repository
            .branch_of(input.business_id, input.id)
            .await?
        else {
            return Err(TerminalError::TerminalNotFound);
        };
        let target = input.branch_id;
        if !caller.role.covers(current) || !caller.role.covers(target) {
            return Err(TerminalError::NotAllowed);
        }
        if !self
            .repository
            .location_exists(input.business_id, target)
            .await?
        {
            return Err(TerminalError::LocationNotFound);
        }
        if !self
            .team_allows(input.business_id, caller, &[current, target])
            .await?
        {
            return Err(TerminalError::NotAssigned);
        }
        self.repository
            .update(&TerminalUpdateInput {
                expected_branch_id: Some(current),
                ..input.clone()
            })
            .await
    }

    pub async fn heartbeat(&self, terminal_id: i64, business_id: i64) -> Result<(), TerminalError> {
        self.repository.heartbeat(terminal_id, business_id).await
    }
}
