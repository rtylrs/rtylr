use std::collections::BTreeMap;
use std::net::IpAddr;
use std::time::Duration;

use chrono::Utc;
use onion_platform::config::AUTH_APP_URL;
use onion_platform::email::queue::{enqueue, Message};
use onion_platform::email::same_address;
use serde_json::{json, Map};

use crate::application::IdentityService;
use crate::domain::{GoogleAuthResult, GoogleUser, InviteTokenRow, UserError, UserRecord};
use crate::security::{
    check_dummy_hash, check_password_hash, email_verification_hash, encode_query,
    format_email_verification_token, hash_password, is_legacy_email_verification_code,
    new_email_verification_code, parse_email_verification_token, query_escape, random_base64_url,
    random_hex, sha256_hex, sign_jwt, validate_full_name, validate_password_policy,
    validate_registration_email, validate_strength, verification_attempts_check,
    verification_attempts_record_failure, verification_attempts_reset_user,
};
use crate::templates::{html_to_text, render_password_reset, render_verification, render_welcome};

const REFRESH_SESSION_TTL_DAYS: i64 = 30;
const RESET_TOKEN_TTL: Duration = Duration::from_secs(60 * 60);

struct GoogleConfig {
    client_id: String,
    client_secret: String,
    redirect_uri: String,
}

fn google_config() -> GoogleConfig {
    let client_id = std::env::var("GOOGLE_OAUTH_CLIENT_ID").unwrap_or_default();
    let client_secret = std::env::var("GOOGLE_OAUTH_CLIENT_SECRET").unwrap_or_default();
    let raw_redirect = std::env::var("GOOGLE_OAUTH_REDIRECT_URI").unwrap_or_default();
    let redirect_uri = if raw_redirect.trim().is_empty() {
        let auth_url = std::env::var("AUTH_URL")
            .ok()
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| AUTH_APP_URL.to_string());
        format!("{}/callback", auth_url.trim_end_matches('/'))
    } else {
        raw_redirect.trim().to_string()
    };
    GoogleConfig {
        client_id,
        client_secret,
        redirect_uri,
    }
}

impl IdentityService {
    pub fn auth_app_url(&self) -> &str {
        &self.auth_app_url
    }

    pub async fn register(
        &self,
        email: &str,
        password: &str,
        full_name: &str,
        business_name: &str,
    ) -> Result<i64, UserError> {
        validate_registration_email(email)?;
        validate_password_policy(password).map_err(|_| UserError::InvalidPassword)?;
        validate_full_name(full_name)?;

        let normalized_email = email.trim().to_lowercase();
        let normalized_full_name = full_name.trim().to_string();

        if self
            .repository
            .get_user_by_email_record(&normalized_email)
            .await?
            .is_some()
        {
            return Err(UserError::UserAlreadyExists);
        }

        let business_name = business_name.trim();
        if !business_name.is_empty() && self.repository.business_name_exists(business_name).await? {
            return Err(UserError::BusinessNameTaken);
        }

        let password_hash = hash_password(password)?;
        let user_id = self
            .repository
            .create_user_record(
                &normalized_email,
                &password_hash,
                &normalized_full_name,
                "invalid IP",
                "",
            )
            .await?;

        let mut business_id = 0;
        if !business_name.is_empty() {
            if let Err(error) = self.create_business_for_user(user_id, business_name).await {
                return Err(UserError::Message(format!(
                    "create registration business: {error}"
                )));
            }
            business_id = self
                .repository
                .get_user_business_id_record(user_id)
                .await
                .map_err(|error| {
                    UserError::Message(format!("read registration business: {error}"))
                })?;
        }

        self.repository
            .create_signup_provisioning(user_id, business_id, false)
            .await
            .map_err(|error| UserError::Message(format!("create signup provisioning: {error}")))?;

        let greeting = if normalized_full_name.is_empty() {
            "there"
        } else {
            normalized_full_name.as_str()
        };
        self.queue_welcome(&normalized_email, greeting).await?;

        if let Err(error) = self.issue_email_verification_code(&normalized_email).await {
            eprintln!("failed to send signup verification email: {error}");
        }

        Ok(user_id)
    }

    async fn create_business_for_user(
        &self,
        user_id: i64,
        business_name: &str,
    ) -> Result<i64, UserError> {
        let business_id = self
            .repository
            .create_business_record(business_name, user_id)
            .await?;
        self.repository
            .set_user_business_id_record(user_id, business_id)
            .await?;

        match self.repository.get_user_by_id_record(user_id).await {
            Ok(Some(user)) => {
                let (first_name, last_name) = split_name(&user.full_name);
                if let Err(error) = self
                    .repository
                    .ensure_hr_employee_for_user(
                        business_id,
                        user_id,
                        &first_name,
                        &last_name,
                        &user.email,
                    )
                    .await
                {
                    eprintln!("failed to create employee record for business owner: {error}");
                }
            }
            Ok(None) => {
                eprintln!("failed to load account details for HR employee provisioning");
            }
            Err(error) => {
                eprintln!("failed to load account details for HR employee provisioning: {error}");
            }
        }

        if let Err(error) = self.provision_business(business_id, user_id).await {
            eprintln!("failed to provision HR records for new business: {error}");
        }
        Ok(business_id)
    }

    async fn provision_business(
        &self,
        business_id: i64,
        owner_user_id: i64,
    ) -> Result<(), UserError> {
        self.repository.seed_hr_default_roles(business_id).await?;
        self.repository
            .upsert_hr_default_config(business_id)
            .await?;
        self.repository
            .assign_hr_default_owner_role(business_id, owner_user_id)
            .await?;
        Ok(())
    }

    pub async fn assign_subscription(
        &self,
        user_id: i64,
        plan_slug: &str,
    ) -> Result<(), UserError> {
        let Some(business_id) = self
            .repository
            .get_owned_default_business_id(user_id)
            .await?
        else {
            return Ok(());
        };
        let Some((plan_id, trial_days)) = self
            .repository
            .get_active_plan_for_signup(plan_slug)
            .await?
        else {
            return Err(UserError::Message(format!("plan not found: {plan_slug}")));
        };
        let status = if trial_days > 0 { "trial" } else { "active" };
        let trial_ends_at = if trial_days > 0 {
            Some((Utc::now() + chrono::Duration::days(trial_days)).naive_utc())
        } else {
            None
        };
        self.repository
            .upsert_signup_subscription(business_id, plan_id, status, trial_ends_at)
            .await
    }

    pub async fn authenticate(&self, identifier: &str, password: &str) -> Result<i64, UserError> {
        let normalized = identifier.trim().to_lowercase();
        match self
            .repository
            .get_user_by_identifier_record(&normalized)
            .await?
        {
            Some(user) => {
                if !check_password_hash(password, &user.password_hash) {
                    return Err(UserError::InvalidCredentials);
                }
                if !self.user_has_active_account_access(&user).await {
                    return Err(UserError::InvalidCredentials);
                }
                Ok(user.id)
            }
            None => {
                check_dummy_hash(password);
                Err(UserError::InvalidCredentials)
            }
        }
    }

    async fn account_has_active_access(&self, user: &UserRecord) -> Result<bool, UserError> {
        if user.is_banned {
            return Ok(false);
        }
        if user.is_console_admin {
            return Ok(true);
        }
        let Some((_, state)) = self
            .repository
            .get_user_session_state(user.id)
            .await
            .map_err(UserError::Database)?
        else {
            return Err(UserError::Database(
                "sql: no rows in result set".to_string(),
            ));
        };
        Ok(!state.has_permissions || state.has_active_access)
    }

    async fn user_has_active_account_access(&self, user: &UserRecord) -> bool {
        self.account_has_active_access(user).await.unwrap_or(false)
    }

    pub async fn create_session(
        &self,
        user_id: i64,
        method: &str,
        ip_address: &str,
        user_agent: &str,
    ) -> Result<(i64, String), UserError> {
        let token = random_hex(32)?;
        let initial_business_id = self
            .repository
            .get_user_business_id_record(user_id)
            .await
            .unwrap_or(0);
        let expires_at =
            (Utc::now() + chrono::Duration::days(REFRESH_SESSION_TTL_DAYS)).naive_utc();
        let session_id = self
            .repository
            .create_session_record(
                user_id,
                initial_business_id,
                &sha256_hex(&token),
                ip_address,
                user_agent,
                method,
                expires_at,
            )
            .await?;
        Ok((session_id, token))
    }

    pub async fn generate_token(&self, user_id: i64) -> Result<String, UserError> {
        self.generate_token_with_session_and_platform(user_id, 0, 0)
            .await
    }

    pub async fn generate_token_with_session_and_platform(
        &self,
        user_id: i64,
        session_id: i64,
        mut business_id: i64,
    ) -> Result<String, UserError> {
        let user_result = self.repository.get_user_by_id_record(user_id).await;
        let mut token_epoch = 0;
        match &user_result {
            Ok(Some(user)) => token_epoch = user.token_epoch,
            Ok(None) => {}
            Err(_) => {}
        }
        if business_id <= 0 {
            if let Ok(id) = self.repository.get_user_business_id_record(user_id).await {
                if id > 0 {
                    business_id = id;
                }
            }
        }
        let is_console_admin = matches!(&user_result, Ok(Some(user)) if user.is_console_admin);

        let mut claims = Map::new();
        claims.insert("user_id".to_string(), json!(user_id));
        if business_id > 0 {
            claims.insert("business_id".to_string(), json!(business_id));
        }
        if session_id > 0 {
            claims.insert("session_id".to_string(), json!(session_id));
        }
        if is_console_admin {
            claims.insert("is_console_admin".to_string(), json!(true));
        }
        if token_epoch != 0 {
            claims.insert("token_epoch".to_string(), json!(token_epoch));
        }
        sign_jwt(&self.session_jwt, claims)
    }

    pub async fn refresh_session(&self, token: &str) -> Result<String, UserError> {
        if token.trim().is_empty() {
            return Err(UserError::InvalidCredentials);
        }
        let Some(session) = self
            .repository
            .get_session_record(&sha256_hex(token))
            .await?
        else {
            return Err(UserError::InvalidCredentials);
        };
        let Some(user) = self
            .repository
            .get_user_by_id_record(session.user_id)
            .await?
        else {
            return Err(UserError::InvalidCredentials);
        };
        if !self.account_has_active_access(&user).await? {
            return Err(UserError::InvalidCredentials);
        }
        if session.active_business_id > 0
            && !self
                .repository
                .check_business_access_record(session.user_id, session.active_business_id)
                .await?
        {
            return Err(UserError::InvalidCredentials);
        }
        self.generate_token_with_session_and_platform(
            session.user_id,
            session.id,
            session.active_business_id,
        )
        .await
    }

    pub async fn revoke_session(&self, token: &str) -> Result<(), UserError> {
        if token.trim().is_empty() {
            return Ok(());
        }
        self.repository
            .revoke_session_record(&sha256_hex(token))
            .await
    }

    pub async fn email_exists(&self, email: &str) -> Result<bool, UserError> {
        let normalized = email.trim().to_lowercase();
        if normalized.is_empty() {
            return Ok(false);
        }
        self.repository.email_exists_strict(&normalized).await
    }

    pub async fn request_password_reset(&self, email: &str) -> Result<(), UserError> {
        let normalized = email.trim().to_lowercase();
        let user = match self.repository.find_account_by_email(&normalized).await {
            Ok(Some(user)) if user.id > 0 => user,
            _ => return Ok(()),
        };
        let token = random_hex(32)?;
        let key = format!("pwd_reset:{}", sha256_hex(&token));
        let Some(backplane) = &self.backplane else {
            return Err(UserError::Message(
                "cache unavailable for password reset".to_string(),
            ));
        };
        let _ = backplane
            .redis_set_ex(&key, user.id.to_string().as_bytes(), RESET_TOKEN_TTL)
            .await;
        let auth_app_url = if self.auth_app_url.is_empty() {
            "https://sso.rtylr.com"
        } else {
            self.auth_app_url.as_str()
        };
        let reset_link = format!("{}/password-reset/confirm?token={}", auth_app_url, token);
        self.queue_password_reset(user.email.trim(), &reset_link)
            .await
    }

    pub async fn reset_password(&self, token: &str, new_password: &str) -> Result<(), UserError> {
        if validate_password_policy(new_password).is_err() {
            return Err(UserError::WeakPassword);
        }
        if token.trim().is_empty() {
            return Err(UserError::ResetTokenNotFound);
        }
        let Some(backplane) = &self.backplane else {
            return Err(UserError::ResetTokenNotFound);
        };
        let key = format!("pwd_reset:{}", sha256_hex(token));
        let Some(value) = backplane.redis_get_del(&key).await else {
            return Err(UserError::ResetTokenNotFound);
        };
        if value.is_empty() {
            return Err(UserError::ResetTokenNotFound);
        }
        let user_id = parse_reset_user_id(&String::from_utf8_lossy(&value))
            .ok_or(UserError::ResetTokenInvalid)?;
        let password_hash = hash_password(new_password)?;
        self.repository
            .update_user_password_and_revoke_sessions(user_id, &password_hash)
            .await
    }

    pub async fn issue_email_verification_code(&self, email: &str) -> Result<(), UserError> {
        let normalized = email.trim().to_lowercase();
        let Some(user) = self.repository.find_account_by_email(&normalized).await? else {
            return Err(UserError::UserNotFound);
        };
        let code = new_email_verification_code()?;
        let hash = email_verification_hash(user.id, &code)?;
        self.repository
            .create_email_verification_token(user.id, &hash)
            .await?;
        verification_attempts_reset_user(&user.id.to_string());
        let token = format_email_verification_token(user.id, &code);
        let base = self
            .auth_app_url
            .strip_suffix('/')
            .unwrap_or(&self.auth_app_url);
        let verify_link = format!("{base}/verify?token={}", query_escape(&token));
        self.queue_verification(user.email.trim(), &verify_link, &token)
            .await
    }

    pub async fn verify_email_code(&self, token: &str) -> Result<(), UserError> {
        let Some((user_id, code)) = parse_email_verification_token(token) else {
            if is_legacy_email_verification_code(token) {
                return Err(UserError::SupersededEmailVerificationCode);
            }
            return Err(UserError::InvalidEmailVerificationCode);
        };
        let hash = match email_verification_hash(user_id, &code) {
            Ok(hash) => hash,
            Err(_) => return Err(UserError::InvalidEmailVerificationCode),
        };
        let user_key = user_id.to_string();
        let code_key = format!("{user_key}|{hash}");
        if !verification_attempts_check(&user_key, &code_key) {
            return Err(UserError::TooManyEmailVerificationAttempts);
        }
        match self
            .repository
            .consume_email_verification_token(user_id, &hash)
            .await
        {
            Ok(true) => {
                verification_attempts_reset_user(&user_key);
                if let Some(backplane) = &self.backplane {
                    backplane
                        .invalidate(&[format!("cache:user:{user_id}:*")])
                        .await;
                }
                Ok(())
            }
            Ok(false) => {
                verification_attempts_record_failure(&user_key, &code_key);
                Err(UserError::InvalidEmailVerificationCode)
            }
            Err(_) => Err(UserError::InvalidEmailVerificationCode),
        }
    }

    pub async fn accept_invite(&self, token: &str, password: &str) -> Result<i64, UserError> {
        validate_strength(password)?;
        let invite = self.open_invite(token).await?;
        let password_hash = hash_password(password)?;
        let user_id = invite.user_id;
        let business_id = invite.business_id;
        let token_owned = token.to_string();
        let repository = self.repository.clone();
        let handle = tokio::spawn(async move {
            let claim = tokio::time::timeout(
                Duration::from_secs(10),
                repository.consume_invite_token(&token_owned),
            )
            .await;
            match claim {
                Ok(Ok(true)) => {}
                Ok(Ok(false)) => return Err(UserError::InviteTokenAlreadyUsed),
                Ok(Err(error)) => return Err(error),
                Err(_) => {
                    return Err(UserError::Message(
                        "accept invitation timed out".to_string(),
                    ))
                }
            }
            let writes = async {
                repository
                    .set_password_only(user_id, &password_hash)
                    .await?;
                repository
                    .upsert_provisioning_state(
                        user_id,
                        business_id,
                        "invitation",
                        "active",
                        true,
                        false,
                    )
                    .await?;
                repository
                    .activate_normalized_authorization(business_id, user_id)
                    .await?;
                Ok::<(), UserError>(())
            };
            let result = match tokio::time::timeout(Duration::from_secs(10), writes).await {
                Ok(result) => result,
                Err(_) => Err(UserError::Message(
                    "accept invitation timed out".to_string(),
                )),
            };
            if let Err(error) = result {
                let _ = tokio::time::timeout(
                    Duration::from_secs(10),
                    repository.release_invite_token(&token_owned),
                )
                .await;
                return Err(error);
            }
            let _ = repository
                .record_team_joined_audit(business_id, user_id)
                .await;
            Ok(user_id)
        });
        let result = match handle.await {
            Ok(result) => result,
            Err(_) => Err(UserError::Message("accept invitation failed".to_string())),
        };
        if result.is_ok() {
            if let Some(backplane) = &self.backplane {
                backplane
                    .invalidate(&[format!("cache:user:{user_id}:*")])
                    .await;
            }
        }
        result
    }

    async fn open_invite(&self, token: &str) -> Result<InviteTokenRow, UserError> {
        let Some(row) = self.repository.get_invite_token_row(token).await? else {
            return Err(UserError::InviteNotFound);
        };
        let used = row.used_at.is_some();
        if !used && Utc::now().naive_utc() > row.expires_at {
            return Err(UserError::InviteTokenExpired);
        }
        let business = self
            .repository
            .get_inviting_business_name(row.business_id, row.user_id)
            .await?;
        if business.is_none() {
            return Err(UserError::InviteNotFound);
        }
        // A link sent again while the person was accepting must not work afterwards.
        if used
            || self
                .repository
                .is_active_member(row.business_id, row.user_id)
                .await?
        {
            return Err(UserError::InviteTokenAlreadyUsed);
        }
        Ok(row)
    }

    pub async fn google_authorization_url(&self) -> Result<String, UserError> {
        let config = google_config();
        if config.client_id.is_empty()
            || config.client_secret.is_empty()
            || config.redirect_uri.is_empty()
        {
            return Err(UserError::GoogleOAuthNotConfigured);
        }
        let state = random_base64_url(32)?;
        let mut pairs: BTreeMap<String, Vec<String>> = BTreeMap::new();
        pairs.insert("client_id".into(), vec![config.client_id]);
        pairs.insert("prompt".into(), vec!["select_account".into()]);
        pairs.insert("redirect_uri".into(), vec![config.redirect_uri]);
        pairs.insert("response_type".into(), vec!["code".into()]);
        pairs.insert("scope".into(), vec!["openid email profile".into()]);
        pairs.insert("state".into(), vec![state]);
        Ok(format!(
            "https://accounts.google.com/o/oauth2/auth?{}",
            encode_query(&pairs)
        ))
    }

    pub async fn google_auth(
        &self,
        code: &str,
        business_name: &str,
        signup_ip: Option<IpAddr>,
        device_info: &str,
    ) -> Result<GoogleAuthResult, UserError> {
        let config = google_config();
        if config.client_id.is_empty()
            || config.client_secret.is_empty()
            || config.redirect_uri.is_empty()
        {
            return Err(UserError::GoogleOAuthNotConfigured);
        }
        let google_user = match exchange_google_code(&config, code).await {
            Ok(user) => user,
            Err(error) => {
                eprintln!("google code exchange failed: {error}");
                return Err(error);
            }
        };
        self.link_google_user(&google_user, business_name, signup_ip, device_info)
            .await
    }

    async fn link_google_user(
        &self,
        google_user: &GoogleUser,
        business_name: &str,
        signup_ip: Option<IpAddr>,
        device_info: &str,
    ) -> Result<GoogleAuthResult, UserError> {
        let email = google_user.email.trim().to_lowercase();
        if email.is_empty() {
            return Err(UserError::GoogleTokenInvalid);
        }
        if !google_user.email_verified {
            return Err(UserError::GoogleEmailUnverified);
        }
        if let Some(existing) = self.repository.get_user_by_email_record(&email).await? {
            if !same_address(&existing.email, &email) {
                return Err(UserError::UserAlreadyExists);
            }
            let token = self.generate_token(existing.id).await?;
            return Ok(GoogleAuthResult {
                user_id: existing.id,
                token,
                is_new: false,
            });
        }

        let filler = random_hex(32)?;
        let password_hash = hash_password(&filler)?;
        let signup_ip = signup_ip.map(|ip| ip.to_string()).unwrap_or_default();
        let user_id = self
            .repository
            .create_user_record(
                &email,
                &password_hash,
                &google_user.name,
                &signup_ip,
                device_info,
            )
            .await?;

        let business_name = business_name.trim();
        let mut business_id = 0;
        if !business_name.is_empty() {
            match self
                .repository
                .create_business_record(business_name, user_id)
                .await
            {
                Ok(biz_id) => {
                    match self
                        .repository
                        .set_user_business_id_record(user_id, biz_id)
                        .await
                    {
                        Ok(()) => {
                            business_id = biz_id;
                            let (first_name, last_name) = split_name(&google_user.name);
                            if let Err(error) = self
                                .repository
                                .ensure_hr_employee_for_user(
                                    biz_id,
                                    user_id,
                                    &first_name,
                                    &last_name,
                                    &email,
                                )
                                .await
                            {
                                eprintln!("failed to create employee record for google-signup owner: {error}");
                            }
                        }
                        Err(error) => {
                            eprintln!("failed to link business to google-signup user: {error}");
                        }
                    }
                }
                Err(error) => {
                    eprintln!("failed to create business during google signup: {error}");
                }
            }
        }

        self.repository
            .create_signup_provisioning(user_id, business_id, true)
            .await?;
        if let Err(error) = self.assign_subscription(user_id, "free").await {
            eprintln!("failed to assign subscription during google signup: {error}");
        }
        let token = self.generate_token(user_id).await?;
        Ok(GoogleAuthResult {
            user_id,
            token,
            is_new: true,
        })
    }

    pub async fn get_user_record(&self, user_id: i64) -> Result<Option<UserRecord>, UserError> {
        self.repository.get_user_by_id_record(user_id).await
    }

    pub async fn record_login(
        &self,
        user_id: i64,
        email: &str,
        method: &str,
        ip_address: &str,
        user_agent: &str,
    ) -> Result<(), UserError> {
        self.repository
            .record_login_history(user_id, email, method, ip_address, user_agent)
            .await
    }

    pub async fn personal_workspace_for_user(&self, user_id: i64) {
        let Ok(business_id) = self.resolve_business_id(0, user_id).await else {
            eprintln!("failed to resolve business for personal workspace user_id={user_id}");
            return;
        };
        if let Err(error) = self
            .repository
            .create_personal_workspace(user_id, business_id)
            .await
        {
            eprintln!("failed to create personal workspace user_id={user_id}: {error}");
        }
    }

    async fn queue_welcome(&self, to: &str, name: &str) -> Result<(), UserError> {
        let html = render_welcome(name);
        let text = html_to_text(&html);
        enqueue(
            &self.repository.pool,
            &Message {
                to: to.to_string(),
                subject: "Welcome to rtylr".to_string(),
                html,
                text,
                from: "Mohamad at rtylr <mohamad@voxire.com>".to_string(),
                reply_to: "mohamad@voxire.com".to_string(),
                priority: 1,
                dedupe_key: String::new(),
            },
        )
        .await
        .map_err(UserError::database)
    }

    async fn queue_verification(
        &self,
        to: &str,
        verify_link: &str,
        token: &str,
    ) -> Result<(), UserError> {
        let html = render_verification(verify_link, token);
        let text = html_to_text(&html);
        enqueue(
            &self.repository.pool,
            &Message {
                to: to.to_string(),
                subject: "Verify your rtylr email address".to_string(),
                html,
                text,
                from: String::new(),
                reply_to: String::new(),
                priority: 10,
                dedupe_key: String::new(),
            },
        )
        .await
        .map_err(UserError::database)
    }

    async fn queue_password_reset(&self, to: &str, reset_link: &str) -> Result<(), UserError> {
        let html = render_password_reset(reset_link);
        let text = html_to_text(&html);
        enqueue(
            &self.repository.pool,
            &Message {
                to: to.to_string(),
                subject: "Reset your rtylr password".to_string(),
                html,
                text,
                from: String::new(),
                reply_to: String::new(),
                priority: 10,
                dedupe_key: String::new(),
            },
        )
        .await
        .map_err(UserError::database)
    }
}

fn split_name(full_name: &str) -> (String, String) {
    let mut fields = full_name.split_whitespace();
    let Some(first) = fields.next() else {
        return (String::new(), String::new());
    };
    let rest: Vec<&str> = fields.collect();
    (first.to_string(), rest.join(" "))
}

fn parse_reset_user_id(value: &str) -> Option<i64> {
    let trimmed = value.trim_start_matches(' ');
    if trimmed.is_empty() {
        return None;
    }
    let bytes = trimmed.as_bytes();
    let mut end = 0;
    if matches!(bytes[0], b'+' | b'-') {
        end = 1;
    }
    let digits_start = end;
    while end < bytes.len() && bytes[end].is_ascii_digit() {
        end += 1;
    }
    if end == digits_start {
        return None;
    }
    let number = trimmed[..end].parse::<i64>().ok()?;
    (number > 0).then_some(number)
}

#[derive(serde::Deserialize)]
struct GoogleTokenResponse {
    #[serde(default)]
    access_token: String,
    #[serde(default)]
    token_type: String,
    #[serde(default)]
    error: String,
}

#[derive(serde::Deserialize)]
struct GoogleUserInfo {
    #[serde(default)]
    sub: String,
    #[serde(default)]
    email: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    email_verified: bool,
}

fn google_token_type(raw: &str) -> String {
    if raw.is_empty() || raw.eq_ignore_ascii_case("bearer") {
        "Bearer".to_string()
    } else if raw.eq_ignore_ascii_case("mac") {
        "MAC".to_string()
    } else if raw.eq_ignore_ascii_case("basic") {
        "Basic".to_string()
    } else {
        raw.to_string()
    }
}

async fn exchange_google_code(config: &GoogleConfig, code: &str) -> Result<GoogleUser, UserError> {
    let client = reqwest::Client::new();
    let mut pairs: BTreeMap<String, Vec<String>> = BTreeMap::new();
    pairs.insert("client_id".into(), vec![config.client_id.clone()]);
    pairs.insert("client_secret".into(), vec![config.client_secret.clone()]);
    pairs.insert("code".into(), vec![code.to_string()]);
    pairs.insert("grant_type".into(), vec!["authorization_code".into()]);
    pairs.insert("redirect_uri".into(), vec![config.redirect_uri.clone()]);
    let response = client
        .post("https://oauth2.googleapis.com/token")
        .header(
            reqwest::header::CONTENT_TYPE,
            "application/x-www-form-urlencoded",
        )
        .body(encode_query(&pairs))
        .send()
        .await
        .map_err(|_| UserError::GoogleOAuthUnavailable)?;
    let status = response.status();
    if !status.is_success() {
        return Err(classify_google_http_status(status.as_u16()));
    }
    let token = response
        .json::<GoogleTokenResponse>()
        .await
        .map_err(|_| UserError::GoogleOAuthUnavailable)?;
    if !token.error.is_empty() {
        return Err(UserError::GoogleTokenInvalid);
    }
    if token.access_token.is_empty() {
        return Err(UserError::GoogleTokenInvalid);
    }
    let userinfo = client
        .get("https://openidconnect.googleapis.com/v1/userinfo")
        .header(
            reqwest::header::AUTHORIZATION,
            format!(
                "{} {}",
                google_token_type(&token.token_type),
                token.access_token
            ),
        )
        .send()
        .await
        .map_err(|_| UserError::GoogleOAuthUnavailable)?;
    let status = userinfo.status();
    if !status.is_success() {
        return Err(classify_google_http_status(status.as_u16()));
    }
    let bytes = userinfo
        .bytes()
        .await
        .map_err(|_| UserError::GoogleOAuthUnavailable)?;
    if bytes.len() > (1 << 20) {
        return Err(UserError::GoogleOAuthUnavailable);
    }
    let user = serde_json::from_slice::<GoogleUserInfo>(&bytes)
        .map_err(|_| UserError::GoogleOAuthUnavailable)?;
    if user.sub.is_empty() || user.email.is_empty() {
        return Err(UserError::GoogleOAuthUnavailable);
    }
    Ok(GoogleUser {
        email: user.email,
        name: user.name,
        email_verified: user.email_verified,
    })
}

fn classify_google_http_status(status: u16) -> UserError {
    if status == 429 || status >= 500 {
        UserError::GoogleOAuthUnavailable
    } else {
        UserError::GoogleTokenInvalid
    }
}

#[cfg(test)]
mod address_access_tests;

#[cfg(test)]
mod other_address_access_tests;
