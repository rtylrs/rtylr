use crate::{
    domain::{
        check_pin,
        history::{self, Till},
        Cashier, Failure, Operator,
    },
    infrastructure::Users,
};
use chrono::{DateTime, Utc};
use onion_platform::{
    auth::AuthUser, authorization::APP_POS, backplane::Backplane, posoperator::SignIn,
};
use onion_pos_access::application::MemberLocationsService;
use onion_pos_orders::application::resume::{person_may, Gate, REFUND, VOID};
use std::sync::Arc;
use voxie_contracts::contracts::pos::user::v1::types::{
    CreatePOSUserRequest, UpdatePOSUserRequest, VerifyPOSUserPINResponse,
};

pub struct Roster {
    pub access: Arc<MemberLocationsService>,
    pub repository: Users,
    pub backplane: Arc<Backplane>,
}
async fn hash(pin: String) -> Result<String, Failure> {
    tokio::task::spawn_blocking(move || onion_pos_manager::domain::hash_pin(&pin))
        .await
        .map_err(|_| Failure::Storage)?
        .map_err(|_| Failure::Storage)
}
/// Refunds, voids and the manager screens follow the person's Team role. The
/// roster row keeps what it was given with their first PIN, and nothing updates
/// it, so a later change in Team would never reach the till.
fn by_team_role(
    verified: &mut VerifyPOSUserPINResponse,
    employee: Option<&AuthUser>,
    location: i64,
) {
    let may = |permission| employee.is_some_and(|e| person_may(e, permission, location));
    verified.can_void = may(VOID);
    verified.can_refund = may(REFUND);
    if may("pos:employees:manage") {
        verified.role = "manager".into();
    } else if verified.role == "manager" {
        verified.role = "cashier".into();
    }
}
impl Roster {
    async fn require_manager(&self, actor: &AuthUser, key: Operator) -> Result<(), Failure> {
        if actor.effective_access.as_ref().is_some_and(|a| {
            a.is_owner
                || a.is_admin
                || a.apps.iter().any(|app| {
                    app.app_id == APP_POS
                        && app.has_access
                        && app.permissions.iter().any(|p| p == "pos:employees:manage")
                })
        }) {
            return Ok(());
        }
        if self
            .repository
            .assignment(Operator {
                user: actor.user_id,
                ..key
            })
            .await?
            == Some(true)
        {
            Ok(())
        } else {
            Err(Failure::Forbidden)
        }
    }
    pub async fn set_pin(
        &self,
        actor: &AuthUser,
        key: Operator,
        name: String,
        pin: String,
        till: Till,
    ) -> Result<(), Failure> {
        if name.trim().is_empty() || pin.trim().is_empty() {
            return Err(Failure::NotAssigned);
        }
        check_pin(&pin)?;
        self.repository
            .assignment(key)
            .await?
            .ok_or(Failure::NotAssigned)?;
        if actor.user_id != key.user {
            self.require_manager(actor, key).await?
        }
        self.repository
            .write_pin(key, Some((name, hash(pin).await?)), till)
            .await?;
        self.changed(key.business).await;
        Ok(())
    }
    /// The reset and its History line are one: nobody loses a PIN without a trace.
    pub async fn reset_pin(
        &self,
        actor: &AuthUser,
        key: Operator,
        till: Till,
    ) -> Result<(), Failure> {
        self.require_manager(actor, key).await?;
        self.known_register(key, till).await?;
        self.repository.write_pin(key, None, till).await?;
        self.changed(key.business).await;
        Ok(())
    }
    /// Whether the account running the till may sign staff in at this location.
    pub async fn till_may_sign_in(&self, till: &AuthUser, key: Operator) -> Result<bool, Failure> {
        if !till.has_app_permission(APP_POS, "pos:orders:view")
            || !onion_pos_orders::application::resume::device_at(till, key.location)
        {
            return Ok(false);
        }
        if till.runs_every_pos_location() {
            return Ok(true);
        }
        self.access
            .may_run_till_at(key.business, till.user_id, key.location)
            .await
            .map_err(|_| Failure::Storage)
    }
    /// The register the till names must be one of this business at this location.
    pub async fn known_register(&self, key: Operator, till: Till) -> Result<(), Failure> {
        match till.terminal {
            Some(id) if !self.repository.terminal_at(key, id).await? => Err(Failure::Terminal),
            _ => Ok(()),
        }
    }
    /// A refused PIN is recorded after its count is saved, on its own: a failing
    /// History neither answers for the PIN nor loses the count behind the lockout.
    pub async fn verify_pin(
        &self,
        key: Operator,
        pin: String,
        till: Till,
        gate: &Gate,
    ) -> Result<VerifyPOSUserPINResponse, Failure> {
        let result = self.check_sign_in(key, pin, gate).await;
        let line = match &result {
            Err(Failure::WrongPin) => history::wrong_pin(key, till),
            Err(Failure::Locked(lockout)) => history::locked(key, till, *lockout),
            _ => return result,
        };
        self.repository.refused(key, line).await;
        result
    }
    /// Recorded once the token exists; a failing History never keeps staff out.
    pub async fn signed_in(&self, business: i64, account: i64, sign_in: SignIn) {
        self.repository
            .record(&history::signed_in(business, account, sign_in))
            .await
    }
    /// The till has already signed the person out and sends this in the
    /// background, so an error only makes it send the same sign-out again.
    pub async fn sign_out(
        &self,
        business: i64,
        account: i64,
        sign_in: SignIn,
        at: Option<DateTime<Utc>>,
    ) -> Result<(), Failure> {
        let line = history::signed_out(business, account, sign_in, at, Utc::now());
        Ok(self.repository.record_or_fail(&line).await?)
    }
    async fn check_sign_in(
        &self,
        key: Operator,
        pin: String,
        gate: &Gate,
    ) -> Result<VerifyPOSUserPINResponse, Failure> {
        let pin = pin.trim().to_owned();
        if pin.is_empty() {
            compare(pin, None).await?;
            return Err(Failure::Credentials);
        }
        let (mut verified, here) = self.repository.verify(key, pin).await?;
        let employee = gate.employee(key.business, key.user).await;
        if !here {
            if !employee
                .as_ref()
                .is_some_and(|e| e.runs_every_pos_location())
            {
                return Err(Failure::NotAssignedHere);
            }
            self.repository.clear_attempts(key).await;
        }
        by_team_role(&mut verified, employee.as_ref(), key.location);
        Ok(verified)
    }
    pub async fn management(&self, user: &AuthUser) -> Option<i64> {
        if !user.has_app_permission(APP_POS, "pos:employees:manage")
            || !user.has_any_app_scope(APP_POS)
        {
            return None;
        }
        self.access
            .resolve_business_id(user.business_id, user.user_id)
            .await
            .ok()
            .filter(|b| *b > 0)
    }
    async fn changed(&self, b: i64) {
        self.backplane
            .invalidate(&[format!("cache:pos_users:{b}:*")])
            .await;
    }
    pub async fn create(
        &self,
        b: i64,
        actor: i64,
        input: CreatePOSUserRequest,
    ) -> Result<i64, Failure> {
        if input.name.trim().is_empty() || input.pin.is_empty() {
            return Err(Failure::Invalid);
        }
        check_pin(&input.pin)?;
        let user = input.user_id.filter(|n| *n > 0).ok_or(Failure::Invalid)?;
        let location = input
            .location_id
            .filter(|n| *n > 0)
            .ok_or(Failure::Invalid)?;
        if !self
            .access
            .user_belongs_to_business(b, user)
            .await
            .map_err(|_| Failure::Storage)?
        {
            return Err(Failure::User);
        }
        if !self
            .access
            .location_belongs_to_business(b, location)
            .await
            .map_err(|_| Failure::Storage)?
        {
            return Err(Failure::Location);
        }
        let cashier = Cashier {
            user,
            location,
            name: input.name,
            hourly_rate: input.hourly_rate,
        };
        let id = self
            .repository
            .create(b, actor, cashier, hash(input.pin).await?)
            .await
            .map_err(|_| Failure::Storage)?;
        self.changed(b).await;
        Ok(id)
    }
    pub async fn update(
        &self,
        b: i64,
        account: i64,
        input: UpdatePOSUserRequest,
    ) -> Result<(), Failure> {
        let id = input.id.ok_or(Failure::Invalid)?;
        let pin = if input.pin.is_empty() {
            None
        } else {
            check_pin(&input.pin)?;
            Some(hash(input.pin).await?)
        };
        self.repository
            .update(
                b,
                account,
                id,
                &input.name,
                input.is_active,
                input.hourly_rate,
                pin.as_deref(),
            )
            .await
            .map_err(|_| Failure::Storage)?;
        self.changed(b).await;
        Ok(())
    }
    pub async fn deactivate(&self, b: i64, id: i64) -> Result<(), Failure> {
        self.repository
            .deactivate(b, id)
            .await
            .map_err(|_| Failure::Storage)?;
        self.changed(b).await;
        Ok(())
    }
}
pub(crate) async fn compare(pin: String, hash: Option<String>) -> Result<bool, Failure> {
    tokio::task::spawn_blocking(move || {
        use onion_pos_manager::domain::{check_dummy_hash, check_pin_hash};
        match hash.filter(|s| !s.is_empty()) {
            Some(value) => check_pin_hash(&pin, &value) && pin.len() <= 72,
            None => {
                check_dummy_hash(&pin);
                false
            }
        }
    })
    .await
    .map_err(|_| Failure::Storage)
}
#[cfg(test)]
pub(crate) mod location_tests;
