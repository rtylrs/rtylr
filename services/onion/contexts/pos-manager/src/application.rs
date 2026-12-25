use onion_platform::pos_history::{new_key, Line, Who};
use onion_platform::posoperator::SignIn;
use onion_platform::tenant::TenantResolver;
use serde_json::json;
use std::sync::Arc;

use async_trait::async_trait;
use chrono::{DateTime, Utc};

use crate::domain::{
    check_dummy_hash, check_pin_hash, hash_pin, validate_pin, ManagerError, ManagerPinCandidate,
    Override, SetPinInput, VerifyResult, MAX_MANAGER_PIN_CANDIDATES,
};

#[async_trait]
pub trait ManagerPinRepository: Send + Sync {
    async fn list_manager_pin_hashes(
        &self,
        business_id: i64,
    ) -> Result<Vec<ManagerPinCandidate>, String>;
    async fn set_manager_pin(
        &self,
        input: &SetPinInput,
        pin_hash: &str,
    ) -> Result<(), ManagerError>;
    /// Whether the business is or was theirs to work in.
    async fn belongs(&self, business_id: i64, user_id: i64) -> Result<bool, String>;
    /// Writes a History line without ever failing the request.
    async fn record(&self, line: &Line);
}

#[async_trait]
pub trait PinAttemptStore: Send + Sync {
    async fn pin_retry_at(&self, business_id: i64) -> Result<Option<DateTime<Utc>>, String>;
    async fn record_pin_failure(&self, business_id: i64) -> Result<Option<DateTime<Utc>>, String>;
    async fn reset_pin_failures(&self, business_id: i64) -> Result<(), String>;
}

#[async_trait]
pub trait OwnerCredentialVerifier: Send + Sync {
    async fn verify_account_password(&self, user_id: i64, password: &str) -> Result<bool, String>;
}

pub struct ManagerService {
    repository: Arc<dyn ManagerPinRepository>,
    attempts: Arc<dyn PinAttemptStore>,
    credentials: Arc<dyn OwnerCredentialVerifier>,
    tenant: Arc<dyn TenantResolver>,
}

impl ManagerService {
    pub fn new(
        repository: Arc<dyn ManagerPinRepository>,
        attempts: Arc<dyn PinAttemptStore>,
        credentials: Arc<dyn OwnerCredentialVerifier>,
        tenant: Arc<dyn TenantResolver>,
    ) -> Self {
        Self {
            repository,
            attempts,
            credentials,
            tenant,
        }
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    async fn record_pin_failure(&self, business_id: i64) {
        if let Err(error) = self.attempts.record_pin_failure(business_id).await {
            eprintln!(
                "failed to record manager pin verification failure for business {business_id}: {error}"
            );
        }
    }

    async fn reset_pin_failures(&self, business_id: i64) {
        if let Err(error) = self.attempts.reset_pin_failures(business_id).await {
            eprintln!(
                "failed to clear manager pin attempt counter for business {business_id}: {error}"
            );
        }
    }

    pub async fn verify_pin(
        &self,
        business_id: i64,
        pin: &str,
    ) -> Result<VerifyResult, ManagerError> {
        let pin = pin.trim();
        if business_id <= 0 || pin.is_empty() {
            check_dummy_hash(pin);
            return Err(ManagerError::InvalidPin);
        }

        let retry_at = match self.attempts.pin_retry_at(business_id).await {
            Ok(retry_at) => retry_at,
            Err(error) => {
                eprintln!(
                    "manager pin attempt counter unavailable; denying verification for business {business_id}: {error}"
                );
                check_dummy_hash(pin);
                return Err(ManagerError::InvalidPin);
            }
        };
        if let Some(retry_at) = retry_at {
            if Utc::now() < retry_at {
                check_dummy_hash(pin);
                return Err(ManagerError::Locked(retry_at));
            }
        }

        let candidates = match self.repository.list_manager_pin_hashes(business_id).await {
            Ok(candidates) => candidates,
            Err(error) => return Err(ManagerError::Other(error)),
        };
        if candidates.is_empty() {
            self.record_pin_failure(business_id).await;
            check_dummy_hash(pin);
            return Err(ManagerError::InvalidPin);
        }
        if candidates.len() > MAX_MANAGER_PIN_CANDIDATES {
            eprintln!(
                "manager PIN candidate count exceeds verification budget for business {business_id}; candidates={} max={MAX_MANAGER_PIN_CANDIDATES}",
                candidates.len()
            );
            check_dummy_hash(pin);
            return Err(ManagerError::InvalidPin);
        }

        for (index, candidate) in candidates.iter().enumerate() {
            if check_pin_hash(pin, &candidate.pin_hash) {
                for _ in (index + 1)..candidates.len() {
                    check_dummy_hash(pin);
                }
                self.reset_pin_failures(business_id).await;
                return Ok(VerifyResult {
                    valid: true,
                    staff_id: candidate.staff_id,
                    owner_id: candidate.owner_id,
                    business_id,
                    name: String::new(),
                });
            }
        }

        self.record_pin_failure(business_id).await;
        Err(ManagerError::WrongPin)
    }

    /// Records whether a manager PIN was accepted, and whose it was. Nothing in
    /// the request says what it was asked for, so the line does not either. A
    /// wait gets one line, however many times a PIN is tried during it.
    pub async fn record_override(
        &self,
        business: i64,
        asked: (Who, Option<SignIn>),
        outcome: Override,
    ) {
        let (who, sign_in) = asked;
        let mut line = Line {
            business,
            location: sign_in.map_or(0, |s| s.location),
            terminal: sign_in.and_then(|s| s.terminal),
            who,
            action: "people.override_refused",
            entity_type: "manager_pin",
            state: json!({}),
            ..Default::default()
        };
        if let Override::Allowed(manager) = outcome {
            line.action = "people.override_allowed";
            line.entity = Some(manager);
            line.state = json!({"asked_by": who.employee});
            // The owner can give a PIN to any id, and History shows the name of
            // the person a line is about: never a stranger's.
            if matches!(self.repository.belongs(business, manager).await, Ok(true)) {
                line.who = Who {
                    employee: manager,
                    roster: None,
                    recorder: who.recorder,
                };
            }
        }
        line.key = match outcome {
            Override::Locked(until) => format!("{}:locked:{}", line.action, until.timestamp()),
            _ => new_key(line.action),
        };
        self.repository.record(&line).await;
    }

    pub async fn set_pin(&self, mut input: SetPinInput) -> Result<(), ManagerError> {
        if input.business_id <= 0 || input.staff_id <= 0 || input.owner_id <= 0 {
            return Err(ManagerError::InvalidSetPin);
        }
        let pin = input.pin.trim().to_string();
        if pin.is_empty() || input.current_password.trim().is_empty() {
            return Err(ManagerError::InvalidSetPin);
        }
        validate_pin(&pin)?;

        let retry_at = match self.attempts.pin_retry_at(input.business_id).await {
            Ok(retry_at) => retry_at,
            Err(error) => {
                eprintln!(
                    "manager pin attempt counter unavailable; denying PIN change for business {}: {error}",
                    input.business_id
                );
                check_dummy_hash(&input.current_password);
                return Err(ManagerError::SetPinNotAuthorized);
            }
        };
        if let Some(retry_at) = retry_at {
            if Utc::now() < retry_at {
                check_dummy_hash(&input.current_password);
                return Err(ManagerError::SetPinNotAuthorized);
            }
        }

        let valid = match self
            .credentials
            .verify_account_password(input.owner_id, &input.current_password)
            .await
        {
            Ok(valid) => valid,
            Err(error) => {
                eprintln!(
                    "failed to verify owner credential for manager PIN change for business {}: {error}",
                    input.business_id
                );
                return Err(ManagerError::SetPinStoreUnavailable);
            }
        };
        if !valid {
            self.record_pin_failure(input.business_id).await;
            return Err(ManagerError::SetPinNotAuthorized);
        }

        let pin_hash = match hash_pin(&pin) {
            Ok(pin_hash) => pin_hash,
            Err(error) => {
                eprintln!("failed to hash manager PIN: {error}");
                return Err(error);
            }
        };
        input.pin.clear();

        if let Err(error) = self.repository.set_manager_pin(&input, &pin_hash).await {
            eprintln!(
                "failed to store manager PIN for business {} staff {}: {error}",
                input.business_id, input.staff_id
            );
            return Err(error);
        }
        self.reset_pin_failures(input.business_id).await;
        Ok(())
    }
}
