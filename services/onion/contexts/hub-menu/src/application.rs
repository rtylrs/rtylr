use std::collections::HashSet;
use std::sync::Arc;

use async_trait::async_trait;
use chrono::{Duration, NaiveDateTime, Utc};
use onion_platform::backplane::Backplane;
use onion_platform::tenant::TenantResolver;
use voxie_contracts::contracts::pos::menu_item::v1::types::MenuItem;

use crate::domain::{
    default_draft_config_json, is_crm_capture_enabled, is_loyalty_stamps_enabled,
    is_reviews_page_enabled, normalize_locale, normalize_locales, normalize_public_host,
    sanitize_custom_css, translation_key, truncate_bytes, AnalyticsSummary, Banner, BannerInput,
    BranchMenuItem, BranchPrepMinutes, CustomerStampProgress, MenuCurrency, MenuError,
    MenuErrorClass, MenuEventInput, MenuPreset, MenuProfile, MenuReview, MenuTranslation,
    PublicHostResolution, PublicMenuBundle, SaveMenuProfileDraftInput, StampCard, TableAction,
    TranslationSourceEntry, MAX_PREP_MINUTES,
};

const MAX_BANNER_TITLE_LENGTH: usize = 255;
const MAX_BANNER_BODY_LENGTH: usize = 2000;
const MAX_BANNER_URL_LENGTH: usize = 2048;

#[async_trait]
pub trait MenuRepository: Send + Sync {
    async fn list_banners(&self, business_id: i64) -> Result<Vec<Banner>, MenuError>;
    async fn list_active_public_banners(&self, business_id: i64) -> Result<Vec<Banner>, MenuError>;
    async fn create_banner(&self, business_id: i64, input: &BannerInput) -> Result<i64, MenuError>;
    async fn update_banner(
        &self,
        business_id: i64,
        id: i64,
        input: &BannerInput,
    ) -> Result<(), MenuError>;
    async fn delete_banner(&self, business_id: i64, id: i64) -> Result<(), MenuError>;
    async fn get_banner(&self, business_id: i64, id: i64) -> Result<Banner, MenuError>;

    async fn list_menu(&self, business_id: i64) -> Result<Vec<MenuItem>, MenuError>;
    async fn update_menu(&self, business_id: i64, items: &[MenuItem]) -> Result<(), MenuError>;

    async fn get_menu_profile(
        &self,
        business_id: i64,
        location_id: i64,
    ) -> Result<Option<MenuProfile>, MenuError>;
    async fn upsert_menu_profile_draft(&self, profile: &MenuProfile) -> Result<(), MenuError>;
    async fn publish_menu_profile(
        &self,
        business_id: i64,
        location_id: i64,
    ) -> Result<(), MenuError>;
    async fn clone_menu_profile(
        &self,
        business_id: i64,
        source_location_id: i64,
        target_location_id: i64,
        source_profile: &MenuProfile,
    ) -> Result<(), MenuError>;

    async fn list_menu_presets(&self, business_id: i64) -> Result<Vec<MenuPreset>, MenuError>;
    async fn get_menu_preset(&self, business_id: i64, id: i64) -> Result<MenuPreset, MenuError>;
    async fn create_menu_preset(
        &self,
        business_id: i64,
        name: &str,
        config_json: &str,
    ) -> Result<i64, MenuError>;
    async fn update_menu_preset(
        &self,
        business_id: i64,
        id: i64,
        name: &str,
        config_json: &str,
    ) -> Result<(), MenuError>;
    async fn delete_menu_preset(&self, business_id: i64, id: i64) -> Result<(), MenuError>;

    async fn list_branch_menu_items(
        &self,
        business_id: i64,
        location_id: i64,
    ) -> Result<Vec<BranchMenuItem>, MenuError>;
    async fn upsert_branch_menu_item(&self, item: &BranchMenuItem) -> Result<(), MenuError>;
    async fn list_branch_item_prep_minutes(
        &self,
        business_id: i64,
        location_id: i64,
        menu_item_ids: &[i64],
    ) -> Result<Vec<BranchPrepMinutes>, MenuError>;

    async fn list_menu_translations(
        &self,
        business_id: i64,
        location_id: i64,
        locale: &str,
    ) -> Result<Vec<MenuTranslation>, MenuError>;
    async fn upsert_menu_translations(
        &self,
        translations: &[MenuTranslation],
    ) -> Result<(), MenuError>;

    async fn list_menu_currencies(
        &self,
        business_id: i64,
        location_id: i64,
    ) -> Result<Vec<MenuCurrency>, MenuError>;
    async fn upsert_menu_currency(&self, currency: &MenuCurrency) -> Result<(), MenuError>;
    async fn delete_menu_currency(
        &self,
        business_id: i64,
        location_id: i64,
        code: &str,
    ) -> Result<(), MenuError>;

    async fn list_stamp_cards(
        &self,
        business_id: i64,
        location_id: i64,
    ) -> Result<Vec<StampCard>, MenuError>;
    async fn get_stamp_card(&self, business_id: i64, id: i64) -> Result<StampCard, MenuError>;
    async fn create_stamp_card(&self, card: &StampCard) -> Result<i64, MenuError>;
    async fn update_stamp_card(&self, card: &StampCard) -> Result<(), MenuError>;
    async fn delete_stamp_card(&self, business_id: i64, id: i64) -> Result<(), MenuError>;
    async fn get_customer_stamp_progress(
        &self,
        business_id: i64,
        phone: &str,
    ) -> Result<Vec<CustomerStampProgress>, MenuError>;

    async fn create_table_action(&self, action: &TableAction) -> Result<i64, MenuError>;
    async fn list_table_actions(
        &self,
        business_id: i64,
        location_id: i64,
        status: &str,
    ) -> Result<Vec<TableAction>, MenuError>;
    async fn update_table_action_status(
        &self,
        business_id: i64,
        id: i64,
        status: &str,
    ) -> Result<(), MenuError>;

    async fn insert_menu_events(
        &self,
        business_id: i64,
        events: &[MenuEventInput],
    ) -> Result<(), MenuError>;
    async fn summarize_menu_events(
        &self,
        business_id: i64,
        location_id: i64,
        since: NaiveDateTime,
    ) -> Result<AnalyticsSummary, MenuError>;

    async fn create_menu_review(&self, review: &MenuReview) -> Result<i64, MenuError>;
    async fn list_menu_reviews(
        &self,
        business_id: i64,
        location_id: i64,
        status: &str,
    ) -> Result<Vec<MenuReview>, MenuError>;
    async fn list_approved_public_menu_reviews(
        &self,
        business_id: i64,
        location_id: i64,
    ) -> Result<Vec<MenuReview>, MenuError>;
    async fn update_menu_review_status(
        &self,
        business_id: i64,
        id: i64,
        status: &str,
    ) -> Result<(), MenuError>;
    async fn delete_menu_review(&self, business_id: i64, id: i64) -> Result<(), MenuError>;
}

#[async_trait]
pub trait HostResolver: Send + Sync {
    async fn resolve(&self, host: &str) -> Result<(i64, String, bool), String>;
}

#[async_trait]
pub trait EventDispatcher: Send + Sync {
    async fn dispatch(
        &self,
        business_id: i64,
        event_type: &str,
        payload: serde_json::Value,
    ) -> Result<(), String>;
}

#[async_trait]
pub trait AITranslator: Send + Sync {
    async fn translate(
        &self,
        target_locale: &str,
        inputs: Vec<String>,
    ) -> Result<Vec<String>, String>;
}

#[async_trait]
pub trait FeatureFlagChecker: Send + Sync {
    async fn is_enabled(&self, key: &str, default_value: bool) -> bool;
}

#[async_trait]
pub trait GuestCapturer: Send + Sync {
    async fn capture(
        &self,
        business_id: i64,
        location_id: i64,
        name: &str,
        phone: &str,
        email: &str,
        notes: &str,
        marketing_opt_in: bool,
    ) -> Result<(), String>;
}

#[async_trait]
pub trait TenantValidator: Send + Sync {
    async fn validate_location(&self, business_id: i64, location_id: i64) -> Result<(), String>;
    async fn validate_table(&self, business_id: i64, table_id: i64) -> Result<(), String>;
    async fn validate_menu_item(&self, business_id: i64, menu_item_id: i64) -> Result<(), String>;
}

/// Trims and checks a translation before it is stored.
fn clean_translation(
    business_id: i64,
    mut translation: MenuTranslation,
) -> Result<MenuTranslation, MenuError> {
    translation.entity_type = translation.entity_type.trim().to_lowercase();
    translation.entity_id = translation.entity_id.trim().to_string();
    translation.locale = normalize_locale(&translation.locale);
    translation.field = translation.field.trim().to_lowercase();
    translation.value = translation.value.trim().to_string();
    translation.location_id = translation.location_id.max(0);
    if translation.entity_type.is_empty()
        || translation.entity_id.is_empty()
        || translation.locale.is_empty()
        || translation.field.is_empty()
        || translation.value.is_empty()
    {
        return Err(MenuError::translation_invalid(
            "entity_type, entity_id, locale, field, and value are required",
        ));
    }
    if translation.source != "ai" {
        translation.source = "manual".to_string();
    }
    translation.business_id = business_id;
    Ok(translation)
}

pub struct HubMenuService {
    repo: Arc<dyn MenuRepository>,
    tenant: Arc<dyn TenantResolver>,
    backplane: Arc<Backplane>,
    host_resolver: Option<Arc<dyn HostResolver>>,
    event_dispatcher: Option<Arc<dyn EventDispatcher>>,
    translator: Option<Arc<dyn AITranslator>>,
    tenant_validator: Option<Arc<dyn TenantValidator>>,
    feature_flag_checker: Option<Arc<dyn FeatureFlagChecker>>,
    guest_capturer: Option<Arc<dyn GuestCapturer>>,
}

impl HubMenuService {
    pub fn new(
        repo: Arc<dyn MenuRepository>,
        tenant: Arc<dyn TenantResolver>,
        backplane: Arc<Backplane>,
    ) -> Self {
        Self {
            repo,
            tenant,
            backplane,
            host_resolver: None,
            event_dispatcher: None,
            translator: None,
            tenant_validator: None,
            feature_flag_checker: None,
            guest_capturer: None,
        }
    }

    pub fn with_host_resolver(mut self, resolver: Arc<dyn HostResolver>) -> Self {
        self.host_resolver = Some(resolver);
        self
    }

    pub fn with_event_dispatcher(mut self, dispatcher: Arc<dyn EventDispatcher>) -> Self {
        self.event_dispatcher = Some(dispatcher);
        self
    }

    pub fn with_translator(mut self, translator: Arc<dyn AITranslator>) -> Self {
        self.translator = Some(translator);
        self
    }

    pub fn with_tenant_validator(mut self, validator: Arc<dyn TenantValidator>) -> Self {
        self.tenant_validator = Some(validator);
        self
    }

    pub fn with_feature_flag_checker(mut self, checker: Arc<dyn FeatureFlagChecker>) -> Self {
        self.feature_flag_checker = Some(checker);
        self
    }

    pub fn with_guest_capturer(mut self, capturer: Arc<dyn GuestCapturer>) -> Self {
        self.guest_capturer = Some(capturer);
        self
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    async fn feature_enabled(&self, key: &str) -> bool {
        match &self.feature_flag_checker {
            Some(checker) => checker.is_enabled(key, true).await,
            None => true,
        }
    }

    async fn validate_location(&self, business_id: i64, location_id: i64) -> Result<(), MenuError> {
        if location_id <= 0 {
            return Ok(());
        }
        let Some(validator) = &self.tenant_validator else {
            return Ok(());
        };
        match validator.validate_location(business_id, location_id).await {
            Ok(()) => Ok(()),
            Err(detail) => Err(MenuError::profile_invalid(detail)),
        }
    }

    async fn validate_table(&self, business_id: i64, table_id: i64) -> Result<(), MenuError> {
        if table_id <= 0 {
            return Ok(());
        }
        let Some(validator) = &self.tenant_validator else {
            return Ok(());
        };
        match validator.validate_table(business_id, table_id).await {
            Ok(()) => Ok(()),
            Err(detail) => Err(MenuError::table_invalid(detail)),
        }
    }

    async fn validate_menu_item(
        &self,
        business_id: i64,
        menu_item_id: i64,
    ) -> Result<(), MenuError> {
        if menu_item_id <= 0 {
            return Ok(());
        }
        let Some(validator) = &self.tenant_validator else {
            return Ok(());
        };
        match validator
            .validate_menu_item(business_id, menu_item_id)
            .await
        {
            Ok(()) => Ok(()),
            Err(detail) => Err(MenuError::branch_invalid(detail)),
        }
    }

    async fn invalidate_public_menu_cache(&self, business_id: i64) {
        if business_id <= 0 {
            return;
        }
        self.backplane
            .invalidate(&[format!("cache:menu:{business_id}:*")])
            .await;
    }

    async fn emit_event(&self, business_id: i64, event_type: &str, payload: serde_json::Value) {
        if let Some(dispatcher) = &self.event_dispatcher {
            let _ = dispatcher.dispatch(business_id, event_type, payload).await;
        }
    }

    pub async fn list_banners(&self, business_id: i64) -> Result<Vec<Banner>, MenuError> {
        self.repo.list_banners(business_id).await
    }

    pub async fn list_menu(&self, business_id: i64) -> Result<Vec<MenuItem>, MenuError> {
        self.repo.list_menu(business_id).await
    }

    pub async fn update_menu(&self, business_id: i64, items: &[MenuItem]) -> Result<(), MenuError> {
        if items.is_empty() {
            return Err(MenuError::invalid_menu_items(
                "at least one menu item is required",
            ));
        }
        self.repo.update_menu(business_id, items).await?;
        self.invalidate_public_menu_cache(business_id).await;
        Ok(())
    }

    pub async fn create_banner(
        &self,
        business_id: i64,
        input: BannerInput,
    ) -> Result<Banner, MenuError> {
        let normalized = normalize_banner_input(input)?;
        let id = self.repo.create_banner(business_id, &normalized).await?;
        self.invalidate_public_menu_cache(business_id).await;
        self.repo.get_banner(business_id, id).await
    }

    pub async fn update_banner(
        &self,
        business_id: i64,
        id: i64,
        input: BannerInput,
    ) -> Result<Banner, MenuError> {
        if id <= 0 {
            return Err(MenuError::banner_not_found());
        }
        let normalized = normalize_banner_input(input)?;
        self.repo
            .update_banner(business_id, id, &normalized)
            .await?;
        self.invalidate_public_menu_cache(business_id).await;
        self.repo.get_banner(business_id, id).await
    }

    pub async fn delete_banner(&self, business_id: i64, id: i64) -> Result<(), MenuError> {
        if id <= 0 {
            return Err(MenuError::banner_not_found());
        }
        self.repo.delete_banner(business_id, id).await?;
        self.invalidate_public_menu_cache(business_id).await;
        Ok(())
    }

    pub async fn get_menu_profile(
        &self,
        business_id: i64,
        location_id: i64,
    ) -> Result<MenuProfile, MenuError> {
        let location_id = if location_id < 0 { 0 } else { location_id };
        match self.repo.get_menu_profile(business_id, location_id).await? {
            Some(profile) => Ok(profile),
            None => Ok(default_menu_profile(business_id, location_id)),
        }
    }

    pub async fn save_menu_profile_draft(
        &self,
        business_id: i64,
        input: SaveMenuProfileDraftInput,
    ) -> Result<MenuProfile, MenuError> {
        if input.location_id < 0 {
            return Err(MenuError::profile_invalid(
                "location_id must be non-negative",
            ));
        }
        self.validate_location(business_id, input.location_id)
            .await?;
        let trimmed_json = input.draft_config_json.trim();
        if trimmed_json.is_empty()
            || serde_json::from_str::<serde_json::Value>(trimmed_json).is_err()
        {
            return Err(MenuError::profile_invalid(
                "draft_config_json must be valid JSON",
            ));
        }
        let mut current = match self
            .repo
            .get_menu_profile(business_id, input.location_id)
            .await?
        {
            Some(profile) => profile,
            None => default_menu_profile(business_id, input.location_id),
        };
        current.draft_config_json = trimmed_json.to_string();
        if let Some(custom_css) = input.custom_css {
            current.custom_css = sanitize_custom_css(&custom_css)?;
        }
        current.white_label_hide_badge = false;
        if let Some(default_locale) = input.default_locale {
            let locale = normalize_locale(&default_locale);
            if locale.is_empty() {
                return Err(MenuError::profile_invalid("invalid default_locale"));
            }
            current.default_locale = locale;
        }
        if !input.enabled_locales.is_empty() {
            current.enabled_locales =
                normalize_locales(&input.enabled_locales, &current.default_locale);
        }
        if let Some(default_currency) = input.default_currency {
            let code = default_currency.trim().to_uppercase();
            if code.len() < 2 || code.len() > 12 {
                return Err(MenuError::profile_invalid("invalid default_currency"));
            }
            current.default_currency = code;
        }
        self.repo.upsert_menu_profile_draft(&current).await?;
        self.get_menu_profile(business_id, input.location_id).await
    }

    pub async fn publish_menu_profile(
        &self,
        business_id: i64,
        location_id: i64,
    ) -> Result<MenuProfile, MenuError> {
        let location_id = if location_id < 0 { 0 } else { location_id };
        self.validate_location(business_id, location_id).await?;
        let found = self.repo.get_menu_profile(business_id, location_id).await?;
        if found.is_none() {
            let profile = default_menu_profile(business_id, location_id);
            self.repo.upsert_menu_profile_draft(&profile).await?;
        }
        self.repo
            .publish_menu_profile(business_id, location_id)
            .await?;
        self.invalidate_public_menu_cache(business_id).await;
        let published = self.get_menu_profile(business_id, location_id).await?;
        self.emit_event(
            business_id,
            "menu.profile.published",
            serde_json::json!({
                "business_id": business_id,
                "location_id": location_id,
                "published_at": published.published_at.map(|time| time.format("%Y-%m-%dT%H:%M:%SZ").to_string()).unwrap_or_default(),
            }),
        )
        .await;
        Ok(published)
    }

    pub async fn clone_menu_profile(
        &self,
        business_id: i64,
        source_location_id: i64,
        target_location_id: i64,
    ) -> Result<MenuProfile, MenuError> {
        if source_location_id < 0 || target_location_id < 0 {
            return Err(MenuError::profile_invalid(
                "location ids must be non-negative",
            ));
        }
        if source_location_id == target_location_id {
            return Err(MenuError::profile_invalid(
                "source and target locations must differ",
            ));
        }
        self.validate_location(business_id, source_location_id)
            .await?;
        self.validate_location(business_id, target_location_id)
            .await?;
        let source_profile = self
            .get_menu_profile(business_id, source_location_id)
            .await?;
        self.repo
            .clone_menu_profile(
                business_id,
                source_location_id,
                target_location_id,
                &source_profile,
            )
            .await?;
        self.invalidate_public_menu_cache(business_id).await;
        self.get_menu_profile(business_id, target_location_id).await
    }

    pub async fn list_menu_presets(&self, business_id: i64) -> Result<Vec<MenuPreset>, MenuError> {
        self.repo.list_menu_presets(business_id).await
    }

    pub async fn create_menu_preset(
        &self,
        business_id: i64,
        name: &str,
        config_json: &str,
    ) -> Result<MenuPreset, MenuError> {
        let name = name.trim();
        let config_json = config_json.trim();
        if name.is_empty() || name.len() > 120 {
            return Err(MenuError::preset_invalid("name must be 1-120 characters"));
        }
        if config_json.is_empty() || serde_json::from_str::<serde_json::Value>(config_json).is_err()
        {
            return Err(MenuError::preset_invalid("config_json must be valid JSON"));
        }
        let id = self
            .repo
            .create_menu_preset(business_id, name, config_json)
            .await?;
        self.repo.get_menu_preset(business_id, id).await
    }

    pub async fn update_menu_preset(
        &self,
        business_id: i64,
        id: i64,
        name: &str,
        config_json: &str,
    ) -> Result<MenuPreset, MenuError> {
        if id <= 0 {
            return Err(MenuError::preset_not_found());
        }
        let name = name.trim();
        let config_json = config_json.trim();
        if name.is_empty() || name.len() > 120 {
            return Err(MenuError::preset_invalid("name must be 1-120 characters"));
        }
        if config_json.is_empty() || serde_json::from_str::<serde_json::Value>(config_json).is_err()
        {
            return Err(MenuError::preset_invalid("config_json must be valid JSON"));
        }
        self.repo
            .update_menu_preset(business_id, id, name, config_json)
            .await?;
        self.repo.get_menu_preset(business_id, id).await
    }

    pub async fn delete_menu_preset(&self, business_id: i64, id: i64) -> Result<(), MenuError> {
        if id <= 0 {
            return Err(MenuError::preset_not_found());
        }
        self.repo.delete_menu_preset(business_id, id).await
    }

    pub async fn list_branch_menu_items(
        &self,
        business_id: i64,
        location_id: i64,
    ) -> Result<Vec<BranchMenuItem>, MenuError> {
        let location_id = if location_id < 0 { 0 } else { location_id };
        self.repo
            .list_branch_menu_items(business_id, location_id)
            .await
    }

    pub async fn upsert_branch_menu_item(
        &self,
        business_id: i64,
        mut item: BranchMenuItem,
    ) -> Result<BranchMenuItem, MenuError> {
        if item.menu_item_id <= 0 {
            return Err(MenuError::branch_invalid("menu_item_id must be positive"));
        }
        if item.location_id < 0 {
            item.location_id = 0;
        }
        self.validate_location(business_id, item.location_id)
            .await?;
        self.validate_menu_item(business_id, item.menu_item_id)
            .await?;
        if item.has_price_override && item.price_override < 0.0 {
            return Err(MenuError::branch_invalid(
                "price_override must be non-negative",
            ));
        }
        if let Some(minutes) = item.prep_minutes {
            if !(0..=MAX_PREP_MINUTES).contains(&minutes) {
                return Err(MenuError::branch_invalid(format!(
                    "prep_minutes must be between 0 and {MAX_PREP_MINUTES}"
                )));
            }
        }
        item.business_id = business_id;
        item.featured_badge = item.featured_badge.trim().to_string();
        item.featured_badge = truncate_bytes(&item.featured_badge, 64);
        self.repo.upsert_branch_menu_item(&item).await?;
        self.invalidate_public_menu_cache(business_id).await;
        let items = self
            .repo
            .list_branch_menu_items(business_id, item.location_id)
            .await?;
        if let Some(stored) = items
            .into_iter()
            .find(|stored| stored.menu_item_id == item.menu_item_id)
        {
            return Ok(stored);
        }
        Ok(item)
    }

    pub async fn list_menu_translations(
        &self,
        business_id: i64,
        location_id: i64,
        locale: &str,
    ) -> Result<Vec<MenuTranslation>, MenuError> {
        let location_id = if location_id < 0 { 0 } else { location_id };
        self.repo
            .list_menu_translations(business_id, location_id, &normalize_locale(locale))
            .await
    }

    pub async fn upsert_menu_translation(
        &self,
        business_id: i64,
        translation: MenuTranslation,
    ) -> Result<MenuTranslation, MenuError> {
        self.validate_location(business_id, translation.location_id.max(0))
            .await?;
        let mut stored = clean_translation(business_id, translation)?;
        self.repo
            .upsert_menu_translations(std::slice::from_ref(&stored))
            .await?;
        self.invalidate_public_menu_cache(business_id).await;
        stored.updated_at = Some(Utc::now().naive_utc());
        Ok(stored)
    }

    pub async fn translate_menu(
        &self,
        business_id: i64,
        location_id: i64,
        target_locales: Vec<String>,
        overwrite_manual: bool,
        entries: Vec<TranslationSourceEntry>,
    ) -> Result<(i32, i32, Vec<MenuTranslation>), MenuError> {
        if !self.feature_enabled("app.menu.aiTranslate").await {
            return Err(MenuError::feature_disabled(
                "AI menu translation is disabled",
            ));
        }
        let location_id = if location_id < 0 { 0 } else { location_id };
        self.validate_location(business_id, location_id).await?;
        if target_locales.is_empty() {
            return Err(MenuError::translation_invalid(
                "at least one target locale is required",
            ));
        }
        let existing = self
            .repo
            .list_menu_translations(business_id, location_id, "")
            .await?;
        let manual_set: HashSet<String> = existing
            .iter()
            .filter(|entry| entry.source == "manual")
            .map(|entry| {
                translation_key(
                    &entry.entity_type,
                    &entry.entity_id,
                    &entry.locale,
                    &entry.field,
                )
            })
            .collect();
        let mut translated_count = 0i32;
        let mut skipped_manual = 0i32;
        let mut results = Vec::new();
        for raw_locale in target_locales {
            let locale = normalize_locale(&raw_locale);
            if locale.is_empty() {
                continue;
            }
            let mut pending = Vec::new();
            let mut texts = Vec::new();
            for entry in &entries {
                let source_text = entry.source_text.trim();
                if source_text.is_empty() {
                    continue;
                }
                let key =
                    translation_key(&entry.entity_type, &entry.entity_id, &locale, &entry.field);
                if !overwrite_manual && manual_set.contains(&key) {
                    skipped_manual += 1;
                    continue;
                }
                pending.push(entry);
                texts.push(source_text.to_string());
            }
            if pending.is_empty() {
                continue;
            }
            let translated_texts = match &self.translator {
                Some(translator) => translator
                    .translate(&locale, texts)
                    .await
                    .map_err(MenuError::storage)?,
                None => texts,
            };
            let mut batch = Vec::with_capacity(pending.len());
            let mut refused = None;
            for (index, entry) in pending.iter().enumerate() {
                let mut value = entry.source_text.clone();
                if let Some(translated) = translated_texts.get(index) {
                    let trimmed = translated.trim();
                    if !trimmed.is_empty() {
                        value = trimmed.to_string();
                    }
                }
                let translation = MenuTranslation {
                    location_id,
                    entity_type: entry.entity_type.clone(),
                    entity_id: entry.entity_id.clone(),
                    locale: locale.clone(),
                    field: entry.field.clone(),
                    value,
                    source: "ai".to_string(),
                    ..Default::default()
                };
                match clean_translation(business_id, translation) {
                    Ok(translation) => batch.push(translation),
                    Err(error) => {
                        refused = Some(error);
                        break;
                    }
                }
            }
            let saved = self.repo.upsert_menu_translations(&batch).await;
            self.invalidate_public_menu_cache(business_id).await;
            saved?;
            if let Some(error) = refused {
                return Err(error);
            }
            translated_count += batch.len() as i32;
            let now = Some(Utc::now().naive_utc());
            results.extend(batch.into_iter().map(|translation| MenuTranslation {
                updated_at: now,
                ..translation
            }));
        }
        Ok((translated_count, skipped_manual, results))
    }

    pub async fn list_menu_currencies(
        &self,
        business_id: i64,
        location_id: i64,
    ) -> Result<Vec<MenuCurrency>, MenuError> {
        let location_id = if location_id < 0 { 0 } else { location_id };
        let list = self
            .repo
            .list_menu_currencies(business_id, location_id)
            .await?;
        if list.is_empty() && location_id > 0 {
            let inherited = self.repo.list_menu_currencies(business_id, 0).await?;
            if !inherited.is_empty() {
                return Ok(inherited);
            }
        }
        if list.is_empty() {
            return Ok(vec![MenuCurrency {
                business_id,
                location_id,
                code: "USD".to_string(),
                symbol: "$".to_string(),
                exchange_rate: 1.0,
                decimal_places: 2,
                is_default: true,
                is_active: true,
                ..Default::default()
            }]);
        }
        Ok(list)
    }

    pub async fn upsert_menu_currency(
        &self,
        business_id: i64,
        mut currency: MenuCurrency,
    ) -> Result<Vec<MenuCurrency>, MenuError> {
        currency.code = currency.code.trim().to_uppercase();
        currency.symbol = currency.symbol.trim().to_string();
        if currency.location_id < 0 {
            currency.location_id = 0;
        }
        self.validate_location(business_id, currency.location_id)
            .await?;
        if currency.code.len() < 2 || currency.code.len() > 12 {
            return Err(MenuError::currency_invalid(
                "code must be 2-12 uppercase letters",
            ));
        }
        if currency.symbol.is_empty() || currency.symbol.len() > 16 {
            return Err(MenuError::currency_invalid("symbol is required"));
        }
        if currency.exchange_rate <= 0.0 {
            return Err(MenuError::currency_invalid(
                "exchange_rate must be positive",
            ));
        }
        if !(0..=4).contains(&currency.decimal_places) {
            currency.decimal_places = 2;
        }
        currency.business_id = business_id;
        let existing = self
            .repo
            .list_menu_currencies(business_id, currency.location_id)
            .await?;
        if existing.is_empty() && !currency.is_default && currency.code != "USD" {
            self.repo
                .upsert_menu_currency(&MenuCurrency {
                    business_id,
                    location_id: currency.location_id,
                    code: "USD".to_string(),
                    symbol: "$".to_string(),
                    exchange_rate: 1.0,
                    decimal_places: 2,
                    is_default: true,
                    is_active: true,
                    position: 0,
                    ..Default::default()
                })
                .await?;
            if currency.position == 0 {
                currency.position = 1;
            }
        }
        self.repo.upsert_menu_currency(&currency).await?;
        self.invalidate_public_menu_cache(business_id).await;
        self.list_menu_currencies(business_id, currency.location_id)
            .await
    }

    pub async fn delete_menu_currency(
        &self,
        business_id: i64,
        location_id: i64,
        code: &str,
    ) -> Result<(), MenuError> {
        let code = code.trim().to_uppercase();
        if code.is_empty() {
            return Err(MenuError::currency_invalid("code is required"));
        }
        let location_id = if location_id < 0 { 0 } else { location_id };
        self.validate_location(business_id, location_id).await?;
        self.repo
            .delete_menu_currency(business_id, location_id, &code)
            .await?;
        self.invalidate_public_menu_cache(business_id).await;
        Ok(())
    }

    pub async fn list_stamp_cards(
        &self,
        business_id: i64,
        location_id: i64,
    ) -> Result<Vec<StampCard>, MenuError> {
        let location_id = if location_id < 0 { 0 } else { location_id };
        self.repo.list_stamp_cards(business_id, location_id).await
    }

    pub async fn upsert_stamp_card(
        &self,
        business_id: i64,
        mut card: StampCard,
    ) -> Result<StampCard, MenuError> {
        card.title = card.title.trim().to_string();
        card.description = card.description.trim().to_string();
        card.reward_label = card.reward_label.trim().to_string();
        if card.location_id < 0 {
            card.location_id = 0;
        }
        self.validate_location(business_id, card.location_id)
            .await?;
        if card.title.is_empty() || card.title.len() > 160 {
            return Err(MenuError::stamp_invalid("title is required"));
        }
        if card.stamps_required <= 0 {
            return Err(MenuError::stamp_invalid(
                "stamps_required must be at least 1",
            ));
        }
        card.business_id = business_id;
        if card.id > 0 {
            self.repo.update_stamp_card(&card).await?;
            self.invalidate_public_menu_cache(business_id).await;
            return self.repo.get_stamp_card(business_id, card.id).await;
        }
        let id = self.repo.create_stamp_card(&card).await?;
        self.invalidate_public_menu_cache(business_id).await;
        self.repo.get_stamp_card(business_id, id).await
    }

    pub async fn delete_stamp_card(&self, business_id: i64, id: i64) -> Result<(), MenuError> {
        if id <= 0 {
            return Err(MenuError::stamp_not_found());
        }
        self.repo.delete_stamp_card(business_id, id).await?;
        self.invalidate_public_menu_cache(business_id).await;
        Ok(())
    }

    pub async fn get_public_customer_stamps(
        &self,
        business_id: i64,
        phone: &str,
    ) -> Result<Vec<CustomerStampProgress>, MenuError> {
        if !self.feature_enabled("app.menu.loyalty").await {
            return Ok(Vec::new());
        }
        let phone = phone.trim();
        let digits = phone
            .chars()
            .filter(|character| character.is_ascii_digit())
            .count();
        if business_id <= 0 || digits < 7 {
            return Ok(Vec::new());
        }
        if let Some(profile) = self.repo.get_menu_profile(business_id, 0).await? {
            if profile.is_published && !is_loyalty_stamps_enabled(&profile.published_config_json) {
                return Ok(Vec::new());
            }
        }
        self.repo
            .get_customer_stamp_progress(business_id, phone)
            .await
    }

    pub async fn create_public_table_action(
        &self,
        business_id: i64,
        mut action: TableAction,
    ) -> Result<TableAction, MenuError> {
        if !self.feature_enabled("app.menu.tableActions").await {
            return Err(MenuError::feature_disabled("table actions are disabled"));
        }
        if business_id <= 0 {
            return Err(MenuError::table_invalid("business_id is required"));
        }
        self.validate_location(business_id, action.location_id)
            .await?;
        self.validate_table(business_id, action.table_id).await?;
        action.action_type = action.action_type.trim().to_lowercase();
        match action.action_type.as_str() {
            "call_waiter" | "request_bill" | "split_bill" => {}
            _ => return Err(MenuError::table_invalid("unsupported action_type")),
        }
        action.business_id = business_id;
        action.table_label = action.table_label.trim().to_string();
        action.note = action.note.trim().to_string();
        action.note = truncate_bytes(&action.note, 500);
        let id = self.repo.create_table_action(&action).await?;
        action.id = id;
        action.status = "open".to_string();
        let now = Utc::now().naive_utc();
        action.created_at = Some(now);
        action.updated_at = Some(now);
        self.emit_event(
            business_id,
            "menu.table.action_requested",
            serde_json::json!({
                "action_id": action.id,
                "business_id": business_id,
                "location_id": action.location_id,
                "table_id": action.table_id,
                "table_label": action.table_label,
                "action_type": action.action_type,
                "note": action.note,
            }),
        )
        .await;
        Ok(action)
    }

    pub async fn list_table_actions(
        &self,
        business_id: i64,
        location_id: i64,
        status: &str,
    ) -> Result<Vec<TableAction>, MenuError> {
        let location_id = if location_id < 0 { 0 } else { location_id };
        self.validate_location(business_id, location_id).await?;
        let status = status.trim().to_lowercase();
        if !status.is_empty() && !matches!(status.as_str(), "open" | "acknowledged" | "resolved") {
            return Err(MenuError::table_invalid("invalid status"));
        }
        self.repo
            .list_table_actions(business_id, location_id, &status)
            .await
    }

    pub async fn update_table_action_status(
        &self,
        business_id: i64,
        id: i64,
        status: &str,
    ) -> Result<(), MenuError> {
        let status = status.trim().to_lowercase();
        if id <= 0 || !matches!(status.as_str(), "open" | "acknowledged" | "resolved") {
            return Err(MenuError::table_invalid("invalid table action status"));
        }
        self.repo
            .update_table_action_status(business_id, id, &status)
            .await
    }

    pub async fn track_public_menu_events(
        &self,
        business_id: i64,
        events: Vec<MenuEventInput>,
    ) -> Result<i32, MenuError> {
        if business_id <= 0 || events.is_empty() {
            return Err(MenuError::event_invalid(
                "business_id and at least one event are required",
            ));
        }
        let events = if events.len() > 50 {
            &events[..50]
        } else {
            &events[..]
        };
        let mut valid = Vec::with_capacity(events.len());
        let mut known_locations = HashSet::new();
        for mut event in events.iter().cloned() {
            if known_locations.insert(event.location_id)
                && self
                    .validate_location(business_id, event.location_id)
                    .await
                    .is_err()
            {
                return Err(MenuError::event_invalid("invalid location_id"));
            }
            event.event_type = event.event_type.trim().to_lowercase();
            match event.event_type.as_str() {
                "qr_scan" | "menu_view" | "item_view" | "add_to_cart" | "checkout_start"
                | "order_placed" => {
                    event.session_id = event.session_id.trim().to_string();
                    event.session_id = truncate_bytes(&event.session_id, 64);
                    valid.push(event);
                }
                _ => {}
            }
        }
        if valid.is_empty() {
            return Err(MenuError::event_invalid("no valid event types provided"));
        }
        self.repo.insert_menu_events(business_id, &valid).await?;
        Ok(valid.len() as i32)
    }

    pub async fn get_menu_analytics_summary(
        &self,
        business_id: i64,
        location_id: i64,
        days: i32,
    ) -> Result<AnalyticsSummary, MenuError> {
        let days = if days <= 0 || days > 365 { 30 } else { days };
        let since = Utc::now().naive_utc() - Duration::days(i64::from(days));
        self.repo
            .summarize_menu_events(business_id, location_id, since)
            .await
    }

    pub async fn resolve_public_menu_host(
        &self,
        host: &str,
    ) -> Result<PublicHostResolution, MenuError> {
        let normalized = normalize_public_host(host);
        if normalized.is_empty() || self.host_resolver.is_none() {
            return Ok(PublicHostResolution {
                found: false,
                domain: normalized,
                ..Default::default()
            });
        }
        let resolver = self.host_resolver.as_ref().expect("checked above");
        let (business_id, business_slug, found) = resolver
            .resolve(&normalized)
            .await
            .map_err(MenuError::storage)?;
        Ok(PublicHostResolution {
            found,
            business_id,
            business_slug,
            domain: normalized,
        })
    }

    pub async fn get_public_menu_bundle(
        &self,
        business_id: i64,
        location_id: i64,
        locale: &str,
    ) -> Result<PublicMenuBundle, MenuError> {
        if business_id <= 0 {
            return Err(MenuError::profile_invalid("business_id is required"));
        }
        let location_id = if location_id < 0 { 0 } else { location_id };
        let locale = normalize_locale(locale);
        self.compute_public_menu_bundle(business_id, location_id, &locale)
            .await
    }

    async fn compute_public_menu_bundle(
        &self,
        business_id: i64,
        location_id: i64,
        locale: &str,
    ) -> Result<PublicMenuBundle, MenuError> {
        let direct = self.repo.get_menu_profile(business_id, location_id).await?;
        let mut found = direct.is_some();
        let mut profile = direct.unwrap_or_default();
        if (!found || !profile.is_published) && location_id > 0 {
            if let Some(fallback) = self.repo.get_menu_profile(business_id, 0).await? {
                if fallback.is_published {
                    profile = fallback;
                    found = true;
                }
            }
        }
        if !found || !profile.is_published {
            profile = default_menu_profile(business_id, location_id);
            profile.draft_config_json = String::new();
            profile.custom_css = String::new();
            profile.published_config_json = String::new();
            profile.published_custom_css = String::new();
        } else {
            profile.draft_config_json = String::new();
            profile.custom_css = String::new();
        }
        if !self.feature_enabled("app.menu.customCss").await {
            profile.published_custom_css = String::new();
        }
        let banners = if self.feature_enabled("app.menu.banners").await {
            self.repo.list_active_public_banners(business_id).await?
        } else {
            Vec::new()
        };
        let mut branch_items = self
            .repo
            .list_branch_menu_items(business_id, location_id)
            .await?;
        if branch_items.is_empty() && location_id > 0 {
            branch_items = self.repo.list_branch_menu_items(business_id, 0).await?;
        }
        let mut currencies = self.list_menu_currencies(business_id, location_id).await?;
        if !self.feature_enabled("app.menu.currencies").await && currencies.len() > 1 {
            let mut default_only = Vec::new();
            for currency in &currencies {
                if currency.is_default {
                    default_only.push(currency.clone());
                    break;
                }
            }
            if default_only.is_empty() {
                default_only.push(currencies[0].clone());
            }
            currencies = default_only;
        }
        let mut translations = self
            .repo
            .list_menu_translations(business_id, location_id, locale)
            .await?;
        if translations.is_empty() && location_id > 0 {
            translations = self
                .repo
                .list_menu_translations(business_id, 0, locale)
                .await?;
        }
        let mut stamp_cards = Vec::new();
        if self.feature_enabled("app.menu.loyalty").await {
            let cards = self.repo.list_stamp_cards(business_id, location_id).await?;
            for card in cards {
                if card.is_active {
                    stamp_cards.push(card);
                }
            }
        }
        let mut reviews = Vec::new();
        if found && profile.is_published && is_reviews_page_enabled(&profile.published_config_json)
        {
            reviews = self
                .repo
                .list_approved_public_menu_reviews(business_id, location_id)
                .await?;
        }
        Ok(PublicMenuBundle {
            profile,
            banners,
            branch_items,
            currencies,
            translations,
            stamp_cards,
            reviews,
        })
    }

    pub async fn create_public_menu_review(
        &self,
        business_id: i64,
        mut review: MenuReview,
    ) -> Result<MenuReview, MenuError> {
        if business_id <= 0 {
            return Err(MenuError::review_invalid("business_id is required"));
        }
        if review.location_id < 0 {
            review.location_id = 0;
        }
        if let Err(error) = self
            .validate_location(business_id, review.location_id)
            .await
        {
            return Err(MenuError::new(
                MenuErrorClass::ReviewInvalid,
                format!("invalid menu review input: {}", error.message),
            ));
        }
        if review.rating < 1 || review.rating > 5 {
            return Err(MenuError::review_invalid("rating must be between 1 and 5"));
        }
        review.comment = review.comment.trim().to_string();
        if review.comment.is_empty() {
            return Err(MenuError::review_invalid("comment is required"));
        }
        review.comment = truncate_bytes(&review.comment, 2000);
        review.author_name = review.author_name.trim().to_string();
        if review.author_name.is_empty() {
            review.author_name = "Guest".to_string();
        }
        review.author_name = truncate_bytes(&review.author_name, 120);

        let mut profile = self
            .repo
            .get_menu_profile(business_id, review.location_id)
            .await?;
        if (!profile.as_ref().is_some_and(|p| p.is_published)) && review.location_id > 0 {
            if let Some(fallback) = self.repo.get_menu_profile(business_id, 0).await? {
                if fallback.is_published {
                    profile = Some(fallback);
                }
            }
        }
        if !profile
            .as_ref()
            .is_some_and(|p| p.is_published && is_reviews_page_enabled(&p.published_config_json))
        {
            return Err(MenuError::feature_disabled(
                "reviews are not enabled for this menu",
            ));
        }

        review.business_id = business_id;
        review.status = "pending".to_string();
        let id = self.repo.create_menu_review(&review).await?;
        review.id = id;
        let now = Utc::now().naive_utc();
        review.created_at = Some(now);
        review.updated_at = Some(now);
        self.emit_event(
            business_id,
            "menu.review.submitted",
            serde_json::json!({
                "review_id": review.id,
                "business_id": business_id,
                "location_id": review.location_id,
                "rating": review.rating,
            }),
        )
        .await;
        Ok(review)
    }

    pub async fn list_menu_reviews(
        &self,
        business_id: i64,
        location_id: i64,
        status: &str,
    ) -> Result<Vec<MenuReview>, MenuError> {
        let location_id = if location_id < 0 { 0 } else { location_id };
        self.validate_location(business_id, location_id).await?;
        let status = status.trim().to_lowercase();
        if !status.is_empty() && !matches!(status.as_str(), "pending" | "approved" | "hidden") {
            return Err(MenuError::review_invalid("invalid review status"));
        }
        self.repo
            .list_menu_reviews(business_id, location_id, &status)
            .await
    }

    pub async fn update_menu_review_status(
        &self,
        business_id: i64,
        id: i64,
        status: &str,
    ) -> Result<(), MenuError> {
        let status = status.trim().to_lowercase();
        if id <= 0 || !matches!(status.as_str(), "pending" | "approved" | "hidden") {
            return Err(MenuError::review_invalid("invalid review status"));
        }
        self.repo
            .update_menu_review_status(business_id, id, &status)
            .await?;
        self.invalidate_public_menu_cache(business_id).await;
        Ok(())
    }

    pub async fn delete_menu_review(&self, business_id: i64, id: i64) -> Result<(), MenuError> {
        if id <= 0 {
            return Err(MenuError::review_invalid("review id must be positive"));
        }
        self.repo.delete_menu_review(business_id, id).await?;
        self.invalidate_public_menu_cache(business_id).await;
        Ok(())
    }

    pub async fn capture_public_menu_guest(
        &self,
        business_id: i64,
        location_id: i64,
        name: &str,
        phone: &str,
        email: &str,
        notes: &str,
        consent: bool,
        marketing_opt_in: bool,
    ) -> Result<(), MenuError> {
        if business_id <= 0 {
            return Err(MenuError::guest_invalid("business_id is required"));
        }
        let location_id = if location_id < 0 { 0 } else { location_id };
        if let Err(error) = self.validate_location(business_id, location_id).await {
            return Err(MenuError::new(
                MenuErrorClass::GuestCaptureInvalid,
                format!("invalid guest capture input: {}", error.message),
            ));
        }
        if !consent {
            return Err(MenuError::guest_invalid("consent is required"));
        }
        if !self.feature_enabled("app.menu.crmCapture").await {
            return Err(MenuError::feature_disabled("guest CRM capture is disabled"));
        }
        let name = name.trim();
        let mut phone = phone.trim().to_string();
        let email = email.trim().to_lowercase();
        let mut notes = notes.trim().to_string();
        if phone.is_empty() && email.is_empty() {
            return Err(MenuError::guest_invalid("phone or email is required"));
        }
        if !email.is_empty() && (!email.contains('@') || !email.contains('.') || email.len() > 254)
        {
            return Err(MenuError::guest_invalid("invalid email address"));
        }
        let name = truncate_bytes(name, 160);
        phone = truncate_bytes(&phone, 40);
        notes = truncate_bytes(&notes, 500);

        let mut profile = self.repo.get_menu_profile(business_id, location_id).await?;
        if profile.is_none() && location_id > 0 {
            profile = self.repo.get_menu_profile(business_id, 0).await?;
        }
        if let Some(profile) = profile {
            if profile.is_published && !is_crm_capture_enabled(&profile.published_config_json) {
                return Err(MenuError::feature_disabled(
                    "guest CRM capture is turned off for this menu",
                ));
            }
        }
        if let Some(capturer) = &self.guest_capturer {
            capturer
                .capture(
                    business_id,
                    location_id,
                    &name,
                    &phone,
                    &email,
                    &notes,
                    marketing_opt_in,
                )
                .await
                .map_err(MenuError::storage)?;
        }
        self.emit_event(
            business_id,
            "menu.guest.captured",
            serde_json::json!({
                "business_id": business_id,
                "location_id": location_id,
                "has_phone": !phone.is_empty(),
                "has_email": !email.is_empty(),
            }),
        )
        .await;
        Ok(())
    }
}

pub fn default_menu_profile(business_id: i64, location_id: i64) -> MenuProfile {
    MenuProfile {
        business_id,
        location_id,
        draft_config_json: default_draft_config_json().to_string(),
        default_locale: "en".to_string(),
        enabled_locales: vec!["en".to_string(), "fr".to_string(), "ar".to_string()],
        default_currency: "USD".to_string(),
        ..Default::default()
    }
}

pub fn normalize_banner_input(mut input: BannerInput) -> Result<BannerInput, MenuError> {
    input.title = input.title.trim().to_string();
    input.body = input.body.trim().to_string();
    input.image_url = input.image_url.trim().to_string();
    input.link_url = input.link_url.trim().to_string();
    if input.title.is_empty() {
        return Err(MenuError::banner_invalid("title is required"));
    }
    if input.title.len() > MAX_BANNER_TITLE_LENGTH {
        return Err(MenuError::banner_invalid(format!(
            "title must be {MAX_BANNER_TITLE_LENGTH} characters or fewer"
        )));
    }
    if input.body.len() > MAX_BANNER_BODY_LENGTH {
        return Err(MenuError::banner_invalid(format!(
            "body must be {MAX_BANNER_BODY_LENGTH} characters or fewer"
        )));
    }
    if input.image_url.len() > MAX_BANNER_URL_LENGTH {
        return Err(MenuError::banner_invalid(format!(
            "image_url must be {MAX_BANNER_URL_LENGTH} characters or fewer"
        )));
    }
    if input.link_url.len() > MAX_BANNER_URL_LENGTH {
        return Err(MenuError::banner_invalid(format!(
            "link_url must be {MAX_BANNER_URL_LENGTH} characters or fewer"
        )));
    }
    if let (Some(starts_at), Some(ends_at)) = (input.starts_at, input.ends_at) {
        if ends_at < starts_at {
            return Err(MenuError::banner_invalid("ends_at must be after starts_at"));
        }
    }
    Ok(input)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{BranchMenuItem, StampCard};

    #[derive(Default)]
    struct FakeRepo {
        profiles: std::collections::HashMap<i64, MenuProfile>,
        branch_items: std::collections::HashMap<i64, Vec<BranchMenuItem>>,
        translations: Vec<MenuTranslation>,
        currencies: Vec<MenuCurrency>,
        stamp_cards: Vec<StampCard>,
        table_actions: Vec<TableAction>,
        reviews: Vec<MenuReview>,
        banners: Vec<Banner>,
        created_banner_id: i64,
    }

    #[async_trait]
    impl MenuRepository for FakeRepo {
        async fn list_banners(&self, _business_id: i64) -> Result<Vec<Banner>, MenuError> {
            Ok(self.banners.clone())
        }
        async fn list_active_public_banners(
            &self,
            _business_id: i64,
        ) -> Result<Vec<Banner>, MenuError> {
            Ok(Vec::new())
        }
        async fn create_banner(
            &self,
            _business_id: i64,
            _input: &BannerInput,
        ) -> Result<i64, MenuError> {
            Ok(self.created_banner_id)
        }
        async fn update_banner(
            &self,
            _business_id: i64,
            _id: i64,
            _input: &BannerInput,
        ) -> Result<(), MenuError> {
            Ok(())
        }
        async fn delete_banner(&self, _business_id: i64, _id: i64) -> Result<(), MenuError> {
            Ok(())
        }
        async fn get_banner(&self, _business_id: i64, id: i64) -> Result<Banner, MenuError> {
            Ok(Banner {
                id,
                title: "Saved".into(),
                ..Default::default()
            })
        }
        async fn list_menu(&self, _business_id: i64) -> Result<Vec<MenuItem>, MenuError> {
            Ok(Vec::new())
        }
        async fn update_menu(
            &self,
            _business_id: i64,
            _items: &[MenuItem],
        ) -> Result<(), MenuError> {
            Ok(())
        }
        async fn get_menu_profile(
            &self,
            _business_id: i64,
            location_id: i64,
        ) -> Result<Option<MenuProfile>, MenuError> {
            Ok(self.profiles.get(&location_id).cloned())
        }
        async fn upsert_menu_profile_draft(&self, _profile: &MenuProfile) -> Result<(), MenuError> {
            Ok(())
        }
        async fn publish_menu_profile(
            &self,
            _business_id: i64,
            location_id: i64,
        ) -> Result<(), MenuError> {
            let _ = location_id;
            Ok(())
        }
        async fn clone_menu_profile(
            &self,
            _business_id: i64,
            _source_location_id: i64,
            _target_location_id: i64,
            _source_profile: &MenuProfile,
        ) -> Result<(), MenuError> {
            Ok(())
        }
        async fn list_menu_presets(&self, _business_id: i64) -> Result<Vec<MenuPreset>, MenuError> {
            Ok(Vec::new())
        }
        async fn get_menu_preset(
            &self,
            _business_id: i64,
            _id: i64,
        ) -> Result<MenuPreset, MenuError> {
            Err(MenuError::preset_not_found())
        }
        async fn create_menu_preset(
            &self,
            _business_id: i64,
            _name: &str,
            _config_json: &str,
        ) -> Result<i64, MenuError> {
            Ok(1)
        }
        async fn update_menu_preset(
            &self,
            _business_id: i64,
            _id: i64,
            _name: &str,
            _config_json: &str,
        ) -> Result<(), MenuError> {
            Ok(())
        }
        async fn delete_menu_preset(&self, _business_id: i64, _id: i64) -> Result<(), MenuError> {
            Ok(())
        }
        async fn list_branch_menu_items(
            &self,
            _business_id: i64,
            location_id: i64,
        ) -> Result<Vec<BranchMenuItem>, MenuError> {
            Ok(self
                .branch_items
                .get(&location_id)
                .cloned()
                .unwrap_or_default())
        }
        async fn upsert_branch_menu_item(&self, _item: &BranchMenuItem) -> Result<(), MenuError> {
            Ok(())
        }
        async fn list_branch_item_prep_minutes(
            &self,
            _business_id: i64,
            _location_id: i64,
            _menu_item_ids: &[i64],
        ) -> Result<Vec<BranchPrepMinutes>, MenuError> {
            Ok(Vec::new())
        }
        async fn list_menu_translations(
            &self,
            _business_id: i64,
            _location_id: i64,
            locale: &str,
        ) -> Result<Vec<MenuTranslation>, MenuError> {
            Ok(self
                .translations
                .iter()
                .filter(|translation| locale.is_empty() || translation.locale == locale)
                .cloned()
                .collect())
        }
        async fn upsert_menu_translations(
            &self,
            _translations: &[MenuTranslation],
        ) -> Result<(), MenuError> {
            Ok(())
        }
        async fn list_menu_currencies(
            &self,
            _business_id: i64,
            location_id: i64,
        ) -> Result<Vec<MenuCurrency>, MenuError> {
            Ok(self
                .currencies
                .iter()
                .filter(|currency| currency.location_id == location_id)
                .cloned()
                .collect())
        }
        async fn upsert_menu_currency(&self, _currency: &MenuCurrency) -> Result<(), MenuError> {
            Ok(())
        }
        async fn delete_menu_currency(
            &self,
            _business_id: i64,
            _location_id: i64,
            _code: &str,
        ) -> Result<(), MenuError> {
            Ok(())
        }
        async fn list_stamp_cards(
            &self,
            _business_id: i64,
            _location_id: i64,
        ) -> Result<Vec<StampCard>, MenuError> {
            Ok(self.stamp_cards.clone())
        }
        async fn get_stamp_card(
            &self,
            _business_id: i64,
            _id: i64,
        ) -> Result<StampCard, MenuError> {
            Err(MenuError::stamp_not_found())
        }
        async fn create_stamp_card(&self, _card: &StampCard) -> Result<i64, MenuError> {
            Ok(1)
        }
        async fn update_stamp_card(&self, _card: &StampCard) -> Result<(), MenuError> {
            Ok(())
        }
        async fn delete_stamp_card(&self, _business_id: i64, _id: i64) -> Result<(), MenuError> {
            Ok(())
        }
        async fn get_customer_stamp_progress(
            &self,
            _business_id: i64,
            _phone: &str,
        ) -> Result<Vec<CustomerStampProgress>, MenuError> {
            Ok(vec![CustomerStampProgress {
                stamp_card_id: 7,
                stamps_count: 3,
                stamps_required: 5,
                ..Default::default()
            }])
        }
        async fn create_table_action(&self, _action: &TableAction) -> Result<i64, MenuError> {
            Ok(self.table_actions.len() as i64 + 1)
        }
        async fn list_table_actions(
            &self,
            _business_id: i64,
            _location_id: i64,
            _status: &str,
        ) -> Result<Vec<TableAction>, MenuError> {
            Ok(self.table_actions.clone())
        }
        async fn update_table_action_status(
            &self,
            _business_id: i64,
            _id: i64,
            _status: &str,
        ) -> Result<(), MenuError> {
            Ok(())
        }
        async fn insert_menu_events(
            &self,
            _business_id: i64,
            events: &[MenuEventInput],
        ) -> Result<(), MenuError> {
            let _ = events;
            Ok(())
        }
        async fn summarize_menu_events(
            &self,
            _business_id: i64,
            _location_id: i64,
            _since: NaiveDateTime,
        ) -> Result<AnalyticsSummary, MenuError> {
            Ok(AnalyticsSummary::default())
        }
        async fn create_menu_review(&self, _review: &MenuReview) -> Result<i64, MenuError> {
            Ok(self.reviews.len() as i64 + 1)
        }
        async fn list_menu_reviews(
            &self,
            _business_id: i64,
            _location_id: i64,
            _status: &str,
        ) -> Result<Vec<MenuReview>, MenuError> {
            Ok(self.reviews.clone())
        }
        async fn list_approved_public_menu_reviews(
            &self,
            _business_id: i64,
            location_id: i64,
        ) -> Result<Vec<MenuReview>, MenuError> {
            Ok(self
                .reviews
                .iter()
                .filter(|review| {
                    review.status == "approved"
                        && (review.location_id == location_id || review.location_id == 0)
                })
                .cloned()
                .collect())
        }
        async fn update_menu_review_status(
            &self,
            _business_id: i64,
            _id: i64,
            _status: &str,
        ) -> Result<(), MenuError> {
            Ok(())
        }
        async fn delete_menu_review(&self, _business_id: i64, _id: i64) -> Result<(), MenuError> {
            Ok(())
        }
    }

    struct FakeTenant;

    #[async_trait]
    impl TenantResolver for FakeTenant {
        async fn resolve_business_id(
            &self,
            business_id: i64,
            _user_id: i64,
        ) -> Result<i64, String> {
            Ok(business_id)
        }
    }

    fn service(repo: Arc<dyn MenuRepository>) -> HubMenuService {
        HubMenuService::new(
            repo,
            Arc::new(FakeTenant),
            Arc::new(Backplane::from_env().unwrap()),
        )
    }

    #[test]
    fn banner_input_normalizes_and_validates() {
        let input = normalize_banner_input(BannerInput {
            title: "  Lunch specials  ".into(),
            body: "  Soup today  ".into(),
            image_url: "  https://example.test/banner.png  ".into(),
            link_url: "  https://example.test/menu  ".into(),
            is_active: true,
            ..Default::default()
        })
        .unwrap();
        assert_eq!(input.title, "Lunch specials");
        assert_eq!(input.body, "Soup today");
        assert!(normalize_banner_input(BannerInput {
            title: "x".repeat(256),
            ..Default::default()
        })
        .is_err());
        let starts = chrono::NaiveDate::from_ymd_opt(2026, 8, 13)
            .unwrap()
            .and_hms_opt(12, 0, 0)
            .unwrap();
        assert!(normalize_banner_input(BannerInput {
            title: "Window".into(),
            starts_at: Some(starts),
            ends_at: Some(starts - chrono::Duration::hours(1)),
            ..Default::default()
        })
        .is_err());
    }

    #[tokio::test]
    async fn public_bundle_never_leaks_unpublished_draft() {
        let repo = Arc::new(FakeRepo::default());
        let svc = service(repo.clone());
        // Save/publish are simple on fake repo; exercise defaults and stripping.
        let _ = svc.save_menu_profile_draft(
            42,
            SaveMenuProfileDraftInput {
                location_id: 0,
                draft_config_json: r#"{"payment":{"mode":"redirect"}}"#.into(),
                ..Default::default()
            },
        );
        let bundle = svc.get_public_menu_bundle(42, 0, "en").await.unwrap();
        assert_eq!(bundle.profile.business_id, 42);
        assert!(!bundle.profile.is_published);
        assert!(bundle.profile.draft_config_json.is_empty());
        assert!(bundle.profile.published_config_json.is_empty());
        assert_eq!(bundle.currencies.len(), 1);
        assert_eq!(bundle.currencies[0].code, "USD");
    }

    #[tokio::test]
    async fn public_customer_stamps_gating() {
        let repo = Arc::new(FakeRepo::default());
        let svc = service(repo);
        let empty = svc.get_public_customer_stamps(42, "123").await.unwrap();
        assert!(empty.is_empty());
        let progress = svc
            .get_public_customer_stamps(42, "+15551234567")
            .await
            .unwrap();
        assert_eq!(progress.len(), 1);
    }

    #[tokio::test]
    async fn translate_preserves_manual_overrides() {
        let repo = Arc::new(FakeRepo {
            translations: vec![MenuTranslation {
                business_id: 42,
                location_id: 1,
                entity_type: "item".into(),
                entity_id: "101".into(),
                locale: "ar".into(),
                field: "name".into(),
                value: "برغر خاص".into(),
                source: "manual".into(),
                ..Default::default()
            }],
            ..Default::default()
        });
        struct Translator;
        #[async_trait]
        impl AITranslator for Translator {
            async fn translate(
                &self,
                locale: &str,
                inputs: Vec<String>,
            ) -> Result<Vec<String>, String> {
                Ok(inputs
                    .into_iter()
                    .map(|input| format!("{locale}:{input}"))
                    .collect())
            }
        }
        let svc = service(repo).with_translator(Arc::new(Translator));
        let (translated, skipped, _) = svc
            .translate_menu(
                42,
                1,
                vec!["ar".into()],
                false,
                vec![
                    TranslationSourceEntry {
                        entity_type: "item".into(),
                        entity_id: "101".into(),
                        field: "name".into(),
                        source_text: "Classic Burger".into(),
                    },
                    TranslationSourceEntry {
                        entity_type: "item".into(),
                        entity_id: "102".into(),
                        field: "name".into(),
                        source_text: "Iced Latte".into(),
                    },
                ],
            )
            .await
            .unwrap();
        assert_eq!((translated, skipped), (1, 1));
    }

    #[tokio::test]
    async fn feature_kill_switches_and_table_actions() {
        struct Flags;
        #[async_trait]
        impl FeatureFlagChecker for Flags {
            async fn is_enabled(&self, key: &str, _default_value: bool) -> bool {
                !matches!(key, "app.menu.crmCapture" | "app.menu.tableActions")
            }
        }
        let repo = Arc::new(FakeRepo::default());
        let svc = service(repo).with_feature_flag_checker(Arc::new(Flags));
        assert_eq!(
            svc.create_public_table_action(
                42,
                TableAction {
                    action_type: "call_waiter".into(),
                    ..Default::default()
                }
            )
            .await
            .unwrap_err()
            .message,
            "feature is disabled: table actions are disabled"
        );
        assert_eq!(
            svc.capture_public_menu_guest(42, 0, "Sara", "+1555", "", "", true, true)
                .await
                .unwrap_err()
                .message,
            "feature is disabled: guest CRM capture is disabled"
        );
    }
}
