use std::collections::HashSet;
use std::sync::RwLock;

const ANONYMOUS_EXACT_ROUTES: &[&str] = &[
    "/health",
    "/version",
    "/invalidate-cache",
    "/flow/ws",
    "/pos/ws",
    "/dash/ws",
    "/quote",
    "/contact",
    "/newsletter",
    "/analytics/event",
    "/metrics",
    "/pos/orders/v1/orders/public",
    "/pos/menu-item/v1/menu-items/public",
    "/pager/v1/public/push-key",
    "/hub/notification/v1/unsubscribe",
    "/crm/public/unsubscribe",
    "/upload",
    "/upload/plan",
    "/upload/responsive",
    "/upload/variants",
    "/capabilities",
    "/videos/info",
    "/purge",
    "/sign",
    // The legacy modules registered these public customer endpoints as anonymous.
    "/flow/github/webhook",
    "/hub/business/v1/businesses/by-slug",
    "/hub/business/v1/businesses/public",
    "/hub/business/v1/businesses/name-exists",
    "/hub/config/v1/industries",
    "/hub/feature/v1/features",
    "/hub/menu/v1/public/resolve-host",
    "/hub/menu/v1/public/bundle",
    "/hub/menu/v1/public/table-actions",
    "/hub/menu/v1/public/events",
    "/hub/menu/v1/public/stamps",
    "/hub/menu/v1/public/guest",
    "/hub/menu/v1/public/reviews",
    "/hub/subscription/v1/plans",
    "/hub/team/invitations/v1/invitations/verify",
    "/hub/team/invitations/v1/invitations/accept",
    "/.well-known/oauth-authorization-server",
    "/oauth/authorize",
    "/oauth/register",
    "/oauth/token",
    "/oauth/revoke",
    "/common/oauth/v1/token",
    "/common/oauth/v1/revoke",
    "/common/auth/v1/register",
    "/common/auth/v1/login",
    "/common/auth/v1/register/google",
    "/common/auth/v1/refresh",
    "/common/auth/v1/revoke",
    "/common/auth/v1/password-reset/request",
    "/common/auth/v1/password-reset/confirm",
    "/common/auth/v1/verify-email",
    "/common/auth/v1/resend-verification",
    "/common/auth/v1/invite/accept",
    "/common/auth/v1/email-exists",
    "/common/auth/v1/google/authorize",
    "/recruit/public/og",
    "/recruit/public/branding",
    "/recruit/public/careers",
    "/recruit/public/career",
    "/recruit/public/resume-upload-url",
    "/recruit/public/resume-upload",
    "/recruit/public/apply",
    "/careers",
    "/careers/apply",
    "/voxhire/contact",
    "/voxhire/applications",
    "/voxhire/careers/apply",
    "/voxhire/admin/login",
    "/voxhire/admin/admins",
    "/voxhire/admin/me",
    "/voxhire/admin/analytics",
    "/voxhire/admin/openings",
    "/voxhire/admin/careers",
    "/voxhire/admin/leads",
    "/voxhire/admin/candidates",
    "/voxhire/admin/cv-jobs",
    "/voxhire/admin/tasks",
    "/voxhire/admin/shortlists",
];

const ANONYMOUS_PATTERN_ROUTES: &[&str] = &[
    "/files/{id}",
    "/images/{id}",
    "/images/{id}/analyze",
    "/images/{id}/info",
    "/images/{id}/plan",
    "/images/{id}/responsive",
    "/images/{id}/variants",
    "/pager/v1/public/venues/{slug}",
    "/pager/v1/public/venues/{slug}/scan",
    "/pager/v1/public/venues/{slug}/join",
    "/pager/v1/public/tickets/{public_token}",
    "/pager/v1/public/tickets/{public_token}/acknowledge",
    "/pager/v1/public/tickets/{public_token}/push",
    "/pos/orders/v1/orders/{order_id}/public-status",
    "/voxhire/admin/openings/{id}/applications",
    "/voxhire/admin/careers/{id}",
    "/voxhire/admin/careers/{id}/active",
    "/voxhire/admin/applications/{id}/cv",
    "/voxhire/admin/applications/{id}/timeline",
    "/voxhire/admin/applications/{id}/status",
    "/voxhire/admin/applications/{id}/review",
    "/voxhire/admin/cv-jobs/{source}/{id}/retry",
    "/voxhire/admin/tasks/{id}",
    "/voxhire/admin/shortlists/{id}/items",
];

/// Mirrors legacy routePatternMatchesPath. Only `{...}` segments make a route a
/// pattern; every segment must match and parameter segments consume exactly
/// one non-empty path segment.
pub fn route_pattern_matches_path(route: &str, path: &str) -> bool {
    if !route.contains('{') {
        return false;
    }
    let route_parts = split_route_path(route);
    let path_parts = split_route_path(path);
    if route_parts.len() != path_parts.len() {
        return false;
    }
    route_parts
        .iter()
        .zip(path_parts.iter())
        .all(|(route, path)| {
            if route.starts_with('{') && route.ends_with('}') {
                !path.is_empty()
            } else {
                route == path
            }
        })
}

fn split_route_path(path: &str) -> Vec<&str> {
    path.trim_matches('/').split('/').collect()
}

/// Mirrors legacy RouteAccessPolicy for the routes this API exposes, preserving
/// the normalized trailing-slash/case handling the Rust middleware already
/// relied on for CDN delivery paths.
pub fn is_anonymous_route(path: &str) -> bool {
    if ANONYMOUS_EXACT_ROUTES.contains(&path) {
        return true;
    }
    if ANONYMOUS_PATTERN_ROUTES
        .iter()
        .any(|route| route_pattern_matches_path(route, path))
    {
        return true;
    }
    let normalized = path.trim_end_matches('/').to_lowercase();
    normalized == "/metrics"
        || normalized == "/upload"
        || normalized == "/upload/plan"
        || normalized == "/upload/responsive"
        || normalized == "/upload/variants"
        || normalized == "/capabilities"
        || normalized == "/videos/info"
        || normalized == "/purge"
        || normalized == "/sign"
        || normalized.starts_with("/files/")
        || normalized.starts_with("/images/")
}

#[derive(Default)]
pub struct RouteAccessPolicy {
    anonymous: RwLock<HashSet<String>>,
}

impl RouteAccessPolicy {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register_anonymous_routes(&self, routes: impl IntoIterator<Item = impl Into<String>>) {
        let mut anonymous = self.anonymous.write().unwrap_or_else(|e| e.into_inner());
        for route in routes {
            let route = route.into();
            if !route.is_empty() {
                anonymous.insert(route);
            }
        }
    }

    pub fn is_allowed_anonymously(&self, path: &str) -> bool {
        let anonymous = self.anonymous.read().unwrap_or_else(|e| e.into_inner());
        if anonymous.contains(path) {
            return true;
        }
        anonymous
            .iter()
            .any(|route| route_pattern_matches_path(route, path))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_go_route_patterns() {
        assert!(route_pattern_matches_path(
            "/pos/orders/v1/orders/{order_id}/public-status",
            "/pos/orders/v1/orders/42/public-status"
        ));
        assert!(!route_pattern_matches_path(
            "/pos/orders/v1/orders/{order_id}/public-status",
            "/pos/orders/v1/orders/42/status"
        ));
        assert!(!route_pattern_matches_path(
            "/pos/orders/v1/orders/{order_id}/public-status",
            "/pos/orders/v1/orders//public-status"
        ));
        assert!(!route_pattern_matches_path("/plain", "/plain"));
    }

    #[test]
    fn recognizes_public_and_authenticated_routes() {
        assert!(is_anonymous_route("/pager/v1/public/tickets/abc"));
        assert!(is_anonymous_route("/pos/orders/v1/orders/7/public-status"));
        assert!(is_anonymous_route("/pos/ws"));
        assert!(is_anonymous_route("/dash/ws"));
        assert!(is_anonymous_route("/hub/notification/v1/unsubscribe"));
        assert!(is_anonymous_route("/crm/public/unsubscribe"));
        assert!(is_anonymous_route("/pager/v1/public/push-key"));
        assert!(is_anonymous_route("/images/42/plan"));
        assert!(!is_anonymous_route("/pager/v1/tickets"));
        assert!(!is_anonymous_route("/pos/orders/v1/orders/7"));
        assert!(!is_anonymous_route("/hub/security/v1/state"));
        assert!(is_anonymous_route("/careers/apply"));
        assert!(is_anonymous_route("/recruit/public/branding"));
        assert!(is_anonymous_route("/recruit/public/careers"));
        assert!(is_anonymous_route("/recruit/public/career"));
        assert!(is_anonymous_route("/recruit/public/resume-upload"));
        assert!(is_anonymous_route("/voxhire/admin/cv-jobs/careers/7/retry"));
        assert!(!is_anonymous_route("/voxhire/admin/unknown"));
        assert!(is_anonymous_route(
            "/.well-known/oauth-authorization-server"
        ));
        assert!(is_anonymous_route("/oauth/register"));
        assert!(!is_anonymous_route("/common/oauth/v1/me"));
    }

    #[test]
    fn policy_registrations_match_exact_and_pattern_routes() {
        let policy = RouteAccessPolicy::new();
        policy.register_anonymous_routes(["/public", "/items/{id}/view"]);
        assert!(policy.is_allowed_anonymously("/public"));
        assert!(policy.is_allowed_anonymously("/items/9/view"));
        assert!(!policy.is_allowed_anonymously("/items//view"));
        assert!(!policy.is_allowed_anonymously("/private"));
    }
}
