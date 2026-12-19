use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use async_trait::async_trait;
use jsonwebtoken::{encode, Algorithm, EncodingKey, Header};
use onion_identity::application::IdentityService;
use onion_platform::authorization::ProvisioningState;
use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::domain::{
    decode_avatar, encode_avatar, readable_avatar, validate_full_name, validate_password, Avatar,
    OnboardError, Profile, SwitchBusinessError, UserError, UserRecord,
};

#[async_trait]
pub trait UserRepository: Send + Sync {
    async fn get_user(&self, user_id: i64) -> Result<Option<UserRecord>, String>;
    async fn get_user_business_id(&self, user_id: i64) -> Result<i64, String>;
    async fn get_business_name(&self, business_id: i64) -> Result<Option<(String, i64)>, String>;
    async fn get_business_apps(&self, business_id: i64) -> Result<Vec<String>, String>;
    async fn get_subscription_info(&self, business_id: i64) -> Result<(String, String), String>;
    async fn is_onboarded(&self, user_id: i64) -> bool;
    async fn update_profile(&self, user_id: i64, full_name: &str) -> Result<(), String>;
    async fn update_password(&self, user_id: i64, password_hash: &str) -> Result<(), String>;
    async fn mark_password_changed(&self, user_id: i64) -> Result<(), String>;
    async fn get_avatar_raw(&self, user_id: i64) -> Result<Option<String>, String>;
    async fn set_avatar_raw(&self, user_id: i64, stored: Option<String>) -> Result<(), String>;
    async fn list_business_avatar_rows(
        &self,
        business_id: i64,
    ) -> Result<Vec<(i64, String)>, String>;
    async fn check_business_access(&self, user_id: i64, business_id: i64) -> Result<bool, String>;
    async fn update_session_active_business(
        &self,
        session_id: i64,
        user_id: i64,
        business_id: i64,
    ) -> Result<bool, String>;
    async fn update_session_active_business_by_token_hash(
        &self,
        token_hash: &str,
        user_id: i64,
        business_id: i64,
    ) -> Result<i64, String>;
    async fn business_name_exists(&self, name: &str) -> Result<bool, String>;
    async fn create_business(&self, name: &str, owner_id: i64) -> Result<i64, String>;
    async fn set_user_business_id(&self, user_id: i64, business_id: i64) -> Result<(), String>;
}

mod serde_skip {
    pub fn zero_i64(value: &i64) -> bool {
        *value == 0
    }
    pub fn empty_string(value: &String) -> bool {
        value.is_empty()
    }
    pub fn false_bool(value: &bool) -> bool {
        !*value
    }
}

#[derive(Serialize)]
struct AccessTokenClaims {
    iss: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    exp: Option<u64>,
    user_id: i64,
    #[serde(skip_serializing_if = "serde_skip::zero_i64")]
    business_id: i64,
    #[serde(skip_serializing_if = "serde_skip::zero_i64")]
    session_id: i64,
    #[serde(skip_serializing_if = "serde_skip::false_bool")]
    is_console_admin: bool,
    #[serde(skip_serializing_if = "serde_skip::empty_string")]
    platform: String,
    #[serde(skip_serializing_if = "serde_skip::zero_i64")]
    platform_user_id: i64,
    #[serde(skip_serializing_if = "serde_skip::zero_i64")]
    plan_id: i64,
    #[serde(skip_serializing_if = "serde_skip::zero_i64")]
    token_epoch: i64,
}

struct ClaimsInput<'a> {
    user_id: i64,
    business_id: i64,
    session_id: i64,
    platform: &'a str,
    platform_user_id: i64,
    plan_id: i64,
}

pub struct UserService {
    repository: Arc<dyn UserRepository>,
    identity: Arc<IdentityService>,
    jwt_secret: String,
    jwt_duration: Duration,
    avatar_photo_base: String,
}

impl UserService {
    pub fn new(
        repository: Arc<dyn UserRepository>,
        identity: Arc<IdentityService>,
        jwt_secret: String,
        jwt_duration: Duration,
        avatar_photo_base: String,
    ) -> Self {
        Self {
            repository,
            identity,
            jwt_secret,
            jwt_duration: if jwt_duration.is_zero() {
                onion_platform::config::DEFAULT_JWT_DURATION
            } else {
                jwt_duration
            },
            avatar_photo_base,
        }
    }

    fn sign(&self, input: ClaimsInput<'_>, user: Option<&UserRecord>) -> Result<String, String> {
        let exp = if self.jwt_duration.is_zero() {
            None
        } else {
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_err(|error| error.to_string())?
                .as_secs();
            Some(now.saturating_add(self.jwt_duration.as_secs()))
        };
        let claims = AccessTokenClaims {
            iss: "onion-platform".to_string(),
            exp,
            user_id: input.user_id,
            business_id: input.business_id,
            session_id: input.session_id,
            is_console_admin: user.is_some_and(|user| user.is_console_admin),
            platform: input.platform.to_string(),
            platform_user_id: input.platform_user_id,
            plan_id: input.plan_id,
            token_epoch: user.map(|user| user.token_epoch).unwrap_or(0),
        };
        encode(
            &Header::new(Algorithm::HS256),
            &claims,
            &EncodingKey::from_secret(self.jwt_secret.as_bytes()),
        )
        .map_err(|error| error.to_string())
    }

    pub async fn get_profile(&self, user_id: i64, business_id: i64) -> Result<Profile, UserError> {
        let resolved_business_id = if business_id > 0 {
            business_id
        } else {
            self.repository
                .get_user_business_id(user_id)
                .await
                .map_err(UserError::Other)?
        };
        let user = self
            .repository
            .get_user(user_id)
            .await
            .map_err(UserError::Other)?
            .ok_or(UserError::UserNotFound)?;
        let (business_name, _) = self
            .repository
            .get_business_name(resolved_business_id)
            .await
            .map_err(UserError::Other)?
            .ok_or_else(|| UserError::Other("business not found".to_string()))?;
        let _ = self
            .repository
            .get_business_apps(resolved_business_id)
            .await
            .map_err(UserError::Other)?;
        let _ = self
            .repository
            .get_subscription_info(resolved_business_id)
            .await
            .map_err(UserError::Other)?;
        let effective_access = self
            .identity
            .effective_access(resolved_business_id, user_id)
            .await
            .map_err(UserError::Other)?;
        let provisioning_status = self
            .identity
            .provisioning_status(resolved_business_id, user_id)
            .await
            .map_err(UserError::Other)?;
        let Some(provisioning_status_value) = provisioning_status.clone() else {
            return Err(UserError::Other(
                "provisioning status not found".to_string(),
            ));
        };
        if provisioning_status_value.state != ProvisioningState::Active {
            return Err(UserError::Other("provisioning is not active".to_string()));
        }
        let onboarded = self.repository.is_onboarded(user_id).await;
        let avatar = self.get_avatar(user_id).await;
        Ok(Profile {
            id: user.id,
            email: user.email,
            full_name: user.full_name,
            business_id: resolved_business_id,
            business_name,
            is_console_admin: user.is_console_admin,
            onboarded,
            effective_access: Some(effective_access),
            provisioning_status,
            avatar,
        })
    }

    pub async fn get_avatar(&self, user_id: i64) -> Option<Avatar> {
        let stored = self
            .repository
            .get_avatar_raw(user_id)
            .await
            .ok()
            .flatten()?;
        readable_avatar(decode_avatar(&stored), &self.avatar_photo_base)
    }

    pub async fn update_profile(&self, user_id: i64, name: &str) -> Result<UserRecord, UserError> {
        if !validate_full_name(name) {
            return Err(UserError::Other("invalid full name".to_string()));
        }
        let normalized = name.trim();
        self.repository
            .update_profile(user_id, normalized)
            .await
            .map_err(UserError::Other)?;
        self.repository
            .get_user(user_id)
            .await
            .map_err(UserError::Other)?
            .ok_or_else(|| UserError::Other("user not found".to_string()))
    }

    pub async fn change_password(
        &self,
        user_id: i64,
        current_password: &str,
        new_password: &str,
    ) -> Result<(), UserError> {
        let user = self
            .repository
            .get_user(user_id)
            .await
            .map_err(UserError::Other)?
            .ok_or_else(|| UserError::Other("user not found".to_string()))?;
        if !bcrypt::verify(current_password, &user.password_hash).unwrap_or(false) {
            return Err(UserError::InvalidCredentials);
        }
        if !validate_password(new_password) {
            return Err(UserError::Other("invalid password".to_string()));
        }
        let hash = hash_password(new_password).map_err(UserError::Other)?;
        self.repository
            .update_password(user_id, &hash)
            .await
            .map_err(UserError::Other)
    }

    pub async fn mark_password_changed(&self, user_id: i64) -> Result<(), String> {
        self.repository.mark_password_changed(user_id).await
    }

    pub async fn update_avatar(
        &self,
        user_id: i64,
        avatar: Option<Avatar>,
    ) -> Result<(), UserError> {
        let Some(avatar) = avatar else {
            return self
                .repository
                .set_avatar_raw(user_id, None)
                .await
                .map_err(UserError::Other);
        };
        if !avatar.validate(&self.avatar_photo_base) {
            return Err(UserError::AvatarInvalid);
        }
        let normalized = avatar.normalized();
        let stored = encode_avatar(&normalized).map_err(UserError::Other)?;
        self.repository
            .set_avatar_raw(user_id, Some(stored))
            .await
            .map_err(UserError::Other)
    }

    pub async fn list_business_avatars(
        &self,
        business_id: i64,
    ) -> Result<Vec<(i64, Avatar)>, UserError> {
        let rows = self
            .repository
            .list_business_avatar_rows(business_id)
            .await
            .map_err(UserError::Other)?;
        let mut out = Vec::new();
        for (user_id, stored) in rows {
            if let Some(avatar) = readable_avatar(decode_avatar(&stored), &self.avatar_photo_base) {
                out.push((user_id, avatar));
            }
        }
        out.sort_by_key(|(user_id, _)| *user_id);
        Ok(out)
    }

    pub async fn switch_business(
        &self,
        user_id: i64,
        business_id: i64,
        session_id: i64,
        refresh_token: &str,
        platform: &str,
        platform_user_id: i64,
        plan_id: i64,
    ) -> Result<String, SwitchBusinessError> {
        let has_access = self
            .repository
            .check_business_access(user_id, business_id)
            .await
            .map_err(SwitchBusinessError::Other)?;
        if !has_access {
            return Err(SwitchBusinessError::AccessDenied);
        }
        let mut resolved_session_id = session_id;
        if session_id > 0 {
            let found = self
                .repository
                .update_session_active_business(session_id, user_id, business_id)
                .await
                .map_err(SwitchBusinessError::Other)?;
            if !found {
                return Err(SwitchBusinessError::InvalidCredentials);
            }
        } else {
            let trimmed = refresh_token.trim();
            if !trimmed.is_empty() {
                let hash = sha256_hex(trimmed);
                let updated = self
                    .repository
                    .update_session_active_business_by_token_hash(&hash, user_id, business_id)
                    .await
                    .map_err(SwitchBusinessError::Other)?;
                if updated > 0 {
                    resolved_session_id = updated;
                }
            }
        }
        let user = self.repository.get_user(user_id).await.ok().flatten();
        self.sign(
            ClaimsInput {
                user_id,
                business_id,
                session_id: resolved_session_id,
                platform,
                platform_user_id,
                plan_id,
            },
            user.as_ref(),
        )
        .map_err(SwitchBusinessError::Other)
    }

    pub async fn onboard_create_business(
        &self,
        user_id: i64,
        session_id: i64,
        name: &str,
    ) -> Result<String, OnboardError> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err(OnboardError::NameRequired);
        }
        let exists = self
            .repository
            .business_name_exists(trimmed)
            .await
            .map_err(OnboardError::Other)?;
        if exists {
            return Err(OnboardError::NameTaken);
        }
        let business_id = self
            .repository
            .create_business(trimmed, user_id)
            .await
            .map_err(OnboardError::Other)?;
        self.repository
            .set_user_business_id(user_id, business_id)
            .await
            .map_err(OnboardError::Other)?;
        let business_id = self
            .repository
            .get_user_business_id(user_id)
            .await
            .map_err(OnboardError::Other)?;
        if session_id > 0 {
            let _ = self
                .repository
                .update_session_active_business(session_id, user_id, business_id)
                .await;
        }
        let user = self.repository.get_user(user_id).await.ok().flatten();
        self.sign(
            ClaimsInput {
                user_id,
                business_id,
                session_id,
                platform: "",
                platform_user_id: 0,
                plan_id: 0,
            },
            user.as_ref(),
        )
        .map_err(OnboardError::Other)
    }

    pub async fn business_name_exists(&self, name: &str) -> Result<bool, String> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Ok(false);
        }
        self.repository.business_name_exists(trimmed).await
    }
}

fn hash_password(password: &str) -> Result<String, String> {
    bcrypt::hash_with_result(password, 12)
        .map(|parts| parts.format_for_version(bcrypt::Version::TwoA))
        .map_err(|error| error.to_string())
}

fn sha256_hex(value: &str) -> String {
    let digest = Sha256::digest(value.as_bytes());
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        use std::fmt::Write;
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}
