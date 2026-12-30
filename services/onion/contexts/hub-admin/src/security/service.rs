use std::sync::Arc;

use chrono::{Duration, Utc};
use onion_platform::backplane::Backplane;
use onion_platform::tenant::TenantResolver;

use crate::security::domain::{LoginEntry, SecurityError, SecuritySettings, SignedInDevice};
use crate::security::repo::SecurityRepository;
use crate::security_crypto::{
    base32_encode_no_padding, check_password_hash, hash_password, match_totp, mfa_attempt_check,
    mfa_attempt_record_failure, mfa_attempt_reset, open_mfa_secret, otpauth_uri, random_bytes,
    random_recovery_code, seal_mfa_secret,
};

const DEFAULT_LOGIN_HISTORY_PAGE_SIZE: i64 = 20;
const MAX_LOGIN_HISTORY_PAGE_SIZE: i64 = 100;
const STEP_UP_WINDOW_MINUTES: i64 = 5;

#[derive(Clone)]
pub struct SecurityService {
    pub repo: SecurityRepository,
    pub backplane: Arc<Backplane>,
    pub tenant: Arc<dyn TenantResolver>,
}

pub fn normalize_login_history_pagination(page: i64, page_size: i64) -> (i64, i64) {
    let page = if page < 1 { 1 } else { page };
    let page_size = if page_size < 1 {
        DEFAULT_LOGIN_HISTORY_PAGE_SIZE
    } else if page_size > MAX_LOGIN_HISTORY_PAGE_SIZE {
        MAX_LOGIN_HISTORY_PAGE_SIZE
    } else {
        page_size
    };
    (page, page_size)
}

impl SecurityService {
    pub fn new(
        repo: SecurityRepository,
        backplane: Arc<Backplane>,
        tenant: Arc<dyn TenantResolver>,
    ) -> Self {
        Self {
            repo,
            backplane,
            tenant,
        }
    }

    async fn invalidate_user(&self, user_id: i64) {
        self.backplane
            .invalidate(&[format!("cache:user:{user_id}:*")])
            .await;
    }

    pub async fn get_settings(&self, user_id: i64) -> Result<SecuritySettings, SecurityError> {
        self.repo.get_security_settings(user_id).await
    }

    async fn require_step_up(&self, user_id: i64) -> Result<(), SecurityError> {
        let state = self
            .repo
            .get_mfa_factor_state(user_id)
            .await
            .map_err(|_| SecurityError::StepUpUnavailable)?;
        if !state.factor_enrolled {
            return Ok(());
        }
        let Some(last_verified_at) = state.last_verified_at else {
            return Err(SecurityError::StepUpRequired);
        };
        let age = Utc::now()
            .naive_utc()
            .signed_duration_since(last_verified_at);
        if age < Duration::zero() || age > Duration::minutes(STEP_UP_WINDOW_MINUTES) {
            return Err(SecurityError::StepUpRequired);
        }
        Ok(())
    }

    pub async fn set_two_factor(&self, user_id: i64, enabled: bool) -> Result<(), SecurityError> {
        self.require_step_up(user_id).await?;
        self.repo.set_two_factor(user_id, enabled).await?;
        self.invalidate_user(user_id).await;
        Ok(())
    }

    pub async fn get_organization_mfa_enforced(
        &self,
        business_id: i64,
    ) -> Result<bool, SecurityError> {
        self.repo.get_organization_mfa_enforced(business_id).await
    }

    pub async fn set_organization_mfa_enforced(
        &self,
        business_id: i64,
        enforced: bool,
    ) -> Result<(), SecurityError> {
        self.repo
            .set_organization_mfa_enforced(business_id, enforced)
            .await?;
        self.backplane
            .invalidate(&[format!("cache:user:*:business:{business_id}:*")])
            .await;
        Ok(())
    }

    pub async fn get_login_history(
        &self,
        user_id: i64,
        page: i64,
        page_size: i64,
    ) -> Result<(Vec<LoginEntry>, i64, bool, i64, i64), SecurityError> {
        let (page, page_size) = normalize_login_history_pagination(page, page_size);
        let offset = (page - 1) * page_size;
        let (mut entries, total) = self
            .repo
            .get_login_history(user_id, page_size + 1, offset)
            .await?;
        let has_more = entries.len() as i64 > page_size;
        if has_more {
            entries.truncate(page_size as usize);
        }
        Ok((entries, total, has_more, page, page_size))
    }

    pub async fn signed_in_devices(
        &self,
        user_id: i64,
        session_id: i64,
    ) -> Result<Vec<SignedInDevice>, SecurityError> {
        self.repo.signed_in_devices(user_id, session_id).await
    }

    pub async fn invalidate_all_sessions(&self, user_id: i64) -> Result<(), SecurityError> {
        self.require_step_up(user_id).await?;
        self.repo.invalidate_all_sessions(user_id).await?;
        self.invalidate_user(user_id).await;
        Ok(())
    }

    pub async fn begin_mfa_enrollment(
        &self,
        user_id: i64,
    ) -> Result<(String, String), SecurityError> {
        self.require_step_up(user_id).await?;
        let secret = base32_encode_no_padding(&random_bytes(20));
        let encrypted = seal_mfa_secret(&secret).map_err(SecurityError::Other)?;
        self.repo.begin_mfa_enrollment(user_id, &encrypted).await?;
        let uri = otpauth_uri(user_id, &secret);
        Ok((secret, uri))
    }

    pub async fn complete_mfa_enrollment(
        &self,
        user_id: i64,
        code: &str,
    ) -> Result<Vec<String>, SecurityError> {
        self.require_step_up(user_id).await?;
        let stored = match self.repo.get_mfa_secret(user_id, false).await {
            Ok(Some(bytes)) => bytes,
            _ => return Err(SecurityError::MFAEnrollmentMissing),
        };
        let stored = String::from_utf8_lossy(&stored).into_owned();
        let secret = open_mfa_secret(&stored).map_err(|_| SecurityError::MFAInvalidCode)?;
        let now = Utc::now().timestamp().max(0) as u64;
        let counter = match_totp(&secret, code, now).ok_or(SecurityError::MFAInvalidCode)?;
        let mut recovery_codes = Vec::with_capacity(8);
        let mut recovery_hashes = Vec::with_capacity(8);
        for _ in 0..8 {
            let recovery_code = random_recovery_code();
            let hash = hash_password(&recovery_code).map_err(SecurityError::Other)?;
            recovery_codes.push(recovery_code);
            recovery_hashes.push(hash);
        }
        self.repo
            .complete_mfa_enrollment(user_id, &recovery_hashes)
            .await?;
        self.repo.consume_totp_counter(user_id, counter).await?;
        self.invalidate_user(user_id).await;
        Ok(recovery_codes)
    }

    async fn verify_mfa_once(&self, user_id: i64, code: &str) -> Result<(), SecurityError> {
        let stored = match self.repo.get_mfa_secret(user_id, true).await {
            Ok(Some(bytes)) => bytes,
            _ => return Err(SecurityError::MFAInvalidCode),
        };
        let stored = String::from_utf8_lossy(&stored).into_owned();
        let secret = open_mfa_secret(&stored).map_err(|_| SecurityError::MFAInvalidCode)?;
        let now = Utc::now().timestamp().max(0) as u64;
        let counter = match_totp(&secret, code, now).ok_or(SecurityError::MFAInvalidCode)?;
        let fresh = self.repo.consume_totp_counter(user_id, counter).await?;
        if !fresh {
            return Err(SecurityError::MFAInvalidCode);
        }
        self.repo.mark_mfa_verified(user_id).await?;
        Ok(())
    }

    pub async fn verify_mfa(&self, user_id: i64, code: &str) -> Result<(), SecurityError> {
        let now = Utc::now();
        if mfa_attempt_check(user_id, now).is_err() {
            return Err(SecurityError::MFAAttemptsExceeded);
        }
        match self.verify_mfa_once(user_id, code).await {
            Ok(()) => {
                mfa_attempt_reset(user_id);
                self.invalidate_user(user_id).await;
                Ok(())
            }
            Err(error_value) => {
                if matches!(error_value, SecurityError::MFAInvalidCode) {
                    mfa_attempt_record_failure(user_id, Utc::now());
                }
                Err(error_value)
            }
        }
    }

    async fn consume_recovery_code(&self, user_id: i64, code: &str) -> Result<(), SecurityError> {
        let normalized = code.trim().to_uppercase();
        if normalized.is_empty() {
            return Err(SecurityError::MFAInvalidCode);
        }
        let rows = self.repo.list_recovery_codes(user_id).await?;
        for row in rows {
            if check_password_hash(&normalized, &row.hash) {
                return self.repo.consume_recovery_code(user_id, row.id).await;
            }
        }
        Err(SecurityError::MFAInvalidCode)
    }

    pub async fn use_mfa_recovery_code(
        &self,
        user_id: i64,
        code: &str,
    ) -> Result<(), SecurityError> {
        let now = Utc::now();
        if mfa_attempt_check(user_id, now).is_err() {
            return Err(SecurityError::MFAAttemptsExceeded);
        }
        match self.consume_recovery_code(user_id, code).await {
            Ok(()) => {
                mfa_attempt_reset(user_id);
                self.invalidate_user(user_id).await;
                Ok(())
            }
            Err(error_value) => {
                if matches!(error_value, SecurityError::MFAInvalidCode) {
                    mfa_attempt_record_failure(user_id, Utc::now());
                }
                Err(error_value)
            }
        }
    }
}
