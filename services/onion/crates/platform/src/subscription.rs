use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::middleware::Next;
use axum::response::Response;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::{MySqlPool, Row};

use crate::access_policy::is_anonymous_route;
use crate::auth::AuthUser;
use crate::backplane::Backplane;
use crate::http::json_response;

pub const SUBSCRIPTION_ACCESS_CACHE_TTL: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubscriptionAccess {
    pub status: String,
    pub granted: bool,
    pub trial_end: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CachedSubscriptionAccess {
    status: String,
    granted: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    trial_end: String,
}

impl From<&SubscriptionAccess> for CachedSubscriptionAccess {
    fn from(access: &SubscriptionAccess) -> Self {
        Self {
            status: access.status.clone(),
            granted: access.granted,
            trial_end: access
                .trial_end
                .map(|value| value.to_rfc3339_opts(chrono::SecondsFormat::AutoSi, true))
                .unwrap_or_default(),
        }
    }
}

impl CachedSubscriptionAccess {
    fn into_access(self) -> SubscriptionAccess {
        SubscriptionAccess {
            status: self.status,
            granted: self.granted,
            trial_end: if self.trial_end.is_empty() {
                None
            } else {
                DateTime::parse_from_rfc3339(&self.trial_end)
                    .ok()
                    .map(|value| value.with_timezone(&Utc))
            },
        }
    }
}

impl SubscriptionAccess {
    pub fn new(status: &str, granted: bool, trial_end: Option<DateTime<Utc>>) -> Self {
        Self {
            status: status.to_string(),
            granted,
            trial_end,
        }
    }
}

/// Queries the business's current billing status and unrevoked grant.
/// Missing subscriptions return Ok(None).
#[async_trait::async_trait]
pub trait SubscriptionAccessReader: Send + Sync {
    async fn seat_allowed(&self, _business: i64, _user: i64) -> Result<bool, String> {
        Ok(true)
    }
    async fn subscription_access(
        &self,
        business_id: i64,
    ) -> Result<Option<SubscriptionAccess>, String>;
}

/// Checks that a business is active, matching the legacy tenant.ActiveBusinessID lookup.
/// Missing/inactive businesses return Ok(None); read failures return Err.
#[async_trait::async_trait]
pub trait ActiveBusinessReader: Send + Sync {
    async fn active_business_owner(&self, business_id: i64) -> Result<Option<i64>, String>;
}

#[derive(Clone)]
pub struct SqlSubscriptionAccessReader {
    pool: MySqlPool,
}

impl SqlSubscriptionAccessReader {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }
}

#[async_trait::async_trait]
impl SubscriptionAccessReader for SqlSubscriptionAccessReader {
    async fn seat_allowed(&self, business: i64, user: i64) -> Result<bool, String> {
        sqlx::query_scalar::<_,i64>("SELECT CAST(JSON_CONTAINS(a.covered, CAST(? AS JSON)) AS SIGNED) FROM subscriptions s JOIN whop_checkouts c ON c.membership_id=BINARY s.whop_membership_id AND c.business_id=s.business_id JOIN whop_annual_access a ON a.token=c.token WHERE s.business_id=?")
        .bind(user).bind(business).fetch_optional(&self.pool).await.map(|v|v!=Some(0)).map_err(|e|e.to_string())
    }
    async fn subscription_access(
        &self,
        business_id: i64,
    ) -> Result<Option<SubscriptionAccess>, String> {
        if business_id <= 0 {
            return Ok(None);
        }
        let row = sqlx::query(
            "SELECT s.status, \
                    CAST(EXISTS (SELECT 1 FROM manual_access_grants g \
                        WHERE g.business_id = s.business_id AND g.plan_id = s.plan_id \
                          AND g.revoked_at IS NULL \
                          AND (g.expires_at IS NULL OR g.expires_at > CURRENT_TIMESTAMP)) AS SIGNED), \
                    s.trial_ends_at \
             FROM subscriptions s WHERE s.business_id = ?",
        )
        .bind(business_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        let Some(row) = row else {
            return Ok(None);
        };
        let status: String = row.try_get(0).map_err(|error| error.to_string())?;
        let granted: i64 = row.try_get(1).map_err(|error| error.to_string())?;
        Ok(Some(SubscriptionAccess {
            status,
            granted: granted != 0,
            trial_end: row.try_get(2).map_err(|error| error.to_string())?,
        }))
    }
}

#[derive(Clone)]
pub struct SqlActiveBusinessReader {
    pool: MySqlPool,
}

impl SqlActiveBusinessReader {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }
}

#[async_trait::async_trait]
impl ActiveBusinessReader for SqlActiveBusinessReader {
    async fn active_business_owner(&self, business_id: i64) -> Result<Option<i64>, String> {
        if business_id <= 0 {
            return Ok(None);
        }
        sqlx::query_scalar::<_, i64>(
            "SELECT owner_id FROM businesses WHERE id = ? AND is_active = TRUE LIMIT 1",
        )
        .bind(business_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| error.to_string())
    }
}

/// Mirrors legacy subscriptionAccessAllowed exactly.
pub fn subscription_access_allowed(access: &SubscriptionAccess, now: DateTime<Utc>) -> bool {
    if access.granted {
        return true;
    }
    match access.status.trim().to_lowercase().as_str() {
        "active" => true,
        "trial" => match &access.trial_end {
            None => true,
            Some(trial_end) => *trial_end > now,
        },
        _ => false,
    }
}

pub fn subscription_access_cache_key(business_id: i64) -> String {
    format!("cache:subscription:business:{business_id}:access")
}

pub struct SubscriptionAccessCache {
    entries: Mutex<HashMap<i64, (Instant, SubscriptionAccess)>>,
}

impl Default for SubscriptionAccessCache {
    fn default() -> Self {
        Self {
            entries: Mutex::new(HashMap::new()),
        }
    }
}

impl SubscriptionAccessCache {
    pub fn new() -> Self {
        Self::default()
    }

    fn get(&self, business_id: i64) -> Option<SubscriptionAccess> {
        let mut entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        let (expires, access) = entries.get(&business_id)?;
        if *expires <= Instant::now() {
            entries.remove(&business_id);
            return None;
        }
        Some(access.clone())
    }

    fn insert(&self, business_id: i64, access: SubscriptionAccess) {
        let mut entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        if entries.len() >= 10_000 {
            let now = Instant::now();
            entries.retain(|_, (expires, _)| *expires > now);
            if entries.len() >= 10_000 {
                entries.clear();
            }
        }
        entries.insert(
            business_id,
            (Instant::now() + SUBSCRIPTION_ACCESS_CACHE_TTL, access),
        );
    }

    pub fn invalidate(&self, business_id: i64) {
        self.entries
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&business_id);
    }

    pub fn clear(&self) {
        self.entries
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
    }
}

pub struct SubscriptionEnforcementState {
    access_reader: Arc<dyn SubscriptionAccessReader>,
    business_reader: Arc<dyn ActiveBusinessReader>,
    cache: SubscriptionAccessCache,
    backplane: Option<Arc<Backplane>>,
}

impl SubscriptionEnforcementState {
    pub fn new(pool: MySqlPool) -> Self {
        Self::new_with_backplane(pool, None)
    }

    pub fn new_with_backplane(pool: MySqlPool, backplane: Option<Arc<Backplane>>) -> Self {
        Self {
            access_reader: Arc::new(SqlSubscriptionAccessReader::new(pool.clone())),
            business_reader: Arc::new(SqlActiveBusinessReader::new(pool)),
            cache: SubscriptionAccessCache::new(),
            backplane,
        }
    }

    pub fn with_readers(
        access_reader: Arc<dyn SubscriptionAccessReader>,
        business_reader: Arc<dyn ActiveBusinessReader>,
    ) -> Self {
        Self {
            access_reader,
            business_reader,
            cache: SubscriptionAccessCache::new(),
            backplane: None,
        }
    }

    pub fn invalidate(&self, business_id: i64) {
        self.cache.invalidate(business_id);
    }

    pub async fn invalidate_billing(&self, business_id: i64) {
        self.invalidate(business_id);
        if let Some(backplane) = &self.backplane {
            backplane
                .invalidate(&[subscription_access_cache_key(business_id)])
                .await;
        }
    }

    async fn cached_access(&self, business_id: i64) -> Result<Option<SubscriptionAccess>, String> {
        if let Some(access) = self.cache.get(business_id) {
            return Ok(Some(access));
        }
        if let Some(backplane) = &self.backplane {
            let key = subscription_access_cache_key(business_id);
            if let Some(encoded) = backplane.cached_string(&key).await {
                if let Ok(cached) = serde_json::from_str::<CachedSubscriptionAccess>(&encoded) {
                    let access = cached.into_access();
                    self.cache.insert(business_id, access.clone());
                    return Ok(Some(access));
                }
            }
        }
        let Some(access) = self.access_reader.subscription_access(business_id).await? else {
            return Ok(None);
        };
        self.cache.insert(business_id, access.clone());
        if let Some(backplane) = &self.backplane {
            if let Ok(encoded) = serde_json::to_string(&CachedSubscriptionAccess::from(&access)) {
                backplane
                    .cache_string(
                        &subscription_access_cache_key(business_id),
                        &encoded,
                        SUBSCRIPTION_ACCESS_CACHE_TTL,
                    )
                    .await;
            }
        }
        Ok(Some(access))
    }
}

pub fn subscription_error(status: StatusCode, message: &str) -> Response {
    json_response(status, &serde_json::json!({ "message": message }))
}

pub async fn subscription_enforcement_middleware(
    State(state): State<Arc<SubscriptionEnforcementState>>,
    request: Request,
    next: Next,
) -> Response {
    let path = request.uri().path().to_string();
    if is_anonymous_route(&path) {
        return next.run(request).await;
    }

    let Some(auth_user) = request.extensions().get::<AuthUser>().cloned() else {
        return next.run(request).await;
    };
    if path.starts_with("/hub/subscription/") || auth_user.is_console_admin() {
        return next.run(request).await;
    }

    let business_id = auth_user.business_id;
    if business_id <= 0 {
        return subscription_error(StatusCode::FORBIDDEN, "No active business for this session");
    }
    let owner = match auth_user.business.filter(|b| b.id == business_id) {
        Some(business) => Ok((business.is_active == Some(true)).then_some(business.owner_id)),
        None => {
            state
                .business_reader
                .active_business_owner(business_id)
                .await
        }
    };
    match owner {
        Ok(Some(owner_id)) if owner_id > 0 => {}
        Ok(_) => {
            return subscription_error(StatusCode::FORBIDDEN, "No active business for this session")
        }
        Err(error) => {
            eprintln!("subscription enforcement: active business lookup failed: {error}");
            return subscription_error(
                StatusCode::SERVICE_UNAVAILABLE,
                "Subscription status is temporarily unavailable",
            );
        }
    }

    let access = match state.cached_access(business_id).await {
        Ok(Some(access)) => access,
        Ok(None) => return next.run(request).await,
        Err(error) => {
            eprintln!("subscription enforcement: subscription access lookup failed: {error}");
            return subscription_error(
                StatusCode::SERVICE_UNAVAILABLE,
                "Subscription status is temporarily unavailable",
            );
        }
    };
    if !subscription_access_allowed(&access, Utc::now()) {
        return subscription_error(
            StatusCode::PAYMENT_REQUIRED,
            "An active subscription is required",
        );
    }
    if !access.granted && owner.ok().flatten() != Some(auth_user.user_id) {
        match state
            .access_reader
            .seat_allowed(business_id, auth_user.user_id)
            .await
        {
            Ok(true) => {}
            Ok(false) => {
                return subscription_error(
                    StatusCode::PAYMENT_REQUIRED,
                    "Annual seat payment pending",
                )
            }
            Err(_) => {
                return subscription_error(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "Seat status unavailable",
                )
            }
        }
    }
    next.run(request).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::Router;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tower::ServiceExt;

    fn now() -> DateTime<Utc> {
        DateTime::parse_from_rfc3339("2026-08-25T12:00:00Z")
            .unwrap()
            .with_timezone(&Utc)
    }

    #[test]
    fn subscription_access_allowed_matches_go_cases() {
        let at = now();
        let cases = [
            (SubscriptionAccess::new("active", false, None), true),
            (
                SubscriptionAccess::new("trial", false, Some(at + chrono::Duration::hours(1))),
                true,
            ),
            (
                SubscriptionAccess::new("trial", false, Some(at - chrono::Duration::hours(1))),
                false,
            ),
            (SubscriptionAccess::new("cancelled", true, None), true),
            (SubscriptionAccess::new("cancelled", false, None), false),
            (SubscriptionAccess::new("expired", false, None), false),
            (SubscriptionAccess::new("trial", false, None), true),
        ];
        for (access, want) in cases {
            assert_eq!(subscription_access_allowed(&access, at), want);
        }
    }

    struct MockAccess {
        result: Mutex<Result<Option<SubscriptionAccess>, String>>,
        calls: AtomicUsize,
    }

    #[async_trait::async_trait]
    impl SubscriptionAccessReader for MockAccess {
        async fn subscription_access(
            &self,
            _business_id: i64,
        ) -> Result<Option<SubscriptionAccess>, String> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            self.result.lock().unwrap().clone()
        }
    }

    struct MockBusiness(Mutex<Result<Option<i64>, String>>);

    #[async_trait::async_trait]
    impl ActiveBusinessReader for MockBusiness {
        async fn active_business_owner(&self, _business_id: i64) -> Result<Option<i64>, String> {
            self.0.lock().unwrap().clone()
        }
    }

    fn make_state(
        access: Result<Option<SubscriptionAccess>, String>,
        business: Result<Option<i64>, String>,
    ) -> (Arc<SubscriptionEnforcementState>, Arc<MockAccess>) {
        let reader = Arc::new(MockAccess {
            result: Mutex::new(access),
            calls: AtomicUsize::new(0),
        });
        let business = Arc::new(MockBusiness(Mutex::new(business)));
        let state = Arc::new(SubscriptionEnforcementState::with_readers(
            reader.clone(),
            business,
        ));
        (state, reader)
    }

    fn request(path: &str, user: Option<AuthUser>) -> Request {
        let mut request = Request::builder().uri(path).body(Body::empty()).unwrap();
        if let Some(user) = user {
            request.extensions_mut().insert(user);
        }
        request
    }

    fn user(console_admin: bool) -> AuthUser {
        AuthUser {
            user_id: 7,
            business_id: 42,
            is_console_admin: console_admin,
            ..Default::default()
        }
    }

    async fn run(state: Arc<SubscriptionEnforcementState>, request: Request) -> Response {
        let app =
            Router::new()
                .fallback(|| async { "ok" })
                .layer(axum::middleware::from_fn_with_state(
                    state,
                    subscription_enforcement_middleware,
                ));
        app.oneshot(request).await.unwrap()
    }

    #[tokio::test]
    #[ignore = "requires ONION_TEST_DATABASE_URL pointing to a migrated MySQL fixture"]
    async fn reads_trial_deadlines_and_enforces_them_per_business() {
        use crate::authorization::EffectiveAccess;

        // Keep the temporary copies of the migrated tables on one connection.
        let pool = sqlx::mysql::MySqlPoolOptions::new()
            .max_connections(1)
            .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
            .await
            .unwrap();
        sqlx::raw_sql(
            "CREATE TEMPORARY TABLE trial_subscriptions LIKE subscriptions;
             INSERT INTO trial_subscriptions (business_id, plan_id, status, trial_ends_at)
             VALUES (42, 1, 'trial', CURRENT_TIMESTAMP + INTERVAL 1 DAY),
                    (43, 1, 'trial', '2001-01-01 00:00:00'),
                    (44, 1, 'trial', NULL);
             ALTER TABLE trial_subscriptions RENAME TO subscriptions;
             CREATE TEMPORARY TABLE trial_grants LIKE manual_access_grants;
             ALTER TABLE trial_grants RENAME TO manual_access_grants;",
        )
        .execute(&pool)
        .await
        .unwrap();

        let reader = SqlSubscriptionAccessReader::new(pool);
        assert_eq!(
            reader.subscription_access(43).await.unwrap(),
            Some(SubscriptionAccess::new(
                "trial",
                false,
                Some("2001-01-01T00:00:00Z".parse().unwrap())
            ))
        );
        assert_eq!(
            reader.subscription_access(44).await.unwrap(),
            Some(SubscriptionAccess::new("trial", false, None))
        );
        assert_eq!(reader.subscription_access(45).await.unwrap(), None);

        let state = Arc::new(SubscriptionEnforcementState::with_readers(
            Arc::new(reader),
            Arc::new(MockBusiness(Mutex::new(Ok(Some(7))))),
        ));
        for (business_id, expected) in [(42, StatusCode::OK), (43, StatusCode::PAYMENT_REQUIRED)] {
            for (user_id, is_owner, is_admin, dash_permissions) in [
                (7, true, false, vec![]),
                (8, false, true, vec![]),
                (9, false, false, vec!["hub:billing:view".into()]),
                (10, false, false, vec![]),
            ] {
                let auth = AuthUser {
                    user_id,
                    business_id,
                    effective_access: Some(EffectiveAccess {
                        business_id,
                        is_owner,
                        is_admin,
                        dash_permissions,
                        ..Default::default()
                    }),
                    ..Default::default()
                };
                let response = run(state.clone(), request("/other", Some(auth))).await;
                assert_eq!(
                    response.status(),
                    expected,
                    "business {business_id}, user {user_id}"
                );
            }
        }
    }

    #[tokio::test]
    async fn bypasses_anonymous_missing_user_subscription_and_console_admin() {
        let (state, reader) = make_state(Ok(None), Ok(Some(1)));
        for request in [
            request("/metrics", None),
            request("/hub/subscription/v1/plans", Some(user(false))),
            request("/other", None),
            request("/other", Some(user(true))),
        ] {
            let response = run(state.clone(), request).await;
            assert_eq!(response.status(), StatusCode::OK);
        }
        assert_eq!(reader.calls.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn returns_go_error_envelopes_for_scope_access_and_errors() {
        let (state, _) = make_state(Ok(None), Ok(None));
        let response = run(state, request("/other", Some(user(false)))).await;
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
        let body = axum::body::to_bytes(response.into_body(), 1024)
            .await
            .unwrap();
        assert_eq!(
            body.as_ref(),
            b"{\"message\":\"No active business for this session\"}\n"
        );

        let (state, _) = make_state(Ok(None), Err("db down".into()));
        let response = run(state, request("/other", Some(user(false)))).await;
        assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);

        let (state, _) = make_state(
            Ok(Some(SubscriptionAccess::new("cancelled", false, None))),
            Ok(Some(1)),
        );
        let response = run(state, request("/other", Some(user(false)))).await;
        assert_eq!(response.status(), StatusCode::PAYMENT_REQUIRED);
        let body = axum::body::to_bytes(response.into_body(), 1024)
            .await
            .unwrap();
        assert_eq!(
            body.as_ref(),
            b"{\"message\":\"An active subscription is required\"}\n"
        );

        let (state, _) = make_state(Err("db down".into()), Ok(Some(1)));
        let response = run(state, request("/other", Some(user(false)))).await;
        assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
        let body = axum::body::to_bytes(response.into_body(), 1024)
            .await
            .unwrap();
        assert_eq!(
            body.as_ref(),
            b"{\"message\":\"Subscription status is temporarily unavailable\"}\n"
        );
    }

    #[tokio::test]
    async fn missing_subscription_passes_and_allowed_access_is_cached() {
        let (state, reader) = make_state(Ok(None), Ok(Some(1)));
        let response = run(state.clone(), request("/other", Some(user(false)))).await;
        assert_eq!(response.status(), StatusCode::OK);

        *reader.result.lock().unwrap() = Ok(Some(SubscriptionAccess::new("active", false, None)));
        let response = run(state.clone(), request("/other", Some(user(false)))).await;
        assert_eq!(response.status(), StatusCode::OK);
        let response = run(state.clone(), request("/other", Some(user(false)))).await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(reader.calls.load(Ordering::SeqCst), 2);

        state.invalidate(42);
        let response = run(state, request("/other", Some(user(false)))).await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(reader.calls.load(Ordering::SeqCst), 3);
    }
}
