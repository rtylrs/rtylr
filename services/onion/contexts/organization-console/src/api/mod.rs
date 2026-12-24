use std::sync::Arc;

use axum::routing::{delete, get, post, put};
use axum::Router;

use crate::application::ConsoleService;

pub mod admin;
pub mod common;
pub mod legacy;

pub fn router(service: Arc<ConsoleService>) -> Router {
    Router::new()
        .route("/console/resources", get(legacy::list_resources))
        .route("/console/resources/{table}", get(legacy::describe_resource))
        .route(
            "/console/resources/{table}/rows",
            get(legacy::list_resource_rows).post(legacy::create_resource_row),
        )
        .route(
            "/console/resources/{table}/rows/{id}",
            get(legacy::get_resource_row)
                .put(legacy::update_resource_row)
                .delete(legacy::delete_resource_row),
        )
        .route(
            "/console/ai-cache/analytics",
            get(legacy::ai_cache_analytics),
        )
        .route(
            "/console/grants",
            get(legacy::list_grants).post(legacy::create_grant),
        )
        .route("/console/grants/{id}/revoke", post(legacy::revoke_grant))
        .route("/console/grants/{id}", delete(legacy::delete_grant))
        .route("/console/addons", get(legacy::list_addons))
        .route(
            "/console/addon-grants",
            get(legacy::list_addon_grants).post(legacy::create_addon_grant),
        )
        .route(
            "/console/addon-grants/{id}/revoke",
            post(legacy::revoke_addon_grant),
        )
        .route(
            "/console/addon-grants/{id}",
            delete(legacy::delete_addon_grant),
        )
        .route("/console/admin/v1/console/stats", get(admin::get_stats))
        .route(
            "/console/admin/v1/console/users",
            get(admin::list_users).post(admin::create_user),
        )
        .route(
            "/console/admin/v1/console/users/{id}",
            get(admin::get_user)
                .put(admin::update_user)
                .delete(admin::delete_user),
        )
        .route(
            "/console/admin/v1/console/users/{id}/ban",
            post(admin::ban_user),
        )
        .route(
            "/console/admin/v1/console/users/{id}/unban",
            post(admin::unban_user),
        )
        .route(
            "/console/admin/v1/console/users/{id}/set-console-admin",
            post(admin::set_console_admin),
        )
        .route(
            "/console/admin/v1/console/users/{id}/subscription",
            get(admin::get_user_subscription),
        )
        .route(
            "/console/admin/v1/console/businesses",
            get(admin::list_businesses),
        )
        .route(
            "/console/admin/v1/console/businesses/{id}",
            put(admin::update_business).delete(admin::delete_business),
        )
        .route(
            "/console/admin/v1/console/internal-onboarding/business-owner",
            post(admin::create_business_owner),
        )
        .route(
            "/console/admin/v1/console/subscriptions",
            get(admin::list_subscriptions),
        )
        .route(
            "/console/admin/v1/console/subscriptions/upsert",
            post(admin::upsert_subscription),
        )
        .route(
            "/console/admin/v1/console/subscriptions/{id}",
            delete(admin::delete_subscription),
        )
        .route("/console/admin/v1/console/plans", get(admin::list_plans))
        .route(
            "/console/admin/v1/console/plans/{id}",
            put(admin::update_plan),
        )
        .route(
            "/console/admin/v1/console/plan-region-prices",
            get(admin::list_plan_region_prices),
        )
        .route(
            "/console/admin/v1/console/plans/{id}/region-prices/{region}",
            put(admin::upsert_plan_region_price).delete(admin::delete_plan_region_price),
        )
        .with_state(service)
}
