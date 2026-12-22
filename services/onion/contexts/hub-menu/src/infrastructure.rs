use std::sync::Arc;

use async_trait::async_trait;
use chrono::NaiveDateTime;
use onion_platform::backplane::Backplane;
use onion_platform::json::encode_go_json;
use sqlx::{MySql, MySqlConnection, MySqlPool, QueryBuilder, Row};
use voxie_contracts::contracts::pos::menu_item::v1::types::MenuItem;

use crate::application::{
    EventDispatcher, FeatureFlagChecker, GuestCapturer, HostResolver, MenuRepository,
    TenantValidator,
};
use crate::domain::{
    AnalyticsCount, AnalyticsSummary, Banner, BannerInput, BranchMenuItem, BranchPrepMinutes,
    CustomerStampProgress, MenuCurrency, MenuError, MenuEventInput, MenuPreset, MenuProfile,
    MenuReview, MenuTranslation, StampCard, TableAction,
};

/// Rows written by one statement, well under MySQL's 65,535 values.
const INSERT_BATCH: usize = 500;

impl From<sqlx::Error> for MenuError {
    fn from(error: sqlx::Error) -> Self {
        MenuError::storage(error.to_string())
    }
}

impl From<serde_json::Error> for MenuError {
    fn from(error: serde_json::Error) -> Self {
        MenuError::storage(error.to_string())
    }
}

fn optional_text(value: &str) -> Option<&str> {
    if value.is_empty() {
        None
    } else {
        Some(value)
    }
}

fn parse_json_vec<T: serde::de::DeserializeOwned>(raw: Option<String>) -> Vec<T> {
    raw.and_then(|value| serde_json::from_str::<Vec<T>>(&value).ok())
        .unwrap_or_default()
}

fn encode_json_array<T: serde::Serialize>(values: &[T]) -> Result<String, MenuError> {
    serde_json::to_string(values).map_err(MenuError::from)
}

fn parse_decimal(raw: Option<String>, fallback_if_nonpositive: f64) -> f64 {
    let value = raw.and_then(|text| text.parse::<f64>().ok()).unwrap_or(0.0);
    if !value.is_finite() || value <= 0.0 {
        fallback_if_nonpositive
    } else {
        value
    }
}

fn parse_plain_decimal(raw: Option<String>) -> f64 {
    raw.and_then(|text| text.parse::<f64>().ok())
        .filter(|value| value.is_finite())
        .unwrap_or(0.0)
}

#[derive(Clone)]
pub struct SqlMenuRepository {
    pool: MySqlPool,
}

impl SqlMenuRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }
}

fn banner_from_row(row: &sqlx::mysql::MySqlRow) -> Result<Banner, MenuError> {
    Ok(Banner {
        id: row.try_get("id")?,
        business_id: row.try_get("business_id")?,
        title: row.try_get("title")?,
        body: row.try_get("body")?,
        image_url: row.try_get("image_url")?,
        link_url: row.try_get("link_url")?,
        position: row.try_get("position")?,
        is_active: row.try_get("is_active")?,
        starts_at: row.try_get::<Option<NaiveDateTime>, _>("starts_at")?,
        ends_at: row.try_get::<Option<NaiveDateTime>, _>("ends_at")?,
        created_at: row.try_get::<Option<NaiveDateTime>, _>("created_at")?,
        updated_at: row.try_get::<Option<NaiveDateTime>, _>("updated_at")?,
    })
}

fn menu_profile_from_row(row: &sqlx::mysql::MySqlRow) -> Result<MenuProfile, MenuError> {
    let is_published: bool = row.try_get("is_published")?;
    let published_config_raw: Option<String> = row.try_get("published_config")?;
    let published_config_json = if is_published
        && published_config_raw
            .as_deref()
            .is_some_and(|value| !value.is_empty())
    {
        published_config_raw.unwrap_or_default()
    } else {
        String::new()
    };
    let enabled_locales: Vec<String> = parse_json_vec(row.try_get("enabled_locales")?);
    let enabled_locales = if enabled_locales.is_empty() {
        vec!["en".to_string()]
    } else {
        enabled_locales
    };
    let custom_css: Option<String> = row.try_get("custom_css")?;
    let published_custom_css: Option<String> = row.try_get("published_custom_css")?;
    Ok(MenuProfile {
        id: row.try_get("id")?,
        business_id: row.try_get("business_id")?,
        location_id: row.try_get("location_id")?,
        draft_config_json: row
            .try_get::<Option<String>, _>("draft_config")?
            .unwrap_or_default(),
        published_config_json,
        custom_css: custom_css.unwrap_or_default(),
        published_custom_css: published_custom_css.unwrap_or_default(),
        white_label_hide_badge: row.try_get("white_label_hide_badge")?,
        default_locale: row.try_get("default_locale")?,
        enabled_locales,
        default_currency: row.try_get("default_currency")?,
        is_published,
        published_at: row.try_get::<Option<NaiveDateTime>, _>("published_at")?,
        cloned_from_location_id: row
            .try_get::<Option<i64>, _>("cloned_from_location_id")?
            .unwrap_or(0),
        created_at: row.try_get::<Option<NaiveDateTime>, _>("created_at")?,
        updated_at: row.try_get::<Option<NaiveDateTime>, _>("updated_at")?,
    })
}

fn branch_item_from_row(row: &sqlx::mysql::MySqlRow) -> Result<BranchMenuItem, MenuError> {
    let price_override_raw: Option<String> = row.try_get("price_override")?;
    let has_price_override = price_override_raw.is_some();
    let price_override = price_override_raw
        .and_then(|value| value.parse::<f64>().ok())
        .unwrap_or(0.0);
    let prep_minutes: Option<i16> = row.try_get("prep_minutes")?;
    Ok(BranchMenuItem {
        id: row.try_get("id")?,
        business_id: row.try_get("business_id")?,
        location_id: row.try_get("location_id")?,
        menu_item_id: row.try_get("menu_item_id")?,
        is_visible: row.try_get("is_visible")?,
        has_price_override,
        price_override,
        display_order: row.try_get("display_order")?,
        featured_badge: row.try_get("featured_badge")?,
        dietary_tags: parse_json_vec(row.try_get("dietary_tags")?),
        allergens: parse_json_vec(row.try_get("allergens")?),
        calories: row.try_get::<Option<i32>, _>("calories")?.unwrap_or(0),
        media_urls: parse_json_vec(row.try_get("media_urls")?),
        upsell_item_ids: parse_json_vec(row.try_get("upsell_item_ids")?),
        prep_minutes: prep_minutes.map(i32::from),
        updated_at: row.try_get::<Option<NaiveDateTime>, _>("updated_at")?,
    })
}

fn stamp_card_from_row(row: &sqlx::mysql::MySqlRow) -> Result<StampCard, MenuError> {
    Ok(StampCard {
        id: row.try_get("id")?,
        business_id: row.try_get("business_id")?,
        location_id: row.try_get("location_id")?,
        title: row.try_get("title")?,
        description: row.try_get("description")?,
        stamps_required: row.try_get("stamps_required")?,
        reward_type: row.try_get("reward_type")?,
        reward_label: row.try_get("reward_label")?,
        reward_item_id: row
            .try_get::<Option<i64>, _>("reward_item_id")?
            .unwrap_or(0),
        reward_value: parse_plain_decimal(row.try_get("reward_value")?),
        qualifying_min_amount: parse_plain_decimal(row.try_get("qualifying_min_amount")?),
        is_active: row.try_get("is_active")?,
        created_at: row.try_get::<Option<NaiveDateTime>, _>("created_at")?,
        updated_at: row.try_get::<Option<NaiveDateTime>, _>("updated_at")?,
    })
}

fn table_action_from_row(row: &sqlx::mysql::MySqlRow) -> Result<TableAction, MenuError> {
    Ok(TableAction {
        id: row.try_get("id")?,
        business_id: row.try_get("business_id")?,
        location_id: row.try_get("location_id")?,
        table_id: row.try_get("table_id")?,
        table_label: row.try_get("table_label")?,
        action_type: row.try_get("action_type")?,
        status: row.try_get("status")?,
        note: row.try_get("note")?,
        created_at: row.try_get::<Option<NaiveDateTime>, _>("created_at")?,
        updated_at: row.try_get::<Option<NaiveDateTime>, _>("updated_at")?,
    })
}

fn review_from_row(row: &sqlx::mysql::MySqlRow) -> Result<MenuReview, MenuError> {
    Ok(MenuReview {
        id: row.try_get("id")?,
        business_id: row.try_get("business_id")?,
        location_id: row.try_get("location_id")?,
        author_name: row.try_get("author_name")?,
        rating: row.try_get("rating")?,
        comment: row.try_get("comment")?,
        status: row.try_get("status")?,
        created_at: row.try_get::<Option<NaiveDateTime>, _>("created_at")?,
        updated_at: row.try_get::<Option<NaiveDateTime>, _>("updated_at")?,
    })
}

fn stamp_reward_type(value: &str) -> &'static str {
    match value {
        "percent_discount" => "percent_discount",
        "fixed_discount" => "fixed_discount",
        _ => "free_item",
    }
}

struct RawBranchItem {
    location_id: i64,
    menu_item_id: i64,
    is_visible: bool,
    price_override: Option<String>,
    display_order: i32,
    featured_badge: Option<String>,
    dietary_tags: Option<String>,
    allergens: Option<String>,
    calories: Option<i32>,
    media_urls: Option<String>,
    upsell_item_ids: Option<String>,
    prep_minutes: Option<i16>,
}

async fn insert_branch_items(
    conn: &mut MySqlConnection,
    business_id: i64,
    items: &[RawBranchItem],
) -> Result<(), MenuError> {
    for items in items.chunks(INSERT_BATCH) {
        let mut query = QueryBuilder::<MySql>::new(
            "INSERT INTO hub_menu_branch_items (\
                business_id, location_id, menu_item_id, is_visible, price_override, display_order, \
                featured_badge, dietary_tags, allergens, calories, media_urls, upsell_item_ids, prep_minutes\
             ) ",
        );
        query.push_values(items, |mut row, item| {
            row.push_bind(business_id)
                .push_bind(item.location_id)
                .push_bind(item.menu_item_id)
                .push_bind(item.is_visible)
                .push_bind(item.price_override.as_deref())
                .push_bind(item.display_order)
                .push_bind(item.featured_badge.as_deref())
                .push_bind(item.dietary_tags.as_deref())
                .push_bind(item.allergens.as_deref())
                .push_bind(item.calories)
                .push_bind(item.media_urls.as_deref())
                .push_bind(item.upsell_item_ids.as_deref())
                .push_bind(item.prep_minutes);
        });
        query.push(
            " ON DUPLICATE KEY UPDATE \
                is_visible = VALUES(is_visible), price_override = VALUES(price_override), \
                display_order = VALUES(display_order), featured_badge = VALUES(featured_badge), \
                dietary_tags = VALUES(dietary_tags), allergens = VALUES(allergens), \
                calories = VALUES(calories), media_urls = VALUES(media_urls), \
                upsell_item_ids = VALUES(upsell_item_ids), prep_minutes = VALUES(prep_minutes), \
                updated_at = CURRENT_TIMESTAMP",
        );
        query.build().execute(&mut *conn).await?;
    }
    Ok(())
}

async fn insert_currency(
    conn: &mut MySqlConnection,
    currency: &MenuCurrency,
    exchange_rate_raw: &str,
) -> Result<(), MenuError> {
    if currency.is_default {
        sqlx::query(
            "UPDATE hub_menu_currencies SET is_default = 0, updated_at = CURRENT_TIMESTAMP \
             WHERE business_id = ? AND location_id = ?",
        )
        .bind(currency.business_id)
        .bind(currency.location_id)
        .execute(&mut *conn)
        .await?;
    }
    sqlx::query(
        "INSERT INTO hub_menu_currencies (\
            business_id, location_id, code, symbol, exchange_rate, decimal_places, \
            is_default, is_active, position\
         ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?) \
         ON DUPLICATE KEY UPDATE \
            symbol = VALUES(symbol), exchange_rate = VALUES(exchange_rate), \
            decimal_places = VALUES(decimal_places), is_default = VALUES(is_default), \
            is_active = VALUES(is_active), position = VALUES(position), \
            updated_at = CURRENT_TIMESTAMP",
    )
    .bind(currency.business_id)
    .bind(currency.location_id)
    .bind(&currency.code)
    .bind(&currency.symbol)
    .bind(exchange_rate_raw)
    .bind(currency.decimal_places)
    .bind(currency.is_default)
    .bind(currency.is_active)
    .bind(currency.position)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

async fn insert_translations(
    conn: &mut MySqlConnection,
    translations: &[MenuTranslation],
) -> Result<(), MenuError> {
    for translations in translations.chunks(INSERT_BATCH) {
        let mut query = QueryBuilder::<MySql>::new(
            "INSERT INTO hub_menu_translations (\
                business_id, location_id, entity_type, entity_id, locale, field, value, source\
             ) ",
        );
        query.push_values(translations, |mut row, translation| {
            let source = if translation.source == "ai" {
                "ai"
            } else {
                "manual"
            };
            row.push_bind(translation.business_id)
                .push_bind(translation.location_id)
                .push_bind(&translation.entity_type)
                .push_bind(&translation.entity_id)
                .push_bind(&translation.locale)
                .push_bind(&translation.field)
                .push_bind(&translation.value)
                .push_bind(source);
        });
        query.push(
            " ON DUPLICATE KEY UPDATE \
                value = VALUES(value), source = VALUES(source), updated_at = CURRENT_TIMESTAMP",
        );
        query.build().execute(&mut *conn).await?;
    }
    Ok(())
}

#[async_trait]
impl MenuRepository for SqlMenuRepository {
    async fn list_banners(&self, business_id: i64) -> Result<Vec<Banner>, MenuError> {
        let rows = sqlx::query(
            "SELECT id, business_id, title, COALESCE(body, '') AS body, \
                    COALESCE(image_url, '') AS image_url, COALESCE(link_url, '') AS link_url, \
                    position, is_active, CAST(starts_at AS DATETIME) AS starts_at, CAST(ends_at AS DATETIME) AS ends_at, CAST(created_at AS DATETIME) AS created_at, CAST(updated_at AS DATETIME) AS updated_at \
             FROM hub_menu_banners WHERE business_id = ? \
             ORDER BY position ASC, id ASC LIMIT 200",
        )
        .bind(business_id)
        .fetch_all(&self.pool)
        .await?;
        rows.iter().map(banner_from_row).collect()
    }

    async fn list_active_public_banners(&self, business_id: i64) -> Result<Vec<Banner>, MenuError> {
        let rows = sqlx::query(
            "SELECT id, business_id, title, COALESCE(body, '') AS body, \
                    COALESCE(image_url, '') AS image_url, COALESCE(link_url, '') AS link_url, \
                    position, is_active, CAST(starts_at AS DATETIME) AS starts_at, CAST(ends_at AS DATETIME) AS ends_at, CAST(created_at AS DATETIME) AS created_at, CAST(updated_at AS DATETIME) AS updated_at \
             FROM hub_menu_banners \
             WHERE business_id = ? AND is_active = 1 \
               AND (starts_at IS NULL OR starts_at <= CURRENT_TIMESTAMP) \
               AND (ends_at IS NULL OR ends_at >= CURRENT_TIMESTAMP) \
             ORDER BY position ASC, id ASC LIMIT 50",
        )
        .bind(business_id)
        .fetch_all(&self.pool)
        .await?;
        rows.iter().map(banner_from_row).collect()
    }

    async fn create_banner(&self, business_id: i64, input: &BannerInput) -> Result<i64, MenuError> {
        let result = sqlx::query(
            "INSERT INTO hub_menu_banners (\
                business_id, title, body, image_url, link_url, position, is_active, starts_at, ends_at\
             ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(business_id)
        .bind(&input.title)
        .bind(optional_text(&input.body))
        .bind(optional_text(&input.image_url))
        .bind(optional_text(&input.link_url))
        .bind(input.position)
        .bind(input.is_active)
        .bind(input.starts_at)
        .bind(input.ends_at)
        .execute(&self.pool)
        .await?;
        Ok(i64::try_from(result.last_insert_id()).unwrap_or_default())
    }

    async fn update_banner(
        &self,
        business_id: i64,
        id: i64,
        input: &BannerInput,
    ) -> Result<(), MenuError> {
        sqlx::query(
            "UPDATE hub_menu_banners SET \
                title = ?, body = ?, image_url = ?, link_url = ?, position = ?, \
                is_active = ?, starts_at = ?, ends_at = ?, updated_at = CURRENT_TIMESTAMP \
             WHERE business_id = ? AND id = ?",
        )
        .bind(&input.title)
        .bind(optional_text(&input.body))
        .bind(optional_text(&input.image_url))
        .bind(optional_text(&input.link_url))
        .bind(input.position)
        .bind(input.is_active)
        .bind(input.starts_at)
        .bind(input.ends_at)
        .bind(business_id)
        .bind(id)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn delete_banner(&self, business_id: i64, id: i64) -> Result<(), MenuError> {
        sqlx::query("DELETE FROM hub_menu_banners WHERE business_id = ? AND id = ?")
            .bind(business_id)
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    async fn get_banner(&self, business_id: i64, id: i64) -> Result<Banner, MenuError> {
        let row = sqlx::query(
            "SELECT id, business_id, title, COALESCE(body, '') AS body, \
                    COALESCE(image_url, '') AS image_url, COALESCE(link_url, '') AS link_url, \
                    position, is_active, CAST(starts_at AS DATETIME) AS starts_at, CAST(ends_at AS DATETIME) AS ends_at, CAST(created_at AS DATETIME) AS created_at, CAST(updated_at AS DATETIME) AS updated_at \
             FROM hub_menu_banners WHERE business_id = ? AND id = ? ORDER BY id ASC LIMIT 1",
        )
        .bind(business_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        match row {
            Some(row) => banner_from_row(&row),
            None => Err(MenuError::banner_not_found()),
        }
    }

    async fn list_menu(&self, business_id: i64) -> Result<Vec<MenuItem>, MenuError> {
        let row = sqlx::query(
            "SELECT CAST(items AS CHAR) AS items FROM hub_navigation_menus \
             WHERE business_id = ? ORDER BY business_id ASC LIMIT 1",
        )
        .bind(business_id)
        .fetch_optional(&self.pool)
        .await?;
        let Some(row) = row else {
            return Ok(Vec::new());
        };
        let raw: Option<String> = row.try_get("items")?;
        let raw = raw.unwrap_or_default();
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed == "null" {
            return Ok(Vec::new());
        }
        let items = serde_json::from_str::<Vec<MenuItem>>(trimmed)
            .map_err(|error| MenuError::storage(error.to_string()))?;
        Ok(items)
    }

    async fn update_menu(&self, business_id: i64, items: &[MenuItem]) -> Result<(), MenuError> {
        let mut encoded = encode_go_json(&items.to_vec())?;
        if encoded.last() == Some(&b'\n') {
            encoded.pop();
        }
        let encoded =
            String::from_utf8(encoded).map_err(|error| MenuError::storage(error.to_string()))?;
        sqlx::query(
            "INSERT INTO hub_navigation_menus (business_id, items) VALUES (?, ?) \
             ON DUPLICATE KEY UPDATE items = VALUES(items), updated_at = CURRENT_TIMESTAMP",
        )
        .bind(business_id)
        .bind(encoded)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn get_menu_profile(
        &self,
        business_id: i64,
        location_id: i64,
    ) -> Result<Option<MenuProfile>, MenuError> {
        let row = sqlx::query(
            "SELECT id, business_id, location_id, \
                    CAST(draft_config AS CHAR) AS draft_config, \
                    CAST(COALESCE(published_config, JSON_OBJECT()) AS CHAR) AS published_config, \
                    COALESCE(custom_css, '') AS custom_css, \
                    COALESCE(published_custom_css, '') AS published_custom_css, \
                    white_label_hide_badge, default_locale, \
                    CAST(enabled_locales AS CHAR) AS enabled_locales, \
                    default_currency, is_published, CAST(published_at AS DATETIME) AS published_at, cloned_from_location_id, \
                    CAST(created_at AS DATETIME) AS created_at, CAST(updated_at AS DATETIME) AS updated_at \
             FROM hub_menu_profiles WHERE business_id = ? AND location_id = ? LIMIT 1",
        )
        .bind(business_id)
        .bind(location_id)
        .fetch_optional(&self.pool)
        .await?;
        row.map(|row| menu_profile_from_row(&row)).transpose()
    }

    async fn upsert_menu_profile_draft(&self, profile: &MenuProfile) -> Result<(), MenuError> {
        let enabled_locales = encode_json_array(&profile.enabled_locales)?;
        let cloned_from = if profile.cloned_from_location_id > 0 {
            Some(profile.cloned_from_location_id)
        } else {
            None
        };
        sqlx::query(
            "INSERT INTO hub_menu_profiles (\
                business_id, location_id, draft_config, custom_css, white_label_hide_badge, \
                default_locale, enabled_locales, default_currency, cloned_from_location_id\
             ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?) \
             ON DUPLICATE KEY UPDATE \
                draft_config = VALUES(draft_config), custom_css = VALUES(custom_css), \
                white_label_hide_badge = VALUES(white_label_hide_badge), \
                default_locale = VALUES(default_locale), enabled_locales = VALUES(enabled_locales), \
                default_currency = VALUES(default_currency), \
                cloned_from_location_id = COALESCE(VALUES(cloned_from_location_id), cloned_from_location_id), \
                updated_at = CURRENT_TIMESTAMP",
        )
        .bind(profile.business_id)
        .bind(profile.location_id)
        .bind(&profile.draft_config_json)
        .bind(optional_text(&profile.custom_css))
        .bind(profile.white_label_hide_badge)
        .bind(&profile.default_locale)
        .bind(enabled_locales)
        .bind(&profile.default_currency)
        .bind(cloned_from)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn publish_menu_profile(
        &self,
        business_id: i64,
        location_id: i64,
    ) -> Result<(), MenuError> {
        sqlx::query(
            "UPDATE hub_menu_profiles SET \
                published_config = draft_config, \
                published_custom_css = custom_css, \
                is_published = 1, \
                published_at = CURRENT_TIMESTAMP, \
                updated_at = CURRENT_TIMESTAMP \
             WHERE business_id = ? AND location_id = ?",
        )
        .bind(business_id)
        .bind(location_id)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn clone_menu_profile(
        &self,
        business_id: i64,
        source_location_id: i64,
        target_location_id: i64,
        source_profile: &MenuProfile,
    ) -> Result<(), MenuError> {
        let mut tx = self.pool.begin().await?;
        let enabled_locales = encode_json_array(&source_profile.enabled_locales)?;
        sqlx::query(
            "INSERT INTO hub_menu_profiles (\
                business_id, location_id, draft_config, custom_css, white_label_hide_badge, \
                default_locale, enabled_locales, default_currency, cloned_from_location_id\
             ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?) \
             ON DUPLICATE KEY UPDATE \
                draft_config = VALUES(draft_config), custom_css = VALUES(custom_css), \
                white_label_hide_badge = VALUES(white_label_hide_badge), \
                default_locale = VALUES(default_locale), enabled_locales = VALUES(enabled_locales), \
                default_currency = VALUES(default_currency), \
                cloned_from_location_id = COALESCE(VALUES(cloned_from_location_id), cloned_from_location_id), \
                updated_at = CURRENT_TIMESTAMP",
        )
        .bind(business_id)
        .bind(target_location_id)
        .bind(&source_profile.draft_config_json)
        .bind(optional_text(&source_profile.custom_css))
        .bind(source_profile.white_label_hide_badge)
        .bind(&source_profile.default_locale)
        .bind(enabled_locales)
        .bind(&source_profile.default_currency)
        .bind(Some(source_location_id))
        .execute(&mut *tx)
        .await?;

        let source_items = sqlx::query(
            "SELECT location_id, menu_item_id, is_visible, \
                    CAST(price_override AS CHAR) AS price_override, display_order, \
                    featured_badge, CAST(dietary_tags AS CHAR) AS dietary_tags, \
                    CAST(allergens AS CHAR) AS allergens, calories, \
                    CAST(media_urls AS CHAR) AS media_urls, \
                    CAST(upsell_item_ids AS CHAR) AS upsell_item_ids, prep_minutes \
             FROM hub_menu_branch_items \
             WHERE business_id = ? AND location_id = ? \
             ORDER BY display_order ASC, id ASC LIMIT 1000",
        )
        .bind(business_id)
        .bind(source_location_id)
        .fetch_all(&mut *tx)
        .await?;
        sqlx::query("DELETE FROM hub_menu_branch_items WHERE business_id = ? AND location_id = ?")
            .bind(business_id)
            .bind(target_location_id)
            .execute(&mut *tx)
            .await?;
        let mut items = Vec::with_capacity(source_items.len());
        for row in source_items {
            let featured_badge: Option<String> = row.try_get("featured_badge")?;
            items.push(RawBranchItem {
                location_id: target_location_id,
                menu_item_id: row.try_get("menu_item_id")?,
                is_visible: row.try_get("is_visible")?,
                price_override: row.try_get("price_override")?,
                display_order: row.try_get("display_order")?,
                featured_badge: featured_badge.filter(|value| !value.is_empty()),
                dietary_tags: row.try_get("dietary_tags")?,
                allergens: row.try_get("allergens")?,
                calories: row.try_get::<Option<i32>, _>("calories")?,
                media_urls: row.try_get("media_urls")?,
                upsell_item_ids: row.try_get("upsell_item_ids")?,
                prep_minutes: row.try_get::<Option<i16>, _>("prep_minutes")?,
            });
        }
        insert_branch_items(&mut tx, business_id, &items).await?;

        let source_currencies = sqlx::query(
            "SELECT code, symbol, CAST(exchange_rate AS CHAR) AS exchange_rate, \
                    decimal_places, is_default, is_active, position \
             FROM hub_menu_currencies \
             WHERE business_id = ? AND location_id = ? \
             ORDER BY is_default DESC, position ASC, code ASC LIMIT 50",
        )
        .bind(business_id)
        .bind(source_location_id)
        .fetch_all(&mut *tx)
        .await?;
        sqlx::query("DELETE FROM hub_menu_currencies WHERE business_id = ? AND location_id = ?")
            .bind(business_id)
            .bind(target_location_id)
            .execute(&mut *tx)
            .await?;
        for row in source_currencies {
            let exchange_rate: Option<String> = row.try_get("exchange_rate")?;
            let exchange_rate = exchange_rate.unwrap_or_else(|| "1.000000".to_string());
            let currency = MenuCurrency {
                business_id,
                location_id: target_location_id,
                code: row.try_get("code")?,
                symbol: row.try_get("symbol")?,
                exchange_rate: 0.0,
                decimal_places: row.try_get("decimal_places")?,
                is_default: row.try_get("is_default")?,
                is_active: row.try_get("is_active")?,
                position: row.try_get("position")?,
                ..Default::default()
            };
            insert_currency(&mut *tx, &currency, &exchange_rate).await?;
        }

        let source_translations = sqlx::query(
            "SELECT entity_type, entity_id, locale, field, value, CAST(source AS CHAR) AS source \
             FROM hub_menu_translations \
             WHERE business_id = ? AND location_id = ? \
             ORDER BY entity_type ASC, entity_id ASC, locale ASC, field ASC LIMIT 5000",
        )
        .bind(business_id)
        .bind(source_location_id)
        .fetch_all(&mut *tx)
        .await?;
        sqlx::query("DELETE FROM hub_menu_translations WHERE business_id = ? AND location_id = ?")
            .bind(business_id)
            .bind(target_location_id)
            .execute(&mut *tx)
            .await?;
        let translations = source_translations
            .into_iter()
            .map(|row| {
                Ok(MenuTranslation {
                    business_id,
                    location_id: target_location_id,
                    entity_type: row.try_get("entity_type")?,
                    entity_id: row.try_get("entity_id")?,
                    locale: row.try_get("locale")?,
                    field: row.try_get("field")?,
                    value: row.try_get("value")?,
                    source: row.try_get("source")?,
                    ..Default::default()
                })
            })
            .collect::<Result<Vec<_>, sqlx::Error>>()?;
        insert_translations(&mut tx, &translations).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn list_menu_presets(&self, business_id: i64) -> Result<Vec<MenuPreset>, MenuError> {
        let rows = sqlx::query(
            "SELECT id, business_id, name, CAST(config AS CHAR) AS config, is_system, \
                    CAST(created_at AS DATETIME) AS created_at, CAST(updated_at AS DATETIME) AS updated_at \
             FROM hub_menu_presets WHERE business_id = ? ORDER BY id ASC LIMIT 100",
        )
        .bind(business_id)
        .fetch_all(&self.pool)
        .await?;
        let mut out = Vec::with_capacity(rows.len());
        for row in rows {
            out.push(MenuPreset {
                id: row.try_get("id")?,
                business_id: row.try_get("business_id")?,
                name: row.try_get("name")?,
                config_json: row
                    .try_get::<Option<String>, _>("config")?
                    .unwrap_or_default(),
                is_system: row.try_get("is_system")?,
                created_at: row.try_get::<Option<NaiveDateTime>, _>("created_at")?,
                updated_at: row.try_get::<Option<NaiveDateTime>, _>("updated_at")?,
            });
        }
        Ok(out)
    }

    async fn get_menu_preset(&self, business_id: i64, id: i64) -> Result<MenuPreset, MenuError> {
        let row = sqlx::query(
            "SELECT id, business_id, name, CAST(config AS CHAR) AS config, is_system, \
                    CAST(created_at AS DATETIME) AS created_at, CAST(updated_at AS DATETIME) AS updated_at \
             FROM hub_menu_presets WHERE business_id = ? AND id = ? LIMIT 1",
        )
        .bind(business_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        let Some(row) = row else {
            return Err(MenuError::preset_not_found());
        };
        Ok(MenuPreset {
            id: row.try_get("id")?,
            business_id: row.try_get("business_id")?,
            name: row.try_get("name")?,
            config_json: row
                .try_get::<Option<String>, _>("config")?
                .unwrap_or_default(),
            is_system: row.try_get("is_system")?,
            created_at: row.try_get::<Option<NaiveDateTime>, _>("created_at")?,
            updated_at: row.try_get::<Option<NaiveDateTime>, _>("updated_at")?,
        })
    }

    async fn create_menu_preset(
        &self,
        business_id: i64,
        name: &str,
        config_json: &str,
    ) -> Result<i64, MenuError> {
        let result = sqlx::query(
            "INSERT INTO hub_menu_presets (business_id, name, config, is_system) VALUES (?, ?, ?, ?)",
        )
        .bind(business_id)
        .bind(name)
        .bind(config_json)
        .bind(false)
        .execute(&self.pool)
        .await?;
        Ok(i64::try_from(result.last_insert_id()).unwrap_or_default())
    }

    async fn update_menu_preset(
        &self,
        business_id: i64,
        id: i64,
        name: &str,
        config_json: &str,
    ) -> Result<(), MenuError> {
        sqlx::query(
            "UPDATE hub_menu_presets SET name = ?, config = ?, updated_at = CURRENT_TIMESTAMP \
             WHERE business_id = ? AND id = ?",
        )
        .bind(name)
        .bind(config_json)
        .bind(business_id)
        .bind(id)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn delete_menu_preset(&self, business_id: i64, id: i64) -> Result<(), MenuError> {
        sqlx::query("DELETE FROM hub_menu_presets WHERE business_id = ? AND id = ?")
            .bind(business_id)
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    async fn list_branch_menu_items(
        &self,
        business_id: i64,
        location_id: i64,
    ) -> Result<Vec<BranchMenuItem>, MenuError> {
        let rows = sqlx::query(
            "SELECT id, business_id, location_id, menu_item_id, is_visible, \
                    CAST(price_override AS CHAR) AS price_override, display_order, \
                    COALESCE(featured_badge, '') AS featured_badge, \
                    CAST(dietary_tags AS CHAR) AS dietary_tags, \
                    CAST(allergens AS CHAR) AS allergens, calories, \
                    CAST(media_urls AS CHAR) AS media_urls, \
                    CAST(upsell_item_ids AS CHAR) AS upsell_item_ids, prep_minutes, \
                    CAST(updated_at AS DATETIME) AS updated_at \
             FROM hub_menu_branch_items \
             WHERE business_id = ? AND location_id = ? \
             ORDER BY display_order ASC, id ASC LIMIT 1000",
        )
        .bind(business_id)
        .bind(location_id)
        .fetch_all(&self.pool)
        .await?;
        rows.iter().map(branch_item_from_row).collect()
    }

    async fn upsert_branch_menu_item(&self, item: &BranchMenuItem) -> Result<(), MenuError> {
        let dietary_tags = encode_json_array(&item.dietary_tags)?;
        let allergens = encode_json_array(&item.allergens)?;
        let media_urls = encode_json_array(&item.media_urls)?;
        let upsell_item_ids = encode_json_array(&item.upsell_item_ids)?;
        let price_override = if item.has_price_override {
            Some(format!("{:.2}", item.price_override))
        } else {
            None
        };
        let calories = if item.calories > 0 {
            Some(item.calories)
        } else {
            None
        };
        let prep_minutes = item.prep_minutes.map(|value| value as i16);
        sqlx::query(
            "INSERT INTO hub_menu_branch_items (\
                business_id, location_id, menu_item_id, is_visible, price_override, display_order, \
                featured_badge, dietary_tags, allergens, calories, media_urls, upsell_item_ids, prep_minutes\
             ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?) \
             ON DUPLICATE KEY UPDATE \
                is_visible = VALUES(is_visible), price_override = VALUES(price_override), \
                display_order = VALUES(display_order), featured_badge = VALUES(featured_badge), \
                dietary_tags = VALUES(dietary_tags), allergens = VALUES(allergens), \
                calories = VALUES(calories), media_urls = VALUES(media_urls), \
                upsell_item_ids = VALUES(upsell_item_ids), prep_minutes = VALUES(prep_minutes), \
                updated_at = CURRENT_TIMESTAMP",
        )
        .bind(item.business_id)
        .bind(item.location_id)
        .bind(item.menu_item_id)
        .bind(item.is_visible)
        .bind(price_override)
        .bind(item.display_order)
        .bind(optional_text(&item.featured_badge))
        .bind(dietary_tags)
        .bind(allergens)
        .bind(calories)
        .bind(media_urls)
        .bind(upsell_item_ids)
        .bind(prep_minutes)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn list_branch_item_prep_minutes(
        &self,
        business_id: i64,
        location_id: i64,
        menu_item_ids: &[i64],
    ) -> Result<Vec<BranchPrepMinutes>, MenuError> {
        if menu_item_ids.is_empty() {
            return Ok(Vec::new());
        }
        let placeholders = vec!["?"; menu_item_ids.len()].join(",");
        let sql = format!(
            "SELECT location_id, menu_item_id, prep_minutes FROM hub_menu_branch_items \
             WHERE business_id = ? AND location_id IN (?, 0) AND prep_minutes IS NOT NULL \
               AND menu_item_id IN ({placeholders})"
        );
        let mut query = sqlx::query(&sql).bind(business_id).bind(location_id);
        for id in menu_item_ids {
            query = query.bind(*id);
        }
        let rows = query.fetch_all(&self.pool).await?;
        let mut out = Vec::with_capacity(rows.len());
        for row in rows {
            let prep_minutes: Option<i16> = row.try_get("prep_minutes")?;
            if let Some(prep_minutes) = prep_minutes {
                out.push(BranchPrepMinutes {
                    location_id: row.try_get("location_id")?,
                    menu_item_id: row.try_get("menu_item_id")?,
                    prep_minutes: i32::from(prep_minutes),
                });
            }
        }
        Ok(out)
    }

    async fn list_menu_translations(
        &self,
        business_id: i64,
        location_id: i64,
        locale: &str,
    ) -> Result<Vec<MenuTranslation>, MenuError> {
        let rows = sqlx::query(
            "SELECT id, business_id, location_id, entity_type, entity_id, locale, field, value, \
                    CAST(source AS CHAR) AS source, CAST(updated_at AS DATETIME) AS updated_at \
             FROM hub_menu_translations \
             WHERE business_id = ? AND location_id = ? AND (? = '' OR locale = ?) \
             ORDER BY entity_type ASC, entity_id ASC, locale ASC, field ASC LIMIT 5000",
        )
        .bind(business_id)
        .bind(location_id)
        .bind(locale)
        .bind(locale)
        .fetch_all(&self.pool)
        .await?;
        let mut out = Vec::with_capacity(rows.len());
        for row in rows {
            out.push(MenuTranslation {
                id: row.try_get("id")?,
                business_id: row.try_get("business_id")?,
                location_id: row.try_get("location_id")?,
                entity_type: row.try_get("entity_type")?,
                entity_id: row.try_get("entity_id")?,
                locale: row.try_get("locale")?,
                field: row.try_get("field")?,
                value: row.try_get("value")?,
                source: row.try_get("source")?,
                updated_at: row.try_get::<Option<NaiveDateTime>, _>("updated_at")?,
            });
        }
        Ok(out)
    }

    async fn upsert_menu_translations(
        &self,
        translations: &[MenuTranslation],
    ) -> Result<(), MenuError> {
        let mut conn = self.pool.acquire().await?;
        for batch in translations.chunks(INSERT_BATCH) {
            if insert_translations(&mut conn, batch).await.is_ok() {
                continue;
            }
            // One was refused. Keep those before it.
            for translation in batch {
                insert_translations(&mut conn, std::slice::from_ref(translation)).await?;
            }
        }
        Ok(())
    }

    async fn list_menu_currencies(
        &self,
        business_id: i64,
        location_id: i64,
    ) -> Result<Vec<MenuCurrency>, MenuError> {
        let rows = sqlx::query(
            "SELECT id, business_id, location_id, code, symbol, \
                    CAST(exchange_rate AS CHAR) AS exchange_rate, decimal_places, \
                    is_default, is_active, position \
             FROM hub_menu_currencies \
             WHERE business_id = ? AND location_id = ? \
             ORDER BY is_default DESC, position ASC, code ASC LIMIT 50",
        )
        .bind(business_id)
        .bind(location_id)
        .fetch_all(&self.pool)
        .await?;
        let mut out = Vec::with_capacity(rows.len());
        for row in rows {
            let exchange_rate = parse_decimal(row.try_get("exchange_rate")?, 1.0);
            out.push(MenuCurrency {
                id: row.try_get("id")?,
                business_id: row.try_get("business_id")?,
                location_id: row.try_get("location_id")?,
                code: row.try_get("code")?,
                symbol: row.try_get("symbol")?,
                exchange_rate,
                decimal_places: row.try_get("decimal_places")?,
                is_default: row.try_get("is_default")?,
                is_active: row.try_get("is_active")?,
                position: row.try_get("position")?,
            });
        }
        Ok(out)
    }

    async fn upsert_menu_currency(&self, currency: &MenuCurrency) -> Result<(), MenuError> {
        let mut tx = self.pool.begin().await?;
        let exchange_rate = format!("{:.6}", currency.exchange_rate);
        insert_currency(&mut *tx, currency, &exchange_rate).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn delete_menu_currency(
        &self,
        business_id: i64,
        location_id: i64,
        code: &str,
    ) -> Result<(), MenuError> {
        sqlx::query(
            "DELETE FROM hub_menu_currencies WHERE business_id = ? AND location_id = ? AND code = ?",
        )
        .bind(business_id)
        .bind(location_id)
        .bind(code)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn list_stamp_cards(
        &self,
        business_id: i64,
        location_id: i64,
    ) -> Result<Vec<StampCard>, MenuError> {
        let rows = sqlx::query(
            "SELECT id, business_id, location_id, title, COALESCE(description, '') AS description, \
                    stamps_required, CAST(reward_type AS CHAR) AS reward_type, reward_label, \
                    reward_item_id, CAST(reward_value AS CHAR) AS reward_value, \
                    CAST(qualifying_min_amount AS CHAR) AS qualifying_min_amount, \
                    is_active, CAST(created_at AS DATETIME) AS created_at, CAST(updated_at AS DATETIME) AS updated_at \
             FROM hub_menu_stamp_cards \
             WHERE business_id = ? AND (location_id = ? OR location_id = 0) \
             ORDER BY id ASC LIMIT 50",
        )
        .bind(business_id)
        .bind(location_id)
        .fetch_all(&self.pool)
        .await?;
        rows.iter().map(stamp_card_from_row).collect()
    }

    async fn get_stamp_card(&self, business_id: i64, id: i64) -> Result<StampCard, MenuError> {
        let row = sqlx::query(
            "SELECT id, business_id, location_id, title, COALESCE(description, '') AS description, \
                    stamps_required, CAST(reward_type AS CHAR) AS reward_type, reward_label, \
                    reward_item_id, CAST(reward_value AS CHAR) AS reward_value, \
                    CAST(qualifying_min_amount AS CHAR) AS qualifying_min_amount, \
                    is_active, CAST(created_at AS DATETIME) AS created_at, CAST(updated_at AS DATETIME) AS updated_at \
             FROM hub_menu_stamp_cards WHERE business_id = ? AND id = ? LIMIT 1",
        )
        .bind(business_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        match row {
            Some(row) => stamp_card_from_row(&row),
            None => Err(MenuError::stamp_not_found()),
        }
    }

    async fn create_stamp_card(&self, card: &StampCard) -> Result<i64, MenuError> {
        let reward_item_id = (card.reward_item_id > 0).then_some(card.reward_item_id);
        let result = sqlx::query(
            "INSERT INTO hub_menu_stamp_cards (\
                business_id, location_id, title, description, stamps_required, reward_type, \
                reward_label, reward_item_id, reward_value, qualifying_min_amount, is_active\
             ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(card.business_id)
        .bind(card.location_id)
        .bind(&card.title)
        .bind(optional_text(&card.description))
        .bind(card.stamps_required)
        .bind(stamp_reward_type(&card.reward_type))
        .bind(&card.reward_label)
        .bind(reward_item_id)
        .bind(format!("{:.2}", card.reward_value))
        .bind(format!("{:.2}", card.qualifying_min_amount))
        .bind(card.is_active)
        .execute(&self.pool)
        .await?;
        Ok(i64::try_from(result.last_insert_id()).unwrap_or_default())
    }

    async fn update_stamp_card(&self, card: &StampCard) -> Result<(), MenuError> {
        let reward_item_id = (card.reward_item_id > 0).then_some(card.reward_item_id);
        sqlx::query(
            "UPDATE hub_menu_stamp_cards SET \
                location_id = ?, title = ?, description = ?, stamps_required = ?, \
                reward_type = ?, reward_label = ?, reward_item_id = ?, reward_value = ?, \
                qualifying_min_amount = ?, is_active = ?, updated_at = CURRENT_TIMESTAMP \
             WHERE business_id = ? AND id = ?",
        )
        .bind(card.location_id)
        .bind(&card.title)
        .bind(optional_text(&card.description))
        .bind(card.stamps_required)
        .bind(stamp_reward_type(&card.reward_type))
        .bind(&card.reward_label)
        .bind(reward_item_id)
        .bind(format!("{:.2}", card.reward_value))
        .bind(format!("{:.2}", card.qualifying_min_amount))
        .bind(card.is_active)
        .bind(card.business_id)
        .bind(card.id)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn delete_stamp_card(&self, business_id: i64, id: i64) -> Result<(), MenuError> {
        sqlx::query("DELETE FROM hub_menu_stamp_cards WHERE business_id = ? AND id = ?")
            .bind(business_id)
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    async fn get_customer_stamp_progress(
        &self,
        business_id: i64,
        phone: &str,
    ) -> Result<Vec<CustomerStampProgress>, MenuError> {
        let rows = sqlx::query(
            "SELECT CAST(cs.stamp_card_id AS SIGNED) AS stamp_card_id, \
                    sc.title AS card_title, CAST(cs.stamps_count AS SIGNED) AS stamps_count, \
                    CAST(sc.stamps_required AS SIGNED) AS stamps_required, \
                    CAST(cs.rewards_unlocked AS SIGNED) AS rewards_unlocked, \
                    CAST(cs.rewards_redeemed AS SIGNED) AS rewards_redeemed, \
                    sc.reward_label \
             FROM hub_menu_customer_stamps cs \
             JOIN hub_menu_stamp_cards sc ON sc.id = cs.stamp_card_id AND sc.business_id = cs.business_id \
             WHERE cs.business_id = ? AND cs.customer_phone = ? AND sc.is_active = 1 \
             ORDER BY cs.id ASC",
        )
        .bind(business_id)
        .bind(phone)
        .fetch_all(&self.pool)
        .await?;
        let mut out = Vec::with_capacity(rows.len());
        for row in rows {
            out.push(CustomerStampProgress {
                stamp_card_id: row.try_get("stamp_card_id")?,
                card_title: row.try_get("card_title")?,
                stamps_count: row.try_get::<i64, _>("stamps_count")? as i32,
                stamps_required: row.try_get::<i64, _>("stamps_required")? as i32,
                rewards_unlocked: row.try_get::<i64, _>("rewards_unlocked")? as i32,
                rewards_redeemed: row.try_get::<i64, _>("rewards_redeemed")? as i32,
                reward_label: row.try_get("reward_label")?,
            });
        }
        Ok(out)
    }

    async fn create_table_action(&self, action: &TableAction) -> Result<i64, MenuError> {
        let result = sqlx::query(
            "INSERT INTO hub_menu_table_actions (\
                business_id, location_id, table_id, table_label, action_type, status, note\
             ) VALUES (?, ?, ?, ?, ?, 'open', ?)",
        )
        .bind(action.business_id)
        .bind(action.location_id)
        .bind(action.table_id)
        .bind(&action.table_label)
        .bind(&action.action_type)
        .bind(optional_text(&action.note))
        .execute(&self.pool)
        .await?;
        Ok(i64::try_from(result.last_insert_id()).unwrap_or_default())
    }

    async fn list_table_actions(
        &self,
        business_id: i64,
        location_id: i64,
        status: &str,
    ) -> Result<Vec<TableAction>, MenuError> {
        let rows = sqlx::query(
            "SELECT id, business_id, location_id, table_id, table_label, \
                    CAST(action_type AS CHAR) AS action_type, CAST(status AS CHAR) AS status, \
                    COALESCE(note, '') AS note, CAST(created_at AS DATETIME) AS created_at, CAST(updated_at AS DATETIME) AS updated_at \
             FROM hub_menu_table_actions \
             WHERE business_id = ? AND (? = 0 OR location_id = ?) AND (? = '' OR status = ?) \
             ORDER BY hub_menu_table_actions.created_at DESC LIMIT 200",
        )
        .bind(business_id)
        .bind(location_id)
        .bind(location_id)
        .bind(status)
        .bind(status)
        .fetch_all(&self.pool)
        .await?;
        rows.iter().map(table_action_from_row).collect()
    }

    async fn update_table_action_status(
        &self,
        business_id: i64,
        id: i64,
        status: &str,
    ) -> Result<(), MenuError> {
        sqlx::query(
            "UPDATE hub_menu_table_actions SET status = ?, updated_at = CURRENT_TIMESTAMP \
             WHERE business_id = ? AND id = ?",
        )
        .bind(status)
        .bind(business_id)
        .bind(id)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn insert_menu_events(
        &self,
        business_id: i64,
        events: &[MenuEventInput],
    ) -> Result<(), MenuError> {
        if events.is_empty() {
            return Ok(());
        }
        let mut insert = QueryBuilder::<MySql>::new(
            "INSERT INTO hub_menu_events (\
                business_id, location_id, table_id, session_id, event_type, item_id, locale, currency\
             ) ",
        );
        insert.push_values(events, |mut row, event| {
            row.push_bind(business_id)
                .push_bind(event.location_id)
                .push_bind(event.table_id)
                .push_bind(event.session_id.clone())
                .push_bind(event.event_type.clone())
                .push_bind((event.item_id > 0).then_some(event.item_id))
                .push_bind(optional_text(&event.locale))
                .push_bind(optional_text(&event.currency));
        });
        insert.build().execute(&self.pool).await?;
        Ok(())
    }

    async fn summarize_menu_events(
        &self,
        business_id: i64,
        location_id: i64,
        since: NaiveDateTime,
    ) -> Result<AnalyticsSummary, MenuError> {
        let rows = sqlx::query(
            "SELECT CAST(event_type AS CHAR) AS event_type, \
                    CAST(COUNT(*) AS SIGNED) AS total_count \
             FROM hub_menu_events \
             WHERE business_id = ? AND (? = 0 OR location_id = ?) AND created_at >= ? \
             GROUP BY event_type",
        )
        .bind(business_id)
        .bind(location_id)
        .bind(location_id)
        .bind(since)
        .fetch_all(&self.pool)
        .await?;
        let mut summary = AnalyticsSummary::default();
        for row in rows {
            let event_type: String = row.try_get("event_type")?;
            let count: i64 = row.try_get("total_count")?;
            summary.counts.push(AnalyticsCount {
                event_type: event_type.clone(),
                count,
            });
            match event_type.as_str() {
                "qr_scan" => summary.qr_scans = count,
                "menu_view" => summary.menu_views = count,
                "item_view" => summary.item_views = count,
                "add_to_cart" => summary.add_to_carts = count,
                "checkout_start" => summary.checkout_starts = count,
                "order_placed" => summary.orders_placed = count,
                _ => {}
            }
        }
        Ok(summary)
    }

    async fn create_menu_review(&self, review: &MenuReview) -> Result<i64, MenuError> {
        let result = sqlx::query(
            "INSERT INTO hub_menu_reviews (\
                business_id, location_id, author_name, rating, comment, status\
             ) VALUES (?, ?, ?, ?, ?, 'pending')",
        )
        .bind(review.business_id)
        .bind(review.location_id)
        .bind(&review.author_name)
        .bind(review.rating)
        .bind(&review.comment)
        .execute(&self.pool)
        .await?;
        Ok(i64::try_from(result.last_insert_id()).unwrap_or_default())
    }

    async fn list_menu_reviews(
        &self,
        business_id: i64,
        location_id: i64,
        status: &str,
    ) -> Result<Vec<MenuReview>, MenuError> {
        let rows = sqlx::query(
            "SELECT id, business_id, location_id, author_name, rating, comment, \
                    CAST(status AS CHAR) AS status, CAST(created_at AS DATETIME) AS created_at, CAST(updated_at AS DATETIME) AS updated_at \
             FROM hub_menu_reviews \
             WHERE business_id = ? AND (? = 0 OR location_id = ?) AND (? = '' OR status = ?) \
             ORDER BY hub_menu_reviews.created_at DESC, hub_menu_reviews.id DESC LIMIT 200",
        )
        .bind(business_id)
        .bind(location_id)
        .bind(location_id)
        .bind(status)
        .bind(status)
        .fetch_all(&self.pool)
        .await?;
        rows.iter().map(review_from_row).collect()
    }

    async fn list_approved_public_menu_reviews(
        &self,
        business_id: i64,
        location_id: i64,
    ) -> Result<Vec<MenuReview>, MenuError> {
        let rows = sqlx::query(
            "SELECT id, business_id, location_id, author_name, rating, comment, \
                    CAST(status AS CHAR) AS status, CAST(created_at AS DATETIME) AS created_at, CAST(updated_at AS DATETIME) AS updated_at \
             FROM hub_menu_reviews \
             WHERE business_id = ? AND (location_id = ? OR location_id = 0) AND status = 'approved' \
             ORDER BY hub_menu_reviews.created_at DESC, hub_menu_reviews.id DESC LIMIT 100",
        )
        .bind(business_id)
        .bind(location_id)
        .fetch_all(&self.pool)
        .await?;
        rows.iter().map(review_from_row).collect()
    }

    async fn update_menu_review_status(
        &self,
        business_id: i64,
        id: i64,
        status: &str,
    ) -> Result<(), MenuError> {
        sqlx::query(
            "UPDATE hub_menu_reviews SET status = ?, updated_at = CURRENT_TIMESTAMP \
             WHERE business_id = ? AND id = ?",
        )
        .bind(status)
        .bind(business_id)
        .bind(id)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn delete_menu_review(&self, business_id: i64, id: i64) -> Result<(), MenuError> {
        sqlx::query("DELETE FROM hub_menu_reviews WHERE business_id = ? AND id = ?")
            .bind(business_id)
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }
}

#[derive(Clone)]
pub struct SqlHostResolver {
    pool: MySqlPool,
}

impl SqlHostResolver {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }
}

fn is_reserved_platform_subdomain(sub: &str) -> bool {
    let normalized = sub.trim().to_ascii_lowercase();
    if matches!(
        normalized.as_str(),
        "" | "www"
            | "portal"
            | "pos"
            | "sso"
            | "auth"
            | "api"
            | "app"
            | "admin"
            | "docs"
            | "status"
            | "rennili"
            | "recruit"
            | "cdn"
            | "mail"
            | "static"
            | "assets"
    ) {
        return true;
    }
    let bytes = normalized.as_bytes();
    if bytes.len() > 63 {
        return true;
    }
    for (index, byte) in bytes.iter().enumerate() {
        let alpha_num = byte.is_ascii_lowercase() || byte.is_ascii_digit();
        if alpha_num {
            continue;
        }
        if *byte == b'-' && index > 0 && index < bytes.len() - 1 {
            continue;
        }
        return true;
    }
    false
}

#[async_trait]
impl HostResolver for SqlHostResolver {
    async fn resolve(&self, host: &str) -> Result<(i64, String, bool), String> {
        let business_id = sqlx::query_scalar::<_, i64>(
            "SELECT CAST(business_id AS SIGNED) FROM custom_domains \
             WHERE domain = ? AND status = 'verified' LIMIT 1",
        )
        .bind(host)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        if let Some(business_id) = business_id {
            let slug = sqlx::query_scalar::<_, Option<String>>(
                "SELECT slug FROM businesses WHERE id = ? LIMIT 1",
            )
            .bind(business_id)
            .fetch_optional(&self.pool)
            .await
            .ok()
            .flatten()
            .flatten()
            .unwrap_or_default();
            return Ok((business_id, slug.trim().to_string(), true));
        }
        if let Some(sub) = host.strip_suffix(".rtylr.com") {
            if !sub.is_empty() && !sub.contains('.') && !is_reserved_platform_subdomain(sub) {
                let found = sqlx::query_scalar::<_, i64>(
                    "SELECT CAST(id AS SIGNED) FROM businesses \
                     WHERE slug = ? AND is_active = TRUE LIMIT 1",
                )
                .bind(sub.trim().to_lowercase())
                .fetch_optional(&self.pool)
                .await
                .ok()
                .flatten();
                if let Some(id) = found {
                    if id > 0 {
                        return Ok((id, sub.to_string(), true));
                    }
                }
            }
        }
        Ok((0, String::new(), false))
    }
}

#[derive(Clone)]
pub struct SqlTenantValidator {
    pool: MySqlPool,
}

impl SqlTenantValidator {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl TenantValidator for SqlTenantValidator {
    async fn validate_location(&self, business_id: i64, location_id: i64) -> Result<(), String> {
        if location_id <= 0 {
            return Ok(());
        }
        let found = sqlx::query(
            "SELECT 1 FROM hr_locations WHERE id = ? AND business_id = ? \
             UNION ALL \
             SELECT 1 FROM pos_locations WHERE id = ? AND business_id = ? \
             LIMIT 1",
        )
        .bind(location_id)
        .bind(business_id)
        .bind(location_id)
        .bind(business_id)
        .fetch_optional(&self.pool)
        .await
        .is_ok_and(|row| row.is_some());
        if found {
            Ok(())
        } else {
            Err(format!(
                "location {location_id} does not belong to business"
            ))
        }
    }

    async fn validate_table(&self, business_id: i64, table_id: i64) -> Result<(), String> {
        if table_id <= 0 {
            return Ok(());
        }
        let found =
            sqlx::query("SELECT 1 FROM pos_tables WHERE id = ? AND business_id = ? LIMIT 1")
                .bind(table_id)
                .bind(business_id)
                .fetch_optional(&self.pool)
                .await
                .is_ok_and(|row| row.is_some());
        if found {
            Ok(())
        } else {
            Err(format!("table {table_id} does not belong to business"))
        }
    }

    async fn validate_menu_item(&self, business_id: i64, menu_item_id: i64) -> Result<(), String> {
        if menu_item_id <= 0 {
            return Ok(());
        }
        let found =
            sqlx::query("SELECT 1 FROM erp_products WHERE id = ? AND business_id = ? LIMIT 1")
                .bind(menu_item_id)
                .bind(business_id)
                .fetch_optional(&self.pool)
                .await
                .is_ok_and(|row| row.is_some());
        if found {
            Ok(())
        } else {
            Err(format!(
                "menu item {menu_item_id} does not belong to business"
            ))
        }
    }
}

#[derive(Clone)]
pub struct SqlFeatureFlagChecker {
    pool: MySqlPool,
}

impl SqlFeatureFlagChecker {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl FeatureFlagChecker for SqlFeatureFlagChecker {
    async fn is_enabled(&self, key: &str, default_value: bool) -> bool {
        let key = key.trim();
        if key.is_empty() {
            return default_value;
        }
        let row = sqlx::query(
            "SELECT CAST(enabled AS SIGNED) AS enabled, \
                    CAST(rollout_percentage AS SIGNED) AS rollout_percentage \
             FROM feature_flags WHERE feature_key = ? LIMIT 1",
        )
        .bind(key)
        .fetch_optional(&self.pool)
        .await;
        match row {
            Ok(Some(row)) => {
                let enabled = row.try_get::<i64, _>("enabled").unwrap_or(0) != 0;
                let rollout = row.try_get::<i64, _>("rollout_percentage").unwrap_or(0);
                enabled && rollout > 0
            }
            _ => default_value,
        }
    }
}

pub struct SqlGuestCapturer {
    pool: MySqlPool,
    backplane: Arc<Backplane>,
}

impl SqlGuestCapturer {
    pub fn new(pool: MySqlPool, backplane: Arc<Backplane>) -> Self {
        Self { pool, backplane }
    }
}

fn split_captured_name(name: &str, email: &str, phone: &str) -> (String, String) {
    let source = if name.is_empty() {
        if !email.is_empty() {
            email.split('@').next().unwrap_or_default()
        } else if !phone.is_empty() {
            phone
        } else {
            "Customer"
        }
    } else {
        name
    };
    let parts: Vec<&str> = source.split_whitespace().collect();
    match parts.len() {
        0 => ("Customer".to_string(), String::new()),
        1 => (parts[0].to_string(), String::new()),
        _ => (parts[0].to_string(), parts[1..].join(" ")),
    }
}

#[async_trait]
impl GuestCapturer for SqlGuestCapturer {
    async fn capture(
        &self,
        business_id: i64,
        _location_id: i64,
        name: &str,
        phone: &str,
        email: &str,
        _notes: &str,
    ) -> Result<(), String> {
        let name = name.trim();
        let email = email.trim().to_lowercase();
        let phone = phone.trim();
        if email.is_empty() && phone.is_empty() {
            return Ok(());
        }
        let (first_name, last_name) = split_captured_name(name, &email, phone);
        let total_spent = "0.00".to_string();
        let owner_id = sqlx::query_scalar::<_, i64>(
            "SELECT CAST(owner_id AS SIGNED) FROM businesses \
             WHERE id = ? AND is_active = TRUE LIMIT 1",
        )
        .bind(business_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        let Some(owner_id) = owner_id else {
            return Err("customer contact capture resolved an invalid business owner".to_string());
        };
        if owner_id <= 0 {
            return Err("customer contact capture resolved an invalid business owner".to_string());
        }
        let mut tx = self.pool.begin().await.map_err(|error| error.to_string())?;
        let existing = sqlx::query_scalar::<_, i64>(
            "SELECT CAST(id AS SIGNED) FROM crm_customers \
             WHERE business_id = ? AND \
               ((? <> '' AND LOWER(email) = LOWER(?)) OR (? <> '' AND phone = ?)) \
             ORDER BY CASE WHEN ? <> '' AND LOWER(email) = LOWER(?) THEN 0 ELSE 1 END \
             LIMIT 1",
        )
        .bind(business_id)
        .bind(&email)
        .bind(&email)
        .bind(phone)
        .bind(phone)
        .bind(&email)
        .bind(&email)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|error| error.to_string())?;
        let customer_id = if let Some(customer_id) = existing {
            let update_first = if name.is_empty() {
                ""
            } else {
                first_name.as_str()
            };
            let update_last = if name.is_empty() {
                None
            } else {
                optional_text(&last_name)
            };
            sqlx::query(
                "UPDATE crm_customers SET \
                    first_name = CASE WHEN ? <> '' THEN ? ELSE first_name END, \
                    last_name = CASE WHEN ? <> '' THEN ? ELSE last_name END, \
                    email = CASE WHEN ? <> '' THEN ? ELSE email END, \
                    phone = CASE WHEN ? <> '' THEN ? ELSE phone END, \
                    total_spent = total_spent + ?, \
                    visit_count = visit_count + ?, \
                    last_visit_at = COALESCE(?, last_visit_at), \
                    is_active = TRUE \
                 WHERE business_id = ? AND id = ?",
            )
            .bind(update_first)
            .bind(update_first)
            .bind(update_last)
            .bind(update_last)
            .bind(&email)
            .bind(&email)
            .bind(phone)
            .bind(phone)
            .bind(&total_spent)
            .bind(0i32)
            .bind(Option::<NaiveDateTime>::None)
            .bind(business_id)
            .bind(customer_id)
            .execute(&mut *tx)
            .await
            .map_err(|error| error.to_string())?;
            customer_id
        } else {
            let result = sqlx::query(
                "INSERT INTO crm_customers (\
                    owner_id, business_id, first_name, last_name, email, phone, total_spent, \
                    visit_count, last_visit_at, loyalty_tier, tags, is_active\
                 ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, 'bronze', JSON_ARRAY(), TRUE)",
            )
            .bind(owner_id)
            .bind(business_id)
            .bind(&first_name)
            .bind(optional_text(&last_name))
            .bind(optional_text(&email))
            .bind(optional_text(phone))
            .bind(&total_spent)
            .bind(0i32)
            .bind(Option::<NaiveDateTime>::None)
            .execute(&mut *tx)
            .await
            .map_err(|error| error.to_string())?;
            i64::try_from(result.last_insert_id()).unwrap_or_default()
        };
        tx.commit().await.map_err(|error| error.to_string())?;
        if customer_id > 0 {
            self.backplane
                .invalidate(&[
                    format!("cache:customer:{business_id}:*"),
                    format!("crm:dashboard:{business_id}|domain=v2"),
                ])
                .await;
        }
        Ok(())
    }
}

pub struct WebhookEventDispatcher {
    pool: MySqlPool,
}

impl WebhookEventDispatcher {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl EventDispatcher for WebhookEventDispatcher {
    async fn dispatch(
        &self,
        business_id: i64,
        event_type: &str,
        _payload: serde_json::Value,
    ) -> Result<(), String> {
        let webhook_ids = sqlx::query_scalar::<_, i64>(
            "SELECT CAST(id AS SIGNED) FROM hub_webhooks \
             WHERE business_id = ? AND is_active = TRUE \
               AND JSON_CONTAINS(events, JSON_QUOTE(?))",
        )
        .bind(business_id)
        .bind(event_type)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        if webhook_ids.is_empty() {
            return Ok(());
        }
        let mut insert = QueryBuilder::<MySql>::new(
            "INSERT INTO webhook_deliveries (business_id, webhook_id, event_id) ",
        );
        insert.push_values(webhook_ids, |mut row, webhook_id| {
            row.push_bind(business_id).push_bind(webhook_id).push("0");
        });
        insert
            .push(" ON DUPLICATE KEY UPDATE id = id")
            .build()
            .execute(&self.pool)
            .await
            .map_err(|error| error.to_string())?;
        Ok(())
    }
}
