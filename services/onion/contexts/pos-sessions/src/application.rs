use onion_platform::auth::{AuthUser, PosLocationScope};
use onion_platform::tenant::TenantResolver;
use std::sync::Arc;

use async_trait::async_trait;
use onion_platform::booking_outbox::go_json_string;

use crate::domain::{
    validate_close_session_input, validate_open_session_input, CloseCount, CloseSessionInput,
    CloseSessionOutcome, CountCurrencies, CurrentSession, OpenSessionInput, Session, SessionCash,
    SessionError,
};

pub const ACTION_SESSION_CLOSE_COUNTED: &str = "session.close.counted";
pub const ENTITY_SESSION: &str = "session";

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
    pub terminal_id: Option<i64>,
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
    pub(crate) fn close_count(
        business_id: i64,
        location_id: i64,
        session_id: i64,
        actor: i64,
        count: &CloseCount,
    ) -> Self {
        let after = CloseCountState {
            currency: count.currency.clone(),
            expected: count.expected.format(count.minor_units),
            counted: count.counted.map(|value| value.format(count.minor_units)),
            difference: count
                .difference
                .map(|value| value.format(count.minor_units)),
        };
        Self {
            business_id,
            branch_id: location_id,
            terminal_id: None,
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
        }
    }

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

#[derive(Clone, Copy)]
pub enum CloseTarget {
    Legacy,
    VerifiedCurrent(Option<i64>),
    ClosedOnly(Option<i64>),
}

pub enum CloseLock {
    ById,
    Current(PosLocationScope),
}

#[async_trait]
pub trait SessionRepository: Send + Sync {
    async fn list(
        &self,
        business_id: i64,
        locations: PosLocationScope,
    ) -> Result<Vec<Session>, SessionError>;
    async fn open_for_staff(
        &self,
        business_id: i64,
        staff_id: i64,
    ) -> Result<Vec<CurrentSession>, SessionError>;
    async fn get(&self, business_id: i64, id: i64) -> Result<Session, SessionError>;
    async fn open(&self, input: &OpenSessionInput) -> Result<i64, SessionError>;
    async fn close(
        &self,
        input: &CloseSessionInput,
        location_id: Option<i64>,
        lock: CloseLock,
    ) -> Result<Vec<CloseCount>, SessionError>;
    async fn close_counts(&self, session: &Session) -> Result<Vec<CloseCount>, SessionError>;
    async fn session_cash(&self, session: &Session) -> Result<SessionCash, SessionError>;
    async fn count_cash(&self, session: &Session) -> Result<SessionCash, SessionError>;

    async fn deliver_history(&self, session: &Session, replay: bool) -> Result<(), String>;
}

pub struct SessionsService {
    repository: Arc<dyn SessionRepository>,
    tenant: Arc<dyn TenantResolver>,
}

fn can_access_location(user: &AuthUser, permission: &str, location_id: Option<i64>) -> bool {
    user.pos_location_scope(permission)
        .is_some_and(|scope| includes_location(&scope, location_id))
}

fn includes_location(scope: &PosLocationScope, location_id: Option<i64>) -> bool {
    match scope {
        PosLocationScope::BusinessWide => true,
        PosLocationScope::Restricted(ids) => location_id.is_some_and(|id| ids.contains(&id)),
    }
}

pub(crate) fn unique_current(
    sessions: &[CurrentSession],
    locations: &PosLocationScope,
) -> Result<Option<CurrentSession>, SessionError> {
    // Filtering before this check could disguise a denied drawer as an empty till.
    if sessions
        .iter()
        .any(|session| !includes_location(locations, session.location_id))
    {
        return Err(SessionError::PermissionDenied);
    }
    match sessions {
        [] => Ok(None),
        [session] => Ok(Some(*session)),
        _ => Err(SessionError::MultipleOpenSessions),
    }
}

impl SessionsService {
    pub fn new(repository: Arc<dyn SessionRepository>, tenant: Arc<dyn TenantResolver>) -> Self {
        Self { repository, tenant }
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

    pub async fn current(
        &self,
        business_id: i64,
        user: &AuthUser,
    ) -> Result<Option<CurrentSession>, SessionError> {
        if business_id <= 0
            || (user.business_id > 0 && user.business_id != business_id)
            || user.user_id <= 0
        {
            return Err(SessionError::PermissionDenied);
        }
        let locations = user
            .pos_location_scope("pos:orders:create")
            .ok_or(SessionError::PermissionDenied)?;
        if matches!(&locations, PosLocationScope::Restricted(ids) if ids.is_empty()) {
            return Err(SessionError::PermissionDenied);
        }
        let sessions = self
            .repository
            .open_for_staff(business_id, user.user_id)
            .await?;
        unique_current(&sessions, &locations)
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
        if (user.business_id > 0 && user.business_id != business_id)
            || user.user_id <= 0
            || session.staff_id != Some(user.user_id)
        {
            return Err(SessionError::SessionNotFound);
        }
        if !can_access_location(user, "pos:orders:create", session.location_id) {
            return Err(SessionError::PermissionDenied);
        }
        Ok(session)
    }

    pub async fn cash(
        &self,
        business_id: i64,
        user: &AuthUser,
        session_id: i64,
    ) -> Result<SessionCash, SessionError> {
        let session = self.staff_session(business_id, user, session_id).await?;
        if !can_access_location(user, "pos:cash:view", session.location_id) {
            return Err(SessionError::PermissionDenied);
        }
        self.repository.session_cash(&session).await
    }

    pub async fn count_currencies(
        &self,
        business_id: i64,
        user: &AuthUser,
        session_id: i64,
    ) -> Result<CountCurrencies, SessionError> {
        let session = self.staff_session(business_id, user, session_id).await?;
        if !session.is_open() {
            return Err(SessionError::SessionNotFound);
        }
        let cash = self.repository.count_cash(&session).await?;
        Ok(CountCurrencies {
            base_currency: cash.currency,
            other_currencies: cash
                .other_currencies
                .into_iter()
                .map(|entry| entry.currency)
                .collect(),
        })
    }

    pub async fn close(
        &self,
        user: &AuthUser,
        input: CloseSessionInput,
    ) -> Result<CloseSessionOutcome, SessionError> {
        self.close_for(user, input, CloseTarget::Legacy).await
    }

    pub async fn close_for(
        &self,
        user: &AuthUser,
        input: CloseSessionInput,
        target: CloseTarget,
    ) -> Result<CloseSessionOutcome, SessionError> {
        if input.staff_id <= 0 || input.staff_id != user.user_id {
            return Err(SessionError::SessionNotFound);
        }
        validate_close_session_input(&input).map_err(SessionError::Other)?;
        let business_id = if input.business_id == 0 {
            input.owner_id
        } else {
            input.business_id
        };
        let session = self.staff_session(business_id, user, input.id).await?;
        let lock = match target {
            CloseTarget::Legacy => Some(CloseLock::ById),
            CloseTarget::VerifiedCurrent(expected) | CloseTarget::ClosedOnly(expected)
                if expected != session.location_id =>
            {
                return Err(SessionError::SessionNotFound)
            }
            CloseTarget::VerifiedCurrent(_) => Some(CloseLock::Current(
                user.pos_location_scope("pos:orders:create")
                    .ok_or(SessionError::PermissionDenied)?,
            )),
            CloseTarget::ClosedOnly(_) => None,
        };
        let first_close = match lock {
            Some(lock) => match self
                .repository
                .close(&input, session.location_id, lock)
                .await
            {
                Ok(counts) => Some(counts),
                Err(SessionError::SessionNotFound) => None,
                Err(error) => return Err(error),
            },
            None => None,
        };
        let (counts, replay) = if let Some(counts) = first_close {
            (counts, false)
        } else {
            let stored = self.repository.close_counts(&session).await?;
            input.validate_retry(&stored)?;
            (stored, true)
        };
        // The close has committed. Pending rows survive a failed delivery or a process exit.
        if let Err(error) = self.repository.deliver_history(&session, replay).await {
            // Legacy repairs have no durable retry marker.
            if replay {
                return Err(SessionError::Other(error));
            }
            eprintln!(
                "Close history delivery failed for business {business_id} session {}: {error}",
                input.id
            );
        }
        Ok(CloseSessionOutcome {
            replayed: replay,
            counts: if can_access_location(user, "pos:cash:view", session.location_id) {
                counts
            } else {
                Vec::new()
            },
        })
    }
}
