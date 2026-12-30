use chrono::NaiveDateTime;

#[derive(Debug, Clone, Default)]
pub struct SecuritySettings {
    pub two_factor_enabled: bool,
    pub mfa_required: bool,
    pub mfa_enrolled: bool,
}

#[derive(Debug, Clone, Default)]
pub struct LoginEntry {
    pub id: i64,
    pub email: String,
    pub method: String,
    pub ip: String,
    pub user_agent: String,
    pub success: bool,
    pub created_at: Option<NaiveDateTime>,
}

/// An open password or Google sign-in of the person.
#[derive(Debug, Clone, Default)]
pub struct SignedInDevice {
    pub id: i64,
    pub ip: String,
    pub user_agent: String,
    pub signed_in_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct MFAFactorState {
    pub factor_enrolled: bool,
    pub last_verified_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct RecoveryCodeRow {
    pub id: i64,
    pub hash: String,
}

#[derive(Debug, Clone)]
pub enum SecurityError {
    StepUpRequired,
    StepUpUnavailable,
    MFAAttemptsExceeded,
    MFAInvalidCode,
    MFAEnrollmentMissing,
    MFAEnforcedByOrganization,
    Other(String),
}

impl std::fmt::Display for SecurityError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::StepUpRequired => formatter.write_str("recent MFA verification required"),
            Self::StepUpUnavailable => formatter.write_str("MFA factor state unavailable"),
            Self::MFAAttemptsExceeded => formatter.write_str("too many MFA code attempts"),
            Self::MFAInvalidCode => formatter.write_str("invalid MFA code"),
            Self::MFAEnrollmentMissing => formatter.write_str("MFA enrollment is not pending"),
            Self::MFAEnforcedByOrganization => {
                formatter.write_str("MFA is required by the organization")
            }
            Self::Other(message) => formatter.write_str(message),
        }
    }
}

impl std::error::Error for SecurityError {}

impl From<String> for SecurityError {
    fn from(message: String) -> Self {
        Self::Other(message)
    }
}
