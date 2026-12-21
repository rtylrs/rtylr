use onion_platform::auth::{AuthUser, PosLocationScope};
use onion_platform::tenant::TenantResolver;
use std::sync::Arc;

use async_trait::async_trait;
use onion_platform::booking_outbox::go_json_string;

use crate::domain::{
    build_close_counts, validate_close_session_input, validate_open_session_input, CloseCount,
    CloseSessionInput, CurrencyAmount, OpenSessionInput, Session, SessionCash, SessionError,
};

pub const ACTION_SESSION_CLOSE_COUNTED: &str = "session.close.counted";
pub const ENTITY_SESSION: &str = "session";

#[async_trait]
pub trait SessionBaseCurrencyReader: Send + Sync {
    async fn base_currency(&self, business_id: i64) -> Result<String, String>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CloseCountState {
    pub currency: String,
    pub expected: String,
    pub counted: Option<String>,
    pub difference: Option<String>,
}

impl CloseCountState {
    pub fn to_json(&self) -> String {
        let mut out = format!(
            "{{\"currency\":{},\"expected\":{}",
            go_json_string(&self.currency),
            go_json_string(&self.expected)
        );
        if let Some(counted) = &self.counted {
            out.push_str(&format!(",\"counted\":{}", go_json_string(counted)));
        }
        if let Some(difference) = &self.difference {
            out.push_str(&format!(",\"difference\":{}", go_json_string(difference)));
        }
        out.push('}');
        out
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionHistoryEvent {
    pub business_id: i64,
    pub branch_id: i64,
    pub session_id: Option<i64>,
    pub employee_id: i64,
    pub recorded_by_user_id: i64,
    pub action: String,
    pub entity_type: String,
    pub entity_id: Option<i64>,
    pub key: String,
    pub after: CloseCountState,
}

impl SessionHistoryEvent {
    pub fn validate(&self) -> Result<(), String> {
        if self.business_id <= 0
            || self.branch_id <= 0
            || self.employee_id <= 0
            || self.action.trim().is_empty()
            || self.entity_type.trim().is_empty()
            || self.key.trim().is_empty()
        {
            return Err("poshistory: invalid event".to_string());
        }
        Ok(())
    }
}

#[async_trait]
pub trait SessionHistoryRecorder: Send + Sync {
    async fn record(&self, event: &SessionHistoryEvent) -> Result<(), String>;
}

#[async_trait]
pub trait SessionRepository: Send + Sync {
    async fn list(
        &self,
        business_id: i64,
        locations: PosLocationScope,
    ) -> Result<Vec<Session>, SessionError>;
    async fn get(&self, business_id: i64, id: i64) -> Result<Session, SessionError>;
    async fn open(&self, input: &OpenSessionInput) -> Result<i64, SessionError>;
    async fn close(
        &self,
        input: &CloseSessionInput,
        location_id: Option<i64>,
    ) -> Result<(), SessionError>;
    async fn close_counts(&self, session: &Session) -> Result<Vec<CloseCount>, SessionError>;
    async fn session_cash(&self, session: &Session) -> Result<SessionCash, SessionError>;

    async fn record_history(&self, _event: &SessionHistoryEvent) -> Result<(), String> {
        Ok(())
    }
}

pub struct SessionsService {
    repository: Arc<dyn SessionRepository>,
    tenant: Arc<dyn TenantResolver>,
    history: Option<Arc<dyn SessionHistoryRecorder>>,
}

fn require_location(
    user: &AuthUser,
    permission: &str,
    location_id: Option<i64>,
) -> Result<(), SessionError> {
    let allowed = match user.pos_location_scope(permission) {
        Some(PosLocationScope::BusinessWide) => true,
        Some(PosLocationScope::Restricted(ids)) => location_id.is_some_and(|id| ids.contains(&id)),
        None => false,
    };
    allowed.then_some(()).ok_or(SessionError::PermissionDenied)
}

impl SessionsService {
    pub fn new(repository: Arc<dyn SessionRepository>, tenant: Arc<dyn TenantResolver>) -> Self {
        Self {
            repository,
            tenant,
            history: None,
        }
    }

    pub fn with_history(mut self, history: Arc<dyn SessionHistoryRecorder>) -> Self {
        self.history = Some(history);
        self
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn list(
        &self,
        business_id: i64,
        locations: PosLocationScope,
    ) -> Result<Vec<Session>, SessionError> {
        self.repository.list(business_id, locations).await
    }

    pub async fn get(&self, business_id: i64, id: i64) -> Result<Session, SessionError> {
        self.repository.get(business_id, id).await
    }

    pub async fn open(&self, input: OpenSessionInput) -> Result<i64, SessionError> {
        validate_open_session_input(&input).map_err(SessionError::Other)?;
        self.repository.open(&input).await
    }

    async fn staff_session(
        &self,
        business_id: i64,
        user: &AuthUser,
        session_id: i64,
    ) -> Result<Session, SessionError> {
        let session = self.repository.get(business_id, session_id).await?;
        if user.user_id <= 0 || session.staff_id != Some(user.user_id) {
            return Err(SessionError::SessionNotFound);
        }
        require_location(user, "pos:orders:create", session.location_id)?;
        Ok(session)
    }

    pub async fn cash(
        &self,
        business_id: i64,
        user: &AuthUser,
        session_id: i64,
    ) -> Result<SessionCash, SessionError> {
        let session = self.staff_session(business_id, user, session_id).await?;
        require_location(user, "pos:cash:view", session.location_id)?;
        self.repository.session_cash(&session).await
    }

    pub async fn close(
        &self,
        user: &AuthUser,
        mut input: CloseSessionInput,
    ) -> Result<Vec<CloseCount>, SessionError> {
        validate_close_session_input(&input).map_err(SessionError::Other)?;
        let business_id = if input.business_id == 0 {
            input.owner_id
        } else {
            input.business_id
        };
        let session = self.staff_session(business_id, user, input.id).await?;
        if input.staff_id != user.user_id {
            return Err(SessionError::SessionNotFound);
        }
        let cash = self.repository.session_cash(&session).await?;
        let closing = CurrencyAmount::from_float64(input.closing_float).map_err(|error| {
            SessionError::InvalidClose(format!("invalid session close: {error}"))
        })?;
        let counts = build_close_counts(&cash, closing, &input.counts)?;
        input.expected_cash = cash.expected_cents();
        input.close_counts = counts.clone();
        let mut final_counts = counts;
        match self.repository.close(&input, session.location_id).await {
            Ok(()) => {}
            Err(SessionError::SessionNotFound) => {
                let stored = self.repository.close_counts(&session).await?;
                if stored.is_empty() {
                    return Err(SessionError::SessionNotFound);
                }
                final_counts = stored;
            }
            Err(error) => return Err(error),
        }
        self.record_close_counts(&session, &input, &final_counts)
            .await?;
        Ok(final_counts)
    }

    async fn record_close_counts(
        &self,
        session: &Session,
        input: &CloseSessionInput,
        counts: &[CloseCount],
    ) -> Result<(), SessionError> {
        let business_id = session.business_id;
        let location_id = match session.location_id {
            Some(id) if id > 0 => id,
            _ => return Ok(()),
        };
        let actor = input.staff_id;
        let session_id = input.id;
        for count in counts {
            let after = CloseCountState {
                currency: count.currency.clone(),
                expected: count.expected.format(count.minor_units),
                counted: count.counted.map(|value| value.format(count.minor_units)),
                difference: count
                    .difference
                    .map(|value| value.format(count.minor_units)),
            };
            let event = SessionHistoryEvent {
                business_id,
                branch_id: location_id,
                session_id: Some(session_id),
                employee_id: actor,
                recorded_by_user_id: actor,
                action: ACTION_SESSION_CLOSE_COUNTED.to_string(),
                entity_type: ENTITY_SESSION.to_string(),
                entity_id: Some(session_id),
                key: format!(
                    "{ACTION_SESSION_CLOSE_COUNTED}:{session_id}:{}",
                    count.currency
                ),
                after,
            };
            let result = match &self.history {
                Some(history) => history.record(&event).await,
                None => self.repository.record_history(&event).await,
            };
            result.map_err(SessionError::Other)?;
        }
        Ok(())
    }
}
