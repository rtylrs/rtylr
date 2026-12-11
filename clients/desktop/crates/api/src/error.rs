#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum ApiError {
    #[error("network error: {0}")]
    Network(String),
    #[error("the session has ended")]
    SessionEnded,
    #[error("multi-factor authentication is required")]
    MfaRequired,
    #[error("the active business changed")]
    BusinessMismatch,
    #[error("forbidden")]
    Forbidden(Option<String>),
    #[error("not found")]
    NotFound(Option<String>),
    #[error("request failed with status {status}")]
    Http {
        status: u16,
        message: Option<String>,
    },
    #[error("could not read the response: {0}")]
    Decode(String),
    #[error("could not encode the request: {0}")]
    Encode(String),
}

impl ApiError {
    pub(crate) fn from_status(status: u16, message: Option<String>) -> Self {
        match status {
            403 => Self::Forbidden(message),
            404 => Self::NotFound(message),
            _ => Self::Http { status, message },
        }
    }

    pub(crate) fn encode(e: serde_json::Error) -> Self {
        Self::Encode(e.to_string())
    }

    /// The backend's own message when it sent one, the way
    /// `getOneKitErrorMessage` surfaces it on the web.
    pub fn server_message(&self) -> Option<&str> {
        match self {
            Self::Http { message, .. } | Self::Forbidden(message) | Self::NotFound(message) => {
                message.as_deref()
            }
            _ => None,
        }
    }

    pub fn status(&self) -> Option<u16> {
        match self {
            Self::Http { status, .. } => Some(*status),
            Self::Forbidden(_) => Some(403),
            Self::NotFound(_) => Some(404),
            _ => None,
        }
    }

    pub fn is_offline(&self) -> bool {
        matches!(self, Self::Network(_))
    }
}
