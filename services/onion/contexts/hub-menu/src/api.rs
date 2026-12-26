use std::sync::Arc;

use axum::extract::{Path, RawQuery, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::{delete, get, post, put};
use axum::{Extension, Router};
use chrono::{NaiveDateTime, Utc};
use onion_platform::auth::AuthUser;
use onion_platform::authorization::{APP_MENU, APP_POS};
use onion_platform::http::{
    first_query_value, json_response, onekit_error_response, validation_error_response,
};
use serde::de::DeserializeOwned;
use voxie_contracts::contracts::hub::menu::v1::types as dto;

use crate::application::HubMenuService;
use crate::domain::{
    format_time_utc, AnalyticsSummary, Banner, BannerInput, BranchMenuItem, CustomerStampProgress,
    MenuCurrency, MenuError, MenuErrorClass, MenuPreset, MenuProfile, MenuReview, MenuTranslation,
    SaveMenuProfileDraftInput, StampCard, TableAction, TranslationSourceEntry,
};

const MAX_REQUEST_BODY_BYTES: usize = 8 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";

pub fn router(service: Arc<HubMenuService>) -> Router {
    Router::new()
        .route("/hub/menu/v1/menu", get(list_menu).put(update_menu))
        .route(
            "/hub/menu/v1/menu/banners",
            get(list_menu_banners).post(create_menu_banner),
        )
        .route(
            "/hub/menu/v1/menu/banners/{id}",
            put(update_menu_banner).delete(delete_menu_banner),
        )
        .route(
            "/hub/menu/v1/branding/profile",
            get(get_menu_profile).put(save_menu_profile_draft),
        )
        .route(
            "/hub/menu/v1/branding/profile/publish",
            post(publish_menu_profile),
        )
        .route(
            "/hub/menu/v1/branding/profile/clone",
            post(clone_menu_profile),
        )
        .route(
            "/hub/menu/v1/branding/presets",
            get(list_menu_presets).post(create_menu_preset),
        )
        .route(
            "/hub/menu/v1/branding/presets/{id}",
            put(update_menu_preset).delete(delete_menu_preset),
        )
        .route(
            "/hub/menu/v1/menu/branch-items",
            get(list_branch_menu_items).put(upsert_branch_menu_item),
        )
        .route(
            "/hub/menu/v1/menu/translations",
            get(list_menu_translations).put(upsert_menu_translation),
        )
        .route("/hub/menu/v1/menu/translations/ai", post(translate_menu))
        .route(
            "/hub/menu/v1/branding/currencies",
            get(list_menu_currencies).put(upsert_menu_currency),
        )
        .route(
            "/hub/menu/v1/branding/currencies/{code}",
            delete(delete_menu_currency),
        )
        .route(
            "/hub/menu/v1/menu/stamp-cards",
            get(list_stamp_cards).put(upsert_stamp_card),
        )
        .route(
            "/hub/menu/v1/menu/stamp-cards/{id}",
            delete(delete_stamp_card),
        )
        .route("/hub/menu/v1/orders/table-actions", get(list_table_actions))
        .route(
            "/hub/menu/v1/orders/table-actions/{id}",
            put(update_table_action_status),
        )
        .route(
            "/hub/menu/v1/analytics/summary",
            get(get_menu_analytics_summary),
        )
        .route("/hub/menu/v1/menu/reviews", get(list_menu_reviews))
        .route(
            "/hub/menu/v1/menu/reviews/{id}",
            put(update_menu_review_status).delete(delete_menu_review),
        )
        .with_state(service)
}

pub fn public_router(service: Arc<HubMenuService>) -> Router {
    Router::new()
        .route(
            "/hub/menu/v1/public/resolve-host",
            get(resolve_public_menu_host),
        )
        .route("/hub/menu/v1/public/bundle", get(get_public_menu_bundle))
        .route(
            "/hub/menu/v1/public/table-actions",
            post(create_public_table_action),
        )
        .route("/hub/menu/v1/public/events", post(track_public_menu_events))
        .route(
            "/hub/menu/v1/public/stamps",
            get(get_public_customer_stamps),
        )
        .route("/hub/menu/v1/public/guest", post(capture_public_menu_guest))
        .route(
            "/hub/menu/v1/public/reviews",
            post(create_public_menu_review),
        )
        .with_state(service)
}

fn permission_denied() -> Response {
    onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED)
}

async fn resolve_business(service: &HubMenuService, user: &AuthUser) -> Result<i64, Response> {
    service
        .resolve_business_id(user.business_id, user.user_id)
        .await
        .map_err(|_| permission_denied())
}

async fn require_menu_permission(
    service: &HubMenuService,
    user: &AuthUser,
    permission: &str,
) -> Result<i64, Response> {
    if !user.has_app_permission(APP_MENU, permission) {
        return Err(permission_denied());
    }
    resolve_business(service, user).await
}

fn has_menu_or_pos_permission(
    user: &AuthUser,
    menu_permission: &str,
    pos_permission: &str,
) -> bool {
    user.has_app_permission(APP_MENU, menu_permission)
        || (user.has_app_permission(APP_POS, pos_permission) && user.has_any_app_scope(APP_POS))
}

async fn require_menu_or_pos_permission(
    service: &HubMenuService,
    user: &AuthUser,
    menu_permission: &str,
    pos_permission: &str,
) -> Result<i64, Response> {
    if !has_menu_or_pos_permission(user, menu_permission, pos_permission) {
        return Err(permission_denied());
    }
    resolve_business(service, user).await
}

fn builder_error(error: MenuError, fallback: &str) -> Response {
    match error.class {
        MenuErrorClass::FeatureDisabled => {
            onekit_error_response(StatusCode::FORBIDDEN, &error.message)
        }
        MenuErrorClass::PresetNotFound | MenuErrorClass::StampCardNotFound => {
            onekit_error_response(StatusCode::NOT_FOUND, &error.message)
        }
        MenuErrorClass::ProfileInvalid
        | MenuErrorClass::PresetInvalid
        | MenuErrorClass::BranchItemInvalid
        | MenuErrorClass::TranslationInvalid
        | MenuErrorClass::CurrencyInvalid
        | MenuErrorClass::StampCardInvalid
        | MenuErrorClass::TableActionInvalid
        | MenuErrorClass::EventInvalid
        | MenuErrorClass::GuestCaptureInvalid
        | MenuErrorClass::ReviewInvalid
        | MenuErrorClass::UnsafeCustomCss => {
            onekit_error_response(StatusCode::BAD_REQUEST, &error.message)
        }
        _ => onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, fallback),
    }
}

fn banner_error(error: MenuError, fallback: &str) -> Response {
    match error.class {
        MenuErrorClass::BannerNotFound => {
            onekit_error_response(StatusCode::NOT_FOUND, "Menu banner not found")
        }
        MenuErrorClass::BannerInvalid => {
            onekit_error_response(StatusCode::BAD_REQUEST, &error.message)
        }
        _ => onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, fallback),
    }
}

fn check(violations: Vec<String>) -> Result<(), Response> {
    if violations.is_empty() {
        Ok(())
    } else {
        Err(validation_error_response(violations))
    }
}

fn normalize_null_properties(value: &mut serde_json::Value) {
    match value {
        serde_json::Value::Object(map) => {
            map.retain(|_, entry| !entry.is_null());
            for entry in map.values_mut() {
                normalize_null_properties(entry);
            }
        }
        serde_json::Value::Array(items) => {
            for item in items {
                normalize_null_properties(item);
            }
        }
        _ => {}
    }
}

async fn decode_body_value(request: Request) -> Result<serde_json::Value, Response> {
    let (_parts, body) = request.into_parts();
    let bytes = axum::body::to_bytes(body, MAX_REQUEST_BODY_BYTES)
        .await
        .map_err(|_| {
            onekit_error_response(StatusCode::PAYLOAD_TOO_LARGE, "request body too large")
        })?;
    let Some(start) = bytes.iter().position(|byte| !byte.is_ascii_whitespace()) else {
        return Ok(serde_json::Value::Null);
    };
    let mut value: serde_json::Value = serde_json::from_slice(&bytes[start..])
        .map_err(|_| onekit_error_response(StatusCode::BAD_REQUEST, "invalid request body"))?;
    normalize_null_properties(&mut value);
    Ok(value)
}

async fn decode_body<T: DeserializeOwned + Default>(request: Request) -> Result<T, Response> {
    let value = decode_body_value(request).await?;
    if value.is_null() {
        return Ok(T::default());
    }
    serde_json::from_value::<T>(value)
        .map_err(|_| onekit_error_response(StatusCode::BAD_REQUEST, "invalid request body"))
}

async fn decode_update_menu(
    request: Request,
) -> Result<(dto::UpdateMenuRequest, Option<usize>), Response> {
    let mut value = decode_body_value(request).await?;
    if value.is_null() {
        return Ok((dto::UpdateMenuRequest::default(), None));
    }
    let mut null_index = None;
    if let Some(object) = value.as_object_mut() {
        if let Some(serde_json::Value::Array(items)) = object.get_mut("items") {
            for (index, item) in items.iter_mut().enumerate() {
                if item.is_null() {
                    if null_index.is_none() {
                        null_index = Some(index);
                    }
                    *item = serde_json::Value::Object(Default::default());
                }
            }
        }
    }
    let req = serde_json::from_value::<dto::UpdateMenuRequest>(value)
        .map_err(|_| onekit_error_response(StatusCode::BAD_REQUEST, "invalid request body"))?;
    Ok((req, null_index))
}

async fn decode_save_profile(
    request: Request,
) -> Result<dto::SaveMenuProfileDraftRequest, Response> {
    let mut value = decode_body_value(request).await?;
    if value.is_null() {
        return Ok(dto::SaveMenuProfileDraftRequest::default());
    }
    if let Some(object) = value.as_object_mut() {
        if let Some(serde_json::Value::Array(items)) = object.get_mut("enabled_locales") {
            for item in items {
                if item.is_null() {
                    *item = serde_json::Value::String(String::new());
                }
            }
        }
    }
    serde_json::from_value::<dto::SaveMenuProfileDraftRequest>(value)
        .map_err(|_| onekit_error_response(StatusCode::BAD_REQUEST, "invalid request body"))
}

async fn decode_upsert_branch_item(
    request: Request,
) -> Result<dto::UpsertBranchMenuItemRequest, Response> {
    let mut value = decode_body_value(request).await?;
    if value.is_null() {
        return Ok(dto::UpsertBranchMenuItemRequest::default());
    }
    if let Some(object) = value.as_object_mut() {
        for key in ["dietary_tags", "allergens", "media_urls"] {
            if let Some(serde_json::Value::Array(items)) = object.get_mut(key) {
                for item in items {
                    if item.is_null() {
                        *item = serde_json::Value::String(String::new());
                    }
                }
            }
        }
    }
    serde_json::from_value::<dto::UpsertBranchMenuItemRequest>(value)
        .map_err(|_| onekit_error_response(StatusCode::BAD_REQUEST, "invalid request body"))
}

async fn decode_translate_menu(request: Request) -> Result<dto::TranslateMenuRequest, Response> {
    let mut value = decode_body_value(request).await?;
    if value.is_null() {
        return Ok(dto::TranslateMenuRequest::default());
    }
    if let Some(object) = value.as_object_mut() {
        if let Some(serde_json::Value::Array(items)) = object.get_mut("target_locales") {
            for item in items {
                if item.is_null() {
                    *item = serde_json::Value::String(String::new());
                }
            }
        }
        if let Some(serde_json::Value::Array(items)) = object.get_mut("entries") {
            for item in items {
                if item.is_null() {
                    *item = serde_json::Value::Object(Default::default());
                }
            }
        }
    }
    serde_json::from_value::<dto::TranslateMenuRequest>(value)
        .map_err(|_| onekit_error_response(StatusCode::BAD_REQUEST, "invalid request body"))
}

fn parse_path_i64(raw: &str, key: &str) -> Result<i64, Response> {
    raw.parse::<i64>().map_err(|_| {
        onekit_error_response(
            StatusCode::BAD_REQUEST,
            &format!("invalid path parameter {key}: must be an integer"),
        )
    })
}

fn optional_query_i64(raw: Option<&str>, key: &str) -> Result<Option<i64>, Response> {
    match first_query_value(raw, key) {
        None => Ok(None),
        Some(value) => value.parse::<i64>().map(Some).map_err(|_| {
            onekit_error_response(
                StatusCode::BAD_REQUEST,
                &format!("invalid query parameter {key}: must be an integer"),
            )
        }),
    }
}

fn optional_query_i32(raw: Option<&str>, key: &str) -> Result<Option<i32>, Response> {
    match first_query_value(raw, key) {
        None => Ok(None),
        Some(value) => value.parse::<i32>().map(Some).map_err(|_| {
            onekit_error_response(
                StatusCode::BAD_REQUEST,
                &format!("invalid query parameter {key}: must be a 32-bit integer"),
            )
        }),
    }
}

fn query_i64_or_zero(raw: Option<&str>, key: &str) -> Result<i64, Response> {
    Ok(optional_query_i64(raw, key)?.unwrap_or(0))
}

fn parse_optional_time(value: &str, field: &str) -> Result<Option<NaiveDateTime>, Response> {
    let value = value.trim();
    if value.is_empty() {
        return Ok(None);
    }
    let parsed = chrono::DateTime::parse_from_rfc3339(value).map_err(|_| {
        onekit_error_response(StatusCode::BAD_REQUEST, &format!("{field} must be RFC3339"))
    })?;
    Ok(Some(parsed.with_timezone(&Utc).naive_utc()))
}

fn to_profile(profile: MenuProfile) -> dto::MenuProfile {
    dto::MenuProfile {
        id: profile.id,
        business_id: profile.business_id,
        location_id: profile.location_id,
        draft_config_json: profile.draft_config_json,
        published_config_json: profile.published_config_json,
        custom_css: profile.custom_css,
        published_custom_css: profile.published_custom_css,
        white_label_hide_badge: profile.white_label_hide_badge,
        default_locale: profile.default_locale,
        enabled_locales: profile.enabled_locales,
        default_currency: profile.default_currency,
        is_published: profile.is_published,
        published_at: format_time_utc(profile.published_at),
        cloned_from_location_id: profile.cloned_from_location_id,
        created_at: format_time_utc(profile.created_at),
        updated_at: format_time_utc(profile.updated_at),
    }
}

fn to_banner(banner: Banner) -> dto::MenuBanner {
    dto::MenuBanner {
        id: banner.id,
        title: banner.title,
        body: banner.body,
        image_url: banner.image_url,
        link_url: banner.link_url,
        position: banner.position,
        is_active: Some(banner.is_active),
        starts_at: format_time_utc(banner.starts_at),
        ends_at: format_time_utc(banner.ends_at),
        created_at: format_time_utc(banner.created_at),
        updated_at: format_time_utc(banner.updated_at),
    }
}

fn to_preset(preset: MenuPreset) -> dto::MenuPreset {
    dto::MenuPreset {
        id: preset.id,
        name: preset.name,
        config_json: preset.config_json,
        is_system: preset.is_system,
        created_at: format_time_utc(preset.created_at),
        updated_at: format_time_utc(preset.updated_at),
    }
}

fn to_branch_item(item: BranchMenuItem) -> dto::BranchMenuItemConfig {
    dto::BranchMenuItemConfig {
        id: item.id,
        location_id: item.location_id,
        menu_item_id: item.menu_item_id,
        is_visible: item.is_visible,
        has_price_override: item.has_price_override,
        price_override: item.price_override,
        display_order: item.display_order,
        featured_badge: item.featured_badge,
        dietary_tags: item.dietary_tags,
        allergens: item.allergens,
        calories: item.calories,
        media_urls: item.media_urls,
        upsell_item_ids: item.upsell_item_ids,
        prep_minutes: item.prep_minutes,
        updated_at: format_time_utc(item.updated_at),
    }
}

fn to_translation(translation: MenuTranslation) -> dto::MenuTranslation {
    dto::MenuTranslation {
        id: translation.id,
        location_id: translation.location_id,
        entity_type: translation.entity_type,
        entity_id: translation.entity_id,
        locale: translation.locale,
        field: translation.field,
        value: translation.value,
        source: translation.source,
        updated_at: format_time_utc(translation.updated_at),
    }
}

fn to_currency(currency: MenuCurrency) -> dto::MenuCurrency {
    dto::MenuCurrency {
        id: currency.id,
        location_id: currency.location_id,
        code: currency.code,
        symbol: currency.symbol,
        exchange_rate: currency.exchange_rate,
        decimal_places: currency.decimal_places,
        is_default: currency.is_default,
        is_active: currency.is_active,
        position: currency.position,
    }
}

fn to_stamp_card(card: StampCard) -> dto::MenuStampCard {
    dto::MenuStampCard {
        id: card.id,
        location_id: card.location_id,
        title: card.title,
        description: card.description,
        stamps_required: card.stamps_required,
        reward_type: card.reward_type,
        reward_label: card.reward_label,
        reward_item_id: card.reward_item_id,
        reward_value: card.reward_value,
        qualifying_min_amount: card.qualifying_min_amount,
        is_active: card.is_active,
        created_at: format_time_utc(card.created_at),
        updated_at: format_time_utc(card.updated_at),
    }
}

fn to_table_action(action: TableAction) -> dto::MenuTableAction {
    dto::MenuTableAction {
        id: action.id,
        location_id: action.location_id,
        table_id: action.table_id,
        table_label: action.table_label,
        action_type: action.action_type,
        status: action.status,
        note: action.note,
        created_at: format_time_utc(action.created_at),
        updated_at: format_time_utc(action.updated_at),
    }
}

fn to_review(review: MenuReview) -> dto::MenuReview {
    dto::MenuReview {
        id: review.id,
        location_id: review.location_id,
        author_name: review.author_name,
        rating: review.rating,
        comment: review.comment,
        status: review.status,
        created_at: format_time_utc(review.created_at),
        updated_at: format_time_utc(review.updated_at),
    }
}

async fn list_menu(
    State(service): State<Arc<HubMenuService>>,
    Extension(user): Extension<AuthUser>,
) -> Result<Response, Response> {
    let business_id = require_menu_permission(&service, &user, "menu:menus:view").await?;
    let items = service.list_menu(business_id).await.map_err(|_| {
        onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to list hub menu")
    })?;
    Ok(json_response(
        StatusCode::OK,
        &dto::ListMenuResponse { items },
    ))
}

async fn update_menu(
    State(service): State<Arc<HubMenuService>>,
    Extension(user): Extension<AuthUser>,
    request: Request,
) -> Result<Response, Response> {
    let (req, null_index) = decode_update_menu(request).await?;
    check(if req.items.is_empty() {
        vec!["items must have at least 1 items".to_string()]
    } else {
        Vec::new()
    })?;
    let business_id = require_menu_permission(&service, &user, "menu:menus:edit").await?;
    if let Some(index) = null_index {
        return Err(onekit_error_response(
            StatusCode::BAD_REQUEST,
            &format!("invalid hub menu items: item[{index}] is required"),
        ));
    }
    if let Err(error) = service.update_menu(business_id, &req.items).await {
        return if error.class == MenuErrorClass::InvalidMenuItems {
            Err(onekit_error_response(
                StatusCode::BAD_REQUEST,
                &error.message,
            ))
        } else {
            Err(onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to update hub menu",
            ))
        };
    }
    Ok(json_response(
        StatusCode::OK,
        &dto::UpdateMenuResponse { success: true },
    ))
}

async fn require_banner_access(
    service: &HubMenuService,
    user: &AuthUser,
) -> Result<i64, Response> {
    if user.has_app_permission(APP_MENU, "menu:media:edit") {
        return resolve_business(service, user).await;
    }
    require_menu_permission(service, user, "menu:branding:edit").await
}

async fn list_menu_banners(
    State(service): State<Arc<HubMenuService>>,
    Extension(user): Extension<AuthUser>,
) -> Result<Response, Response> {
    let business_id = require_banner_access(&service, &user).await?;
    let banners = service
        .list_banners(business_id)
        .await
        .map_err(|error| builder_error(error, "Failed to list menu banners"))?;
    Ok(json_response(
        StatusCode::OK,
        &dto::ListMenuBannersResponse {
            banners: banners.into_iter().map(to_banner).collect(),
        },
    ))
}

async fn create_menu_banner(
    State(service): State<Arc<HubMenuService>>,
    Extension(user): Extension<AuthUser>,
    request: Request,
) -> Result<Response, Response> {
    let req: dto::CreateMenuBannerRequest = decode_body(request).await?;
    let mut violations = Vec::new();
    if req.title.is_empty() {
        violations.push("title is required".to_string());
    }
    check(violations)?;
    let business_id = require_banner_access(&service, &user).await?;
    let starts_at = parse_optional_time(&req.starts_at, "starts_at")?;
    let ends_at = parse_optional_time(&req.ends_at, "ends_at")?;
    let input = BannerInput {
        title: req.title,
        body: req.body,
        image_url: req.image_url,
        link_url: req.link_url,
        position: req.position,
        is_active: req.is_active.unwrap_or(true),
        starts_at,
        ends_at,
    };
    let banner = service
        .create_banner(business_id, input)
        .await
        .map_err(|error| banner_error(error, "Failed to create menu banner"))?;
    Ok(json_response(
        StatusCode::OK,
        &dto::CreateMenuBannerResponse {
            banner: Some(Box::new(to_banner(banner))),
        },
    ))
}

async fn update_menu_banner(
    State(service): State<Arc<HubMenuService>>,
    Extension(user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
    request: Request,
) -> Result<Response, Response> {
    let mut req: dto::UpdateMenuBannerRequest = decode_body(request).await?;
    req.id = parse_path_i64(&raw_id, "id")?;
    let mut violations = Vec::new();
    if req.id <= 0 {
        violations.push("id must be greater than 0".to_string());
    }
    if req.title.is_empty() {
        violations.push("title is required".to_string());
    }
    check(violations)?;
    let business_id = require_banner_access(&service, &user).await?;
    let starts_at = parse_optional_time(&req.starts_at, "starts_at")?;
    let ends_at = parse_optional_time(&req.ends_at, "ends_at")?;
    let input = BannerInput {
        title: req.title,
        body: req.body,
        image_url: req.image_url,
        link_url: req.link_url,
        position: req.position,
        is_active: req.is_active,
        starts_at,
        ends_at,
    };
    let banner = service
        .update_banner(business_id, req.id, input)
        .await
        .map_err(|error| banner_error(error, "Failed to update menu banner"))?;
    Ok(json_response(
        StatusCode::OK,
        &dto::UpdateMenuBannerResponse {
            banner: Some(Box::new(to_banner(banner))),
        },
    ))
}

async fn delete_menu_banner(
    State(service): State<Arc<HubMenuService>>,
    Extension(user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
) -> Result<Response, Response> {
    let id = parse_path_i64(&raw_id, "id")?;
    check(if id <= 0 {
        vec!["id must be greater than 0".to_string()]
    } else {
        Vec::new()
    })?;
    let business_id = require_banner_access(&service, &user).await?;
    service
        .delete_banner(business_id, id)
        .await
        .map_err(|error| banner_error(error, "Failed to delete menu banner"))?;
    Ok(json_response(
        StatusCode::OK,
        &dto::DeleteMenuBannerResponse { success: true },
    ))
}

async fn get_menu_profile(
    State(service): State<Arc<HubMenuService>>,
    Extension(user): Extension<AuthUser>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    let location_id = query_i64_or_zero(raw.as_deref(), "location_id")?;
    let business_id = require_menu_permission(&service, &user, "menu:branding:edit").await?;
    let profile = service
        .get_menu_profile(business_id, location_id)
        .await
        .map_err(|error| builder_error(error, "Failed to load menu profile"))?;
    Ok(json_response(
        StatusCode::OK,
        &dto::GetMenuProfileResponse {
            profile: Some(Box::new(to_profile(profile))),
        },
    ))
}

async fn save_menu_profile_draft(
    State(service): State<Arc<HubMenuService>>,
    Extension(user): Extension<AuthUser>,
    request: Request,
) -> Result<Response, Response> {
    let req: dto::SaveMenuProfileDraftRequest = decode_save_profile(request).await?;
    check(if req.draft_config_json.is_empty() {
        vec!["draft_config_json is required".to_string()]
    } else {
        Vec::new()
    })?;
    let business_id = require_menu_permission(&service, &user, "menu:branding:edit").await?;
    let input = SaveMenuProfileDraftInput {
        location_id: req.location_id.unwrap_or(0),
        draft_config_json: req.draft_config_json,
        custom_css: req.custom_css,
        white_label_hide_badge: req.white_label_hide_badge,
        default_locale: req.default_locale,
        enabled_locales: req.enabled_locales,
        default_currency: req.default_currency,
    };
    let profile = service
        .save_menu_profile_draft(business_id, input)
        .await
        .map_err(|error| builder_error(error, "Failed to save menu profile draft"))?;
    Ok(json_response(
        StatusCode::OK,
        &dto::SaveMenuProfileDraftResponse {
            profile: Some(Box::new(to_profile(profile))),
        },
    ))
}

async fn publish_menu_profile(
    State(service): State<Arc<HubMenuService>>,
    Extension(user): Extension<AuthUser>,
    request: Request,
) -> Result<Response, Response> {
    let req: dto::PublishMenuProfileRequest = decode_body(request).await?;
    let business_id = require_menu_permission(&service, &user, "menu:branding:edit").await?;
    let profile = service
        .publish_menu_profile(business_id, req.location_id.unwrap_or(0))
        .await
        .map_err(|error| builder_error(error, "Failed to publish menu profile"))?;
    Ok(json_response(
        StatusCode::OK,
        &dto::PublishMenuProfileResponse {
            profile: Some(Box::new(to_profile(profile))),
        },
    ))
}

async fn clone_menu_profile(
    State(service): State<Arc<HubMenuService>>,
    Extension(user): Extension<AuthUser>,
    request: Request,
) -> Result<Response, Response> {
    let req: dto::CloneMenuProfileRequest = decode_body(request).await?;
    let business_id = require_menu_permission(&service, &user, "menu:branding:edit").await?;
    let profile = service
        .clone_menu_profile(business_id, req.source_location_id, req.target_location_id)
        .await
        .map_err(|error| builder_error(error, "Failed to clone menu profile"))?;
    Ok(json_response(
        StatusCode::OK,
        &dto::CloneMenuProfileResponse {
            profile: Some(Box::new(to_profile(profile))),
        },
    ))
}

async fn list_menu_presets(
    State(service): State<Arc<HubMenuService>>,
    Extension(user): Extension<AuthUser>,
) -> Result<Response, Response> {
    let business_id = require_menu_permission(&service, &user, "menu:branding:edit").await?;
    let presets = service
        .list_menu_presets(business_id)
        .await
        .map_err(|error| builder_error(error, "Failed to list menu presets"))?;
    Ok(json_response(
        StatusCode::OK,
        &dto::ListMenuPresetsResponse {
            presets: presets.into_iter().map(to_preset).collect(),
        },
    ))
}

async fn create_menu_preset(
    State(service): State<Arc<HubMenuService>>,
    Extension(user): Extension<AuthUser>,
    request: Request,
) -> Result<Response, Response> {
    let req: dto::CreateMenuPresetRequest = decode_body(request).await?;
    let mut violations = Vec::new();
    if req.name.is_empty() {
        violations.push("name is required".to_string());
    }
    if req.config_json.is_empty() {
        violations.push("config_json is required".to_string());
    }
    check(violations)?;
    let business_id = require_menu_permission(&service, &user, "menu:branding:edit").await?;
    let preset = service
        .create_menu_preset(business_id, &req.name, &req.config_json)
        .await
        .map_err(|error| builder_error(error, "Failed to create menu preset"))?;
    Ok(json_response(
        StatusCode::OK,
        &dto::CreateMenuPresetResponse {
            preset: Some(Box::new(to_preset(preset))),
        },
    ))
}

async fn update_menu_preset(
    State(service): State<Arc<HubMenuService>>,
    Extension(user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
    request: Request,
) -> Result<Response, Response> {
    let mut req: dto::UpdateMenuPresetRequest = decode_body(request).await?;
    req.id = parse_path_i64(&raw_id, "id")?;
    let mut violations = Vec::new();
    if req.id <= 0 {
        violations.push("id must be greater than 0".to_string());
    }
    if req.name.is_empty() {
        violations.push("name is required".to_string());
    }
    if req.config_json.is_empty() {
        violations.push("config_json is required".to_string());
    }
    check(violations)?;
    let business_id = require_menu_permission(&service, &user, "menu:branding:edit").await?;
    let preset = service
        .update_menu_preset(business_id, req.id, &req.name, &req.config_json)
        .await
        .map_err(|error| builder_error(error, "Failed to update menu preset"))?;
    Ok(json_response(
        StatusCode::OK,
        &dto::UpdateMenuPresetResponse {
            preset: Some(Box::new(to_preset(preset))),
        },
    ))
}

async fn delete_menu_preset(
    State(service): State<Arc<HubMenuService>>,
    Extension(user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
) -> Result<Response, Response> {
    let id = parse_path_i64(&raw_id, "id")?;
    check(if id <= 0 {
        vec!["id must be greater than 0".to_string()]
    } else {
        Vec::new()
    })?;
    let business_id = require_menu_permission(&service, &user, "menu:branding:edit").await?;
    service
        .delete_menu_preset(business_id, id)
        .await
        .map_err(|error| builder_error(error, "Failed to delete menu preset"))?;
    Ok(json_response(
        StatusCode::OK,
        &dto::DeleteMenuPresetResponse { success: true },
    ))
}

async fn list_branch_menu_items(
    State(service): State<Arc<HubMenuService>>,
    Extension(user): Extension<AuthUser>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    let location_id = query_i64_or_zero(raw.as_deref(), "location_id")?;
    let business_id =
        require_menu_or_pos_permission(&service, &user, "menu:menus:view", "pos:orders:view")
            .await?;
    let items = service
        .list_branch_menu_items(business_id, location_id)
        .await
        .map_err(|error| builder_error(error, "Failed to list branch menu items"))?;
    Ok(json_response(
        StatusCode::OK,
        &dto::ListBranchMenuItemsResponse {
            items: items.into_iter().map(to_branch_item).collect(),
        },
    ))
}

async fn upsert_branch_menu_item(
    State(service): State<Arc<HubMenuService>>,
    Extension(user): Extension<AuthUser>,
    request: Request,
) -> Result<Response, Response> {
    let req: dto::UpsertBranchMenuItemRequest = decode_upsert_branch_item(request).await?;
    let mut violations = Vec::new();
    if req.menu_item_id <= 0 {
        violations.push("menu_item_id must be greater than 0".to_string());
    }
    if let Some(minutes) = req.prep_minutes {
        if minutes < 0 {
            violations.push("prep_minutes must be greater than or equal to 0".to_string());
        }
        if minutes > 120 {
            violations.push("prep_minutes must be less than or equal to 120".to_string());
        }
    }
    check(violations)?;
    let business_id = if user.has_app_permission(APP_MENU, "menu:items:edit") {
        resolve_business(&service, &user).await?
    } else {
        require_menu_or_pos_permission(&service, &user, "menu:menus:edit", "pos:orders:create")
            .await?
    };
    let item = BranchMenuItem {
        location_id: req.location_id.unwrap_or(0),
        menu_item_id: req.menu_item_id,
        is_visible: req.is_visible.unwrap_or(true),
        has_price_override: req.has_price_override.unwrap_or(false),
        price_override: req.price_override.unwrap_or(0.0),
        display_order: req.display_order.unwrap_or(0),
        featured_badge: req.featured_badge.unwrap_or_default(),
        dietary_tags: req.dietary_tags,
        allergens: req.allergens,
        calories: req.calories.unwrap_or(0),
        media_urls: req.media_urls,
        upsell_item_ids: req.upsell_item_ids,
        prep_minutes: req.prep_minutes,
        ..Default::default()
    };
    let item = service
        .upsert_branch_menu_item(business_id, item)
        .await
        .map_err(|error| builder_error(error, "Failed to save branch menu item"))?;
    Ok(json_response(
        StatusCode::OK,
        &dto::UpsertBranchMenuItemResponse {
            item: Some(Box::new(to_branch_item(item))),
        },
    ))
}

async fn list_menu_translations(
    State(service): State<Arc<HubMenuService>>,
    Extension(user): Extension<AuthUser>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    let location_id = query_i64_or_zero(raw.as_deref(), "location_id")?;
    let locale = first_query_value(raw.as_deref(), "locale").unwrap_or_default();
    let business_id = require_menu_permission(&service, &user, "menu:menus:view").await?;
    let translations = service
        .list_menu_translations(business_id, location_id, &locale)
        .await
        .map_err(|error| builder_error(error, "Failed to list menu translations"))?;
    Ok(json_response(
        StatusCode::OK,
        &dto::ListMenuTranslationsResponse {
            translations: translations.into_iter().map(to_translation).collect(),
        },
    ))
}

async fn upsert_menu_translation(
    State(service): State<Arc<HubMenuService>>,
    Extension(user): Extension<AuthUser>,
    request: Request,
) -> Result<Response, Response> {
    let req: dto::UpsertMenuTranslationRequest = decode_body(request).await?;
    let mut violations = Vec::new();
    if req.entity_type.is_empty() {
        violations.push("entity_type is required".to_string());
    }
    if req.entity_id.is_empty() {
        violations.push("entity_id is required".to_string());
    }
    if req.locale.is_empty() {
        violations.push("locale is required".to_string());
    }
    if req.field.is_empty() {
        violations.push("field is required".to_string());
    }
    if req.value.is_empty() {
        violations.push("value is required".to_string());
    }
    check(violations)?;
    let business_id = require_menu_permission(&service, &user, "menu:menus:edit").await?;
    let translation = MenuTranslation {
        location_id: req.location_id.unwrap_or(0),
        entity_type: req.entity_type,
        entity_id: req.entity_id,
        locale: req.locale,
        field: req.field,
        value: req.value,
        source: req.source.unwrap_or_default(),
        ..Default::default()
    };
    let translation = service
        .upsert_menu_translation(business_id, translation)
        .await
        .map_err(|error| builder_error(error, "Failed to save menu translation"))?;
    Ok(json_response(
        StatusCode::OK,
        &dto::UpsertMenuTranslationResponse {
            translation: Some(Box::new(to_translation(translation))),
        },
    ))
}

async fn translate_menu(
    State(service): State<Arc<HubMenuService>>,
    Extension(user): Extension<AuthUser>,
    request: Request,
) -> Result<Response, Response> {
    let req: dto::TranslateMenuRequest = decode_translate_menu(request).await?;
    check(if req.target_locales.is_empty() {
        vec!["target_locales must have at least 1 items".to_string()]
    } else {
        Vec::new()
    })?;
    let business_id = require_menu_permission(&service, &user, "menu:menus:edit").await?;
    let location_id = req.location_id.unwrap_or(0);
    let overwrite_manual = req.overwrite_manual.unwrap_or(false);
    let entries = req
        .entries
        .into_iter()
        .map(|entry| TranslationSourceEntry {
            entity_type: entry.entity_type,
            entity_id: entry.entity_id,
            field: entry.field,
            source_text: entry.source_text,
        })
        .collect();
    let (translated_count, skipped_manual_count, translations) = service
        .translate_menu(
            business_id,
            location_id,
            req.target_locales,
            overwrite_manual,
            entries,
        )
        .await
        .map_err(|error| builder_error(error, "Failed to translate menu"))?;
    Ok(json_response(
        StatusCode::OK,
        &dto::TranslateMenuResponse {
            translated_count,
            skipped_manual_count,
            translations: translations.into_iter().map(to_translation).collect(),
        },
    ))
}

async fn list_menu_currencies(
    State(service): State<Arc<HubMenuService>>,
    Extension(user): Extension<AuthUser>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    let location_id = query_i64_or_zero(raw.as_deref(), "location_id")?;
    let business_id = require_menu_permission(&service, &user, "menu:branding:edit").await?;
    let currencies = service
        .list_menu_currencies(business_id, location_id)
        .await
        .map_err(|error| builder_error(error, "Failed to list menu currencies"))?;
    Ok(json_response(
        StatusCode::OK,
        &dto::ListMenuCurrenciesResponse {
            currencies: currencies.into_iter().map(to_currency).collect(),
        },
    ))
}

async fn upsert_menu_currency(
    State(service): State<Arc<HubMenuService>>,
    Extension(user): Extension<AuthUser>,
    request: Request,
) -> Result<Response, Response> {
    let req: dto::UpsertMenuCurrencyRequest = decode_body(request).await?;
    let mut violations = Vec::new();
    if req.code.is_empty() {
        violations.push("code is required".to_string());
    }
    if req.symbol.is_empty() {
        violations.push("symbol is required".to_string());
    }
    if req.exchange_rate <= 0.0 {
        violations.push("exchange_rate must be greater than 0".to_string());
    }
    check(violations)?;
    let business_id = require_menu_permission(&service, &user, "menu:branding:edit").await?;
    let currency = MenuCurrency {
        location_id: req.location_id.unwrap_or(0),
        code: req.code,
        symbol: req.symbol,
        exchange_rate: req.exchange_rate,
        decimal_places: req.decimal_places.unwrap_or(2),
        is_default: req.is_default.unwrap_or(false),
        is_active: req.is_active.unwrap_or(true),
        position: req.position.unwrap_or(0),
        ..Default::default()
    };
    let currencies = service
        .upsert_menu_currency(business_id, currency)
        .await
        .map_err(|error| builder_error(error, "Failed to save menu currency"))?;
    Ok(json_response(
        StatusCode::OK,
        &dto::UpsertMenuCurrencyResponse {
            currencies: currencies.into_iter().map(to_currency).collect(),
        },
    ))
}

async fn delete_menu_currency(
    State(service): State<Arc<HubMenuService>>,
    Extension(user): Extension<AuthUser>,
    Path(code): Path<String>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    let location_id = query_i64_or_zero(raw.as_deref(), "location_id")?;
    check(if code.is_empty() {
        vec!["code is required".to_string()]
    } else {
        Vec::new()
    })?;
    let business_id = require_menu_permission(&service, &user, "menu:branding:edit").await?;
    service
        .delete_menu_currency(business_id, location_id, &code)
        .await
        .map_err(|error| builder_error(error, "Failed to delete menu currency"))?;
    Ok(json_response(
        StatusCode::OK,
        &dto::DeleteMenuCurrencyResponse { success: true },
    ))
}

async fn list_stamp_cards(
    State(service): State<Arc<HubMenuService>>,
    Extension(user): Extension<AuthUser>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    let location_id = query_i64_or_zero(raw.as_deref(), "location_id")?;
    let business_id = require_menu_permission(&service, &user, "menu:menus:view").await?;
    let cards = service
        .list_stamp_cards(business_id, location_id)
        .await
        .map_err(|error| builder_error(error, "Failed to list stamp cards"))?;
    Ok(json_response(
        StatusCode::OK,
        &dto::ListStampCardsResponse {
            cards: cards.into_iter().map(to_stamp_card).collect(),
        },
    ))
}

async fn upsert_stamp_card(
    State(service): State<Arc<HubMenuService>>,
    Extension(user): Extension<AuthUser>,
    request: Request,
) -> Result<Response, Response> {
    let req: dto::UpsertStampCardRequest = decode_body(request).await?;
    let mut violations = Vec::new();
    if req.title.is_empty() {
        violations.push("title is required".to_string());
    }
    if req.stamps_required < 1 {
        violations.push("stamps_required must be greater than or equal to 1".to_string());
    }
    check(violations)?;
    let business_id = require_menu_permission(&service, &user, "menu:menus:edit").await?;
    let card = StampCard {
        id: req.id.unwrap_or(0),
        location_id: req.location_id.unwrap_or(0),
        title: req.title,
        description: req.description.unwrap_or_default(),
        stamps_required: req.stamps_required,
        reward_type: req.reward_type.unwrap_or_default(),
        reward_label: req.reward_label.unwrap_or_default(),
        reward_item_id: req.reward_item_id.unwrap_or(0),
        reward_value: req.reward_value.unwrap_or(0.0),
        qualifying_min_amount: req.qualifying_min_amount.unwrap_or(0.0),
        is_active: req.is_active.unwrap_or(true),
        ..Default::default()
    };
    let card = service
        .upsert_stamp_card(business_id, card)
        .await
        .map_err(|error| builder_error(error, "Failed to save stamp card"))?;
    Ok(json_response(
        StatusCode::OK,
        &dto::UpsertStampCardResponse {
            card: Some(Box::new(to_stamp_card(card))),
        },
    ))
}

async fn delete_stamp_card(
    State(service): State<Arc<HubMenuService>>,
    Extension(user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
) -> Result<Response, Response> {
    let id = parse_path_i64(&raw_id, "id")?;
    check(if id <= 0 {
        vec!["id must be greater than 0".to_string()]
    } else {
        Vec::new()
    })?;
    let business_id = require_menu_permission(&service, &user, "menu:menus:edit").await?;
    service
        .delete_stamp_card(business_id, id)
        .await
        .map_err(|error| builder_error(error, "Failed to delete stamp card"))?;
    Ok(json_response(
        StatusCode::OK,
        &dto::DeleteStampCardResponse { success: true },
    ))
}

async fn list_table_actions(
    State(service): State<Arc<HubMenuService>>,
    Extension(user): Extension<AuthUser>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    let location_id = query_i64_or_zero(raw.as_deref(), "location_id")?;
    let status = first_query_value(raw.as_deref(), "status").unwrap_or_default();
    let business_id =
        require_menu_or_pos_permission(&service, &user, "menu:orders:view", "pos:orders:view")
            .await?;
    let actions = service
        .list_table_actions(business_id, location_id, &status)
        .await
        .map_err(|error| builder_error(error, "Failed to list table actions"))?;
    Ok(json_response(
        StatusCode::OK,
        &dto::ListTableActionsResponse {
            actions: actions.into_iter().map(to_table_action).collect(),
        },
    ))
}

async fn update_table_action_status(
    State(service): State<Arc<HubMenuService>>,
    Extension(user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
    request: Request,
) -> Result<Response, Response> {
    let mut req: dto::UpdateTableActionStatusRequest = decode_body(request).await?;
    req.id = parse_path_i64(&raw_id, "id")?;
    let mut violations = Vec::new();
    if req.id <= 0 {
        violations.push("id must be greater than 0".to_string());
    }
    if req.status.is_empty() {
        violations.push("status is required".to_string());
    }
    check(violations)?;
    let business_id =
        require_menu_or_pos_permission(&service, &user, "menu:menus:edit", "pos:orders:create")
            .await?;
    service
        .update_table_action_status(business_id, req.id, &req.status)
        .await
        .map_err(|error| builder_error(error, "Failed to update table action"))?;
    Ok(json_response(
        StatusCode::OK,
        &dto::UpdateTableActionStatusResponse { success: true },
    ))
}

async fn get_menu_analytics_summary(
    State(service): State<Arc<HubMenuService>>,
    Extension(user): Extension<AuthUser>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    let location_id = query_i64_or_zero(raw.as_deref(), "location_id")?;
    let days = optional_query_i32(raw.as_deref(), "days")?.unwrap_or(0);
    let business_id = require_menu_permission(&service, &user, "menu:analytics:view").await?;
    let summary: AnalyticsSummary = service
        .get_menu_analytics_summary(business_id, location_id, days)
        .await
        .map_err(|error| builder_error(error, "Failed to summarize menu analytics"))?;
    Ok(json_response(
        StatusCode::OK,
        &dto::GetMenuAnalyticsSummaryResponse {
            counts: summary
                .counts
                .into_iter()
                .map(|count| dto::MenuAnalyticsCount {
                    event_type: count.event_type,
                    count: count.count,
                })
                .collect(),
            qr_scans: summary.qr_scans,
            menu_views: summary.menu_views,
            item_views: summary.item_views,
            add_to_carts: summary.add_to_carts,
            checkout_starts: summary.checkout_starts,
            orders_placed: summary.orders_placed,
        },
    ))
}

async fn resolve_public_menu_host(
    State(service): State<Arc<HubMenuService>>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    let host = first_query_value(raw.as_deref(), "host").unwrap_or_default();
    check(if host.is_empty() {
        vec!["host is required".to_string()]
    } else {
        Vec::new()
    })?;
    let resolution = service
        .resolve_public_menu_host(&host)
        .await
        .map_err(|error| builder_error(error, "Failed to resolve host"))?;
    Ok(json_response(
        StatusCode::OK,
        &dto::ResolvePublicMenuHostResponse {
            found: resolution.found,
            business_id: resolution.business_id,
            business_slug: resolution.business_slug,
            domain: resolution.domain,
        },
    ))
}

async fn get_public_menu_bundle(
    State(service): State<Arc<HubMenuService>>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    let business_id = query_i64_or_zero(raw.as_deref(), "business_id")?;
    let location_id = optional_query_i64(raw.as_deref(), "location_id")?.unwrap_or(0);
    let locale = first_query_value(raw.as_deref(), "locale").unwrap_or_default();
    check(if business_id <= 0 {
        vec!["business_id must be greater than 0".to_string()]
    } else {
        Vec::new()
    })?;
    let bundle = service
        .get_public_menu_bundle(business_id, location_id, &locale)
        .await
        .map_err(|error| builder_error(error, "Failed to load public menu bundle"))?;
    let mut profile = bundle.profile;
    profile.draft_config_json = String::new();
    profile.custom_css = String::new();
    if !profile.is_published {
        profile.published_config_json = String::new();
        profile.published_custom_css = String::new();
    }
    Ok(json_response(
        StatusCode::OK,
        &dto::GetPublicMenuBundleResponse {
            profile: Some(Box::new(to_profile(profile))),
            banners: bundle.banners.into_iter().map(to_banner).collect(),
            branch_items: bundle
                .branch_items
                .into_iter()
                .map(to_branch_item)
                .collect(),
            currencies: bundle.currencies.into_iter().map(to_currency).collect(),
            translations: bundle
                .translations
                .into_iter()
                .map(to_translation)
                .collect(),
            stamp_cards: bundle.stamp_cards.into_iter().map(to_stamp_card).collect(),
            reviews: bundle.reviews.into_iter().map(to_review).collect(),
        },
    ))
}

async fn create_public_table_action(
    State(service): State<Arc<HubMenuService>>,
    request: Request,
) -> Result<Response, Response> {
    let req: dto::CreatePublicTableActionRequest = decode_body(request).await?;
    let mut violations = Vec::new();
    if req.business_id <= 0 {
        violations.push("business_id must be greater than 0".to_string());
    }
    if req.action_type.is_empty() {
        violations.push("action_type is required".to_string());
    }
    check(violations)?;
    let business_id = req.business_id;
    let action = TableAction {
        location_id: req.location_id.unwrap_or(0),
        table_id: req.table_id.unwrap_or(0),
        table_label: req.table_label.unwrap_or_default(),
        action_type: req.action_type,
        note: req.note.unwrap_or_default(),
        ..Default::default()
    };
    let action = service
        .create_public_table_action(business_id, action)
        .await
        .map_err(|error| builder_error(error, "Failed to submit table request"))?;
    Ok(json_response(
        StatusCode::OK,
        &dto::CreatePublicTableActionResponse {
            action: Some(Box::new(to_table_action(action))),
        },
    ))
}

async fn track_public_menu_events(
    State(service): State<Arc<HubMenuService>>,
    request: Request,
) -> Result<Response, Response> {
    let req: dto::TrackPublicMenuEventsRequest = decode_body(request).await?;
    let mut violations = Vec::new();
    if req.business_id <= 0 {
        violations.push("business_id must be greater than 0".to_string());
    }
    if req.events.is_empty() {
        violations.push("events must have at least 1 items".to_string());
    }
    for event in &req.events {
        if event.event_type.is_empty() {
            violations.push("events: event_type is required".to_string());
        }
    }
    check(violations)?;
    let business_id = req.business_id;
    let events = req
        .events
        .into_iter()
        .map(|event| crate::domain::MenuEventInput {
            location_id: event.location_id.unwrap_or(0),
            table_id: event.table_id.unwrap_or(0),
            session_id: event.session_id.unwrap_or_default(),
            event_type: event.event_type,
            item_id: event.item_id.unwrap_or(0),
            locale: event.locale.unwrap_or_default(),
            currency: event.currency.unwrap_or_default(),
        })
        .collect();
    let accepted = service
        .track_public_menu_events(business_id, events)
        .await
        .map_err(|error| builder_error(error, "Failed to record menu events"))?;
    Ok(json_response(
        StatusCode::OK,
        &dto::TrackPublicMenuEventsResponse { accepted },
    ))
}

async fn get_public_customer_stamps(
    State(service): State<Arc<HubMenuService>>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    let business_id = query_i64_or_zero(raw.as_deref(), "business_id")?;
    let phone = first_query_value(raw.as_deref(), "phone").unwrap_or_default();
    let mut violations = Vec::new();
    if business_id <= 0 {
        violations.push("business_id must be greater than 0".to_string());
    }
    if phone.is_empty() {
        violations.push("phone is required".to_string());
    }
    check(violations)?;
    let progress: Vec<CustomerStampProgress> = service
        .get_public_customer_stamps(business_id, &phone)
        .await
        .map_err(|error| builder_error(error, "Failed to load stamp progress"))?;
    Ok(json_response(
        StatusCode::OK,
        &dto::GetPublicCustomerStampsResponse {
            progress: progress
                .into_iter()
                .map(|item| dto::CustomerStampProgress {
                    stamp_card_id: item.stamp_card_id,
                    card_title: item.card_title,
                    stamps_count: item.stamps_count,
                    stamps_required: item.stamps_required,
                    rewards_unlocked: item.rewards_unlocked,
                    rewards_redeemed: item.rewards_redeemed,
                    reward_label: item.reward_label,
                })
                .collect(),
        },
    ))
}

async fn capture_public_menu_guest(
    State(service): State<Arc<HubMenuService>>,
    request: Request,
) -> Result<Response, Response> {
    let req: dto::CapturePublicMenuGuestRequest = decode_body(request).await?;
    check(if req.business_id <= 0 {
        vec!["business_id must be greater than 0".to_string()]
    } else {
        Vec::new()
    })?;
    let business_id = req.business_id;
    let location_id = req.location_id.unwrap_or(0);
    let name = req.name.unwrap_or_default();
    let phone = req.phone.unwrap_or_default();
    let email = req.email.unwrap_or_default();
    let notes = req.notes.unwrap_or_default();
    service
        .capture_public_menu_guest(
            business_id,
            location_id,
            &name,
            &phone,
            &email,
            &notes,
            req.consent,
            req.marketing_opt_in == Some(true),
        )
        .await
        .map_err(|error| builder_error(error, "Failed to save guest details"))?;
    Ok(json_response(
        StatusCode::OK,
        &dto::CapturePublicMenuGuestResponse { captured: true },
    ))
}

async fn list_menu_reviews(
    State(service): State<Arc<HubMenuService>>,
    Extension(user): Extension<AuthUser>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    let location_id = query_i64_or_zero(raw.as_deref(), "location_id")?;
    let status = first_query_value(raw.as_deref(), "status").unwrap_or_default();
    let business_id = require_menu_permission(&service, &user, "menu:branding:edit").await?;
    let reviews = service
        .list_menu_reviews(business_id, location_id, &status)
        .await
        .map_err(|error| builder_error(error, "Failed to list menu reviews"))?;
    Ok(json_response(
        StatusCode::OK,
        &dto::ListMenuReviewsResponse {
            reviews: reviews.into_iter().map(to_review).collect(),
        },
    ))
}

async fn update_menu_review_status(
    State(service): State<Arc<HubMenuService>>,
    Extension(user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
    request: Request,
) -> Result<Response, Response> {
    let mut req: dto::UpdateMenuReviewStatusRequest = decode_body(request).await?;
    req.id = parse_path_i64(&raw_id, "id")?;
    let mut violations = Vec::new();
    if req.id <= 0 {
        violations.push("id must be greater than 0".to_string());
    }
    if req.status.is_empty() {
        violations.push("status is required".to_string());
    }
    check(violations)?;
    let business_id = require_menu_permission(&service, &user, "menu:branding:edit").await?;
    service
        .update_menu_review_status(business_id, req.id, &req.status)
        .await
        .map_err(|error| builder_error(error, "Failed to update menu review"))?;
    Ok(json_response(
        StatusCode::OK,
        &dto::UpdateMenuReviewStatusResponse { success: true },
    ))
}

async fn delete_menu_review(
    State(service): State<Arc<HubMenuService>>,
    Extension(user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
) -> Result<Response, Response> {
    let id = parse_path_i64(&raw_id, "id")?;
    check(if id <= 0 {
        vec!["id must be greater than 0".to_string()]
    } else {
        Vec::new()
    })?;
    let business_id = require_menu_permission(&service, &user, "menu:branding:edit").await?;
    service
        .delete_menu_review(business_id, id)
        .await
        .map_err(|error| builder_error(error, "Failed to delete menu review"))?;
    Ok(json_response(
        StatusCode::OK,
        &dto::DeleteMenuReviewResponse { success: true },
    ))
}

async fn create_public_menu_review(
    State(service): State<Arc<HubMenuService>>,
    request: Request,
) -> Result<Response, Response> {
    let req: dto::CreatePublicMenuReviewRequest = decode_body(request).await?;
    let mut violations = Vec::new();
    if req.business_id <= 0 {
        violations.push("business_id must be greater than 0".to_string());
    }
    if req.rating < 1 {
        violations.push("rating must be greater than or equal to 1".to_string());
    }
    if req.rating > 5 {
        violations.push("rating must be less than or equal to 5".to_string());
    }
    if req.comment.is_empty() {
        violations.push("comment is required".to_string());
    }
    check(violations)?;
    let business_id = req.business_id;
    let review = MenuReview {
        location_id: req.location_id.unwrap_or(0),
        author_name: req.author_name.unwrap_or_default(),
        rating: req.rating,
        comment: req.comment,
        ..Default::default()
    };
    let review = service
        .create_public_menu_review(business_id, review)
        .await
        .map_err(|error| builder_error(error, "Failed to submit review"))?;
    Ok(json_response(
        StatusCode::OK,
        &dto::CreatePublicMenuReviewResponse {
            review: Some(Box::new(to_review(review))),
        },
    ))
}
