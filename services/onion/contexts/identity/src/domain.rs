use std::fmt;

use chrono::NaiveDateTime;

#[derive(Debug, Clone, Default)]
pub struct UserRecord {
    pub id: i64,
    pub business_id: i64,
    pub email: String,
    pub password_hash: String,
    pub full_name: String,
    pub is_console_admin: bool,
    pub is_banned: bool,
    pub token_epoch: i64,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct UserAccessState {
    pub has_permissions: bool,
    pub has_active_access: bool,
}

#[derive(Debug, Clone)]
pub struct SessionRecord {
    pub id: i64,
    pub user_id: i64,
    pub active_business_id: i64,
}

#[derive(Debug, Clone)]
pub struct InviteTokenRow {
    pub user_id: i64,
    pub business_id: i64,
    pub expires_at: NaiveDateTime,
    pub used_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone)]
pub struct GoogleUser {
    pub email: String,
    pub name: String,
    pub email_verified: bool,
}

#[derive(Debug, Clone)]
pub struct GoogleAuthResult {
    pub user_id: i64,
    pub token: String,
    pub is_new: bool,
}

#[derive(Debug, Clone, Default)]
pub struct OAuthClient {
    pub id: String,
    pub name: String,
    pub redirect_uris: Vec<String>,
    pub scopes: Vec<String>,
    pub is_public: bool,
}

#[derive(Debug, Clone)]
pub struct OAuthAuthCode {
    pub code: String,
    pub client_id: String,
    pub user_id: i64,
    pub redirect_uri: String,
    pub scope: String,
    pub code_challenge: String,
    pub code_challenge_method: String,
    pub expires_at: NaiveDateTime,
    pub used: bool,
}

#[derive(Debug, Clone)]
pub struct OAuthTokenRow {
    pub id: i64,
    pub access_token: String,
    pub refresh_token: String,
    pub client_id: String,
    pub user_id: i64,
    pub scope: String,
    pub expires_at: NaiveDateTime,
    pub revoked: bool,
}

#[derive(Debug, Clone)]
pub struct TokenGrant {
    pub access_token: String,
    pub refresh_token: String,
    pub expires_in: i64,
    pub scope: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UserError {
    InvalidEmail,
    InvalidPassword,
    InvalidFullName,
    InvalidCredentials,
    UserAlreadyExists,
    WeakPassword,
    UserNotFound,
    SessionNotFound,
    InvalidEmailVerificationCode,
    SupersededEmailVerificationCode,
    TooManyEmailVerificationAttempts,
    BusinessNameTaken,
    ResetTokenNotFound,
    ResetTokenInvalid,
    InviteNotFound,
    InviteTokenAlreadyUsed,
    InviteTokenExpired,
    GoogleOAuthNotConfigured,
    GoogleTokenInvalid,
    GoogleOAuthUnavailable,
    GoogleEmailUnverified,
    Database(String),
    Message(String),
}

impl UserError {
    pub fn message(&self) -> String {
        self.to_string()
    }

    pub fn database(error: impl fmt::Display) -> Self {
        Self::Database(error.to_string())
    }

    pub fn message_error(error: impl fmt::Display) -> Self {
        Self::Message(error.to_string())
    }
}

impl fmt::Display for UserError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidEmail => formatter.write_str("invalid email format"),
            Self::InvalidPassword => formatter.write_str("invalid password"),
            Self::InvalidFullName => formatter.write_str("invalid full name"),
            Self::InvalidCredentials => formatter.write_str("invalid credentials"),
            Self::UserAlreadyExists => formatter.write_str("user already exists"),
            Self::WeakPassword => {
                formatter.write_str("password does not meet security requirements")
            }
            Self::UserNotFound => formatter.write_str("user not found"),
            Self::SessionNotFound => formatter.write_str("session not found"),
            Self::InvalidEmailVerificationCode => {
                formatter.write_str("invalid or expired email verification code")
            }
            Self::SupersededEmailVerificationCode => formatter.write_str(
                "email verification code was issued in an older format; request a new one",
            ),
            Self::TooManyEmailVerificationAttempts => {
                formatter.write_str("too many email verification attempts")
            }
            Self::BusinessNameTaken => formatter.write_str("business name already taken"),
            Self::ResetTokenNotFound => {
                formatter.write_str("password reset token not found or expired")
            }
            Self::ResetTokenInvalid => formatter.write_str("password reset token invalid"),
            Self::InviteNotFound => formatter.write_str("invitation not found"),
            Self::InviteTokenAlreadyUsed => formatter.write_str("invite token already used"),
            Self::InviteTokenExpired => formatter.write_str("invite token expired"),
            Self::GoogleOAuthNotConfigured => formatter.write_str("google oauth not configured"),
            Self::GoogleTokenInvalid => formatter.write_str("google token invalid"),
            Self::GoogleOAuthUnavailable => {
                formatter.write_str("google oauth provider unavailable")
            }
            Self::GoogleEmailUnverified => formatter.write_str("google email unverified"),
            Self::Database(value) | Self::Message(value) => formatter.write_str(value),
        }
    }
}

impl std::error::Error for UserError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OAuthError {
    ClientNotFound,
    InvalidRedirectUri,
    CodeNotFound,
    CodeExpired,
    CodeUsed,
    CodeVerifierFailed,
    PkceRequired,
    ClientAuthenticationRequired,
    UserNotFound,
    TokenNotFound,
    TokenRevoked,
    TokenExpired,
    InvalidScope,
    Other(String),
}

impl OAuthError {
    pub fn other(error: impl fmt::Display) -> Self {
        Self::Other(error.to_string())
    }
}

impl fmt::Display for OAuthError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ClientNotFound => formatter.write_str("oauth client not found"),
            Self::InvalidRedirectUri => formatter.write_str("invalid redirect_uri"),
            Self::CodeNotFound => formatter.write_str("authorization code not found"),
            Self::CodeExpired => formatter.write_str("authorization code expired"),
            Self::CodeUsed => formatter.write_str("authorization code already used"),
            Self::CodeVerifierFailed => {
                formatter.write_str("code verifier does not match challenge")
            }
            Self::PkceRequired => formatter.write_str("S256 PKCE is required"),
            Self::ClientAuthenticationRequired => {
                formatter.write_str("client authentication is required")
            }
            Self::UserNotFound => formatter.write_str("oauth user identity not found"),
            Self::TokenNotFound => formatter.write_str("token not found"),
            Self::TokenRevoked => formatter.write_str("token has been revoked"),
            Self::TokenExpired => formatter.write_str("token has expired"),
            Self::InvalidScope => {
                formatter.write_str("requested scope not allowed for this client")
            }
            Self::Other(value) => formatter.write_str(value),
        }
    }
}

impl std::error::Error for OAuthError {}
