use std::collections::BTreeMap;
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use async_trait::async_trait;
use chrono::{DateTime, Duration as ChronoDuration, NaiveDateTime, Utc};
use onion_platform::backplane::Backplane;
use serde_json::Value;

use crate::domain::{
    is_writable_column, normalize_region, normalize_region_price, parse_optional_time,
    AddonCatalogRow, AddonGrantRow, AddonGrantScopeRow, AiCacheAnalyticsSnapshot, AiCacheBreakdown,
    AiCacheEvent, AiCacheEventRow, AiCachePolicyStatus, AiCacheTotals, BusinessRef, BusinessRow,
    ConsoleError, CreateBusinessOwnerInput, CreateBusinessOwnerParams, CreateBusinessOwnerResult,
    CreateBusinessOwnerRow, DeletedUser, GrantRow, PlanRegionPriceRow, PlanRow, ResourceColumnRow,
    ResourceRowsResult, ResourceTableRow, StatsRow, SubscriptionRow, SubscriptionWriteInput,
    SubscriptionWriteParams, UserRow, FREE_INCLUDED_SEAT_LIMIT,
};

const AI_CACHE_VERSION: &str = "exact-v5";
const AI_CACHE_EVENT_TTL_DAYS: i64 = 30;
const AI_CACHE_MAX_EVENTS: i64 = 5000;
const AI_CACHE_MAX_RECENT: usize = 100;
const DEFAULT_EXACT_TTL_SECONDS: i64 = 30 * 60;
const MIN_EXACT_TTL_SECONDS: i64 = 60;
const MAX_EXACT_TTL_SECONDS: i64 = 24 * 60 * 60;

static PROCESS_STARTED_AT: LazyLock<DateTime<Utc>> = LazyLock::new(Utc::now);

#[async_trait]
pub trait ConsoleRepository: Send + Sync {
    async fn list_resource_tables(&self) -> Result<Vec<ResourceTableRow>, ConsoleError>;
    async fn describe_resource_table(
        &self,
        table: &str,
    ) -> Result<(Vec<ResourceColumnRow>, String), ConsoleError>;
    async fn list_resource_rows(
        &self,
        table: &str,
        limit: i64,
        offset: i64,
    ) -> Result<ResourceRowsResult, ConsoleError>;
    async fn get_resource_row(
        &self,
        table: &str,
        id: &str,
    ) -> Result<
        (
            BTreeMap<String, Option<String>>,
            Vec<ResourceColumnRow>,
            String,
        ),
        ConsoleError,
    >;
    async fn create_resource_row(
        &self,
        table: &str,
        values: &serde_json::Map<String, Value>,
    ) -> Result<i64, ConsoleError>;
    async fn update_resource_row(
        &self,
        table: &str,
        id: &str,
        values: &serde_json::Map<String, Value>,
    ) -> Result<(), ConsoleError>;
    async fn delete_resource_row(&self, table: &str, id: &str) -> Result<(), ConsoleError>;

    async fn list_users(
        &self,
        limit: i64,
        offset: i64,
        id: i64,
        email: &str,
        full_name: &str,
    ) -> Result<(Vec<UserRow>, i64), ConsoleError>;
    async fn get_user_by_id(&self, id: i64) -> Result<UserRow, ConsoleError>;
    async fn get_user_by_email(&self, email: &str) -> Result<UserRow, ConsoleError>;
    async fn create_user(
        &self,
        email: &str,
        password_hash: &str,
        full_name: &str,
        is_console_admin: bool,
    ) -> Result<i64, ConsoleError>;
    async fn update_user(&self, id: i64, full_name: &str, email: &str) -> Result<(), ConsoleError>;
    async fn ban_user(&self, id: i64, reason: &str) -> Result<(), ConsoleError>;
    async fn unban_user(&self, id: i64) -> Result<(), ConsoleError>;
    async fn set_console_admin(&self, id: i64, is_admin: bool) -> Result<(), ConsoleError>;
    async fn check_user_deletable(&self, id: i64) -> Result<(), ConsoleError>;
    async fn erase_user_data(&self, module: &str, user_id: i64) -> Result<(), ConsoleError>;
    async fn delete_user(&self, id: i64) -> Result<DeletedUser, ConsoleError>;
    async fn record_seat_change(&self, business_id: i64) -> Result<(), ConsoleError>;
    async fn ensure_employee_for_user(
        &self,
        business_id: i64,
        user_id: i64,
        first_name: &str,
        last_name: &str,
        email: &str,
    ) -> Result<(), ConsoleError>;
    async fn delete_employee_for_user(
        &self,
        business_id: i64,
        user_id: i64,
    ) -> Result<(), ConsoleError>;

    async fn list_businesses(
        &self,
        limit: i64,
        offset: i64,
        id: i64,
        name: &str,
        owner_id: i64,
    ) -> Result<(Vec<BusinessRow>, i64), ConsoleError>;
    async fn get_business_by_id(&self, id: i64) -> Result<BusinessRow, ConsoleError>;
    async fn list_active_businesses_by_owner(
        &self,
        owner_id: i64,
    ) -> Result<Vec<BusinessRow>, ConsoleError>;
    async fn update_business(&self, id: i64, name: &str) -> Result<(), ConsoleError>;
    async fn delete_business(&self, id: i64) -> Result<(), ConsoleError>;
    async fn create_business_owner(
        &self,
        params: &CreateBusinessOwnerParams,
    ) -> Result<CreateBusinessOwnerRow, ConsoleError>;
    async fn delete_created_business_owner(
        &self,
        owner_id: i64,
        business_id: i64,
    ) -> Result<(), ConsoleError>;

    async fn count_active_seats_for_business(&self, business_id: i64) -> Result<i64, ConsoleError>;
    async fn list_subscriptions(
        &self,
        limit: i64,
        offset: i64,
        status: &str,
    ) -> Result<(Vec<SubscriptionRow>, i64), ConsoleError>;
    async fn get_subscription_by_business(
        &self,
        business_id: i64,
    ) -> Result<SubscriptionRow, ConsoleError>;
    async fn upsert_subscription(
        &self,
        params: &SubscriptionWriteParams,
    ) -> Result<(), ConsoleError>;
    async fn delete_subscription(&self, id: i64) -> Result<(), ConsoleError>;

    async fn list_plans(&self) -> Result<Vec<PlanRow>, ConsoleError>;
    async fn update_plan(
        &self,
        id: i64,
        name: &str,
        price_per_seat_cents: i64,
        annual_price_per_seat_cents: i64,
        is_active: bool,
    ) -> Result<(), ConsoleError>;
    async fn list_plan_region_prices(&self) -> Result<Vec<PlanRegionPriceRow>, ConsoleError>;
    async fn upsert_plan_region_price(&self, row: &PlanRegionPriceRow) -> Result<(), ConsoleError>;
    async fn delete_plan_region_price(
        &self,
        plan_id: i64,
        region: &str,
    ) -> Result<bool, ConsoleError>;

    async fn list_grants(
        &self,
        limit: i64,
        offset: i64,
    ) -> Result<(Vec<GrantRow>, i64), ConsoleError>;
    async fn create_grant_and_activate_subscription(
        &self,
        business_id: i64,
        plan_id: i64,
        granted_by: i64,
        note: &str,
        expires_at: Option<NaiveDateTime>,
        subscription: &SubscriptionWriteParams,
    ) -> Result<i64, ConsoleError>;
    async fn get_grant(&self, id: i64) -> Result<GrantRow, ConsoleError>;
    async fn get_grant_business_id(&self, id: i64) -> Result<i64, ConsoleError>;
    async fn revoke_grant(&self, id: i64) -> Result<(), ConsoleError>;
    async fn delete_grant(&self, id: i64) -> Result<(), ConsoleError>;
    async fn get_stats(&self) -> Result<StatsRow, ConsoleError>;

    async fn list_addons(&self) -> Result<Vec<AddonCatalogRow>, ConsoleError>;
    async fn addon_exists(&self, addon_id: &str) -> Result<bool, ConsoleError>;
    async fn list_addon_grants(
        &self,
        limit: i64,
        offset: i64,
    ) -> Result<(Vec<AddonGrantRow>, i64), ConsoleError>;
    async fn create_addon_grant(
        &self,
        business_id: i64,
        addon_id: &str,
        granted_by: i64,
        note: &str,
        expires_at: Option<NaiveDateTime>,
        enabled_by_grant: bool,
    ) -> Result<i64, ConsoleError>;
    async fn get_addon_grant(&self, id: i64) -> Result<AddonGrantRow, ConsoleError>;
    async fn get_addon_grant_scope(&self, id: i64) -> Result<AddonGrantScopeRow, ConsoleError>;
    async fn revoke_addon_grant(&self, id: i64) -> Result<(), ConsoleError>;
    async fn delete_addon_grant(&self, id: i64) -> Result<(), ConsoleError>;
    async fn is_business_addon_enabled(
        &self,
        business_id: i64,
        addon_id: &str,
    ) -> Result<bool, ConsoleError>;
    async fn enable_business_addon(
        &self,
        business_id: i64,
        addon_id: &str,
    ) -> Result<(), ConsoleError>;
    async fn disable_business_addon(
        &self,
        business_id: i64,
        addon_id: &str,
    ) -> Result<(), ConsoleError>;
    async fn has_active_addon_grant(
        &self,
        business_id: i64,
        addon_id: &str,
    ) -> Result<bool, ConsoleError>;
    async fn adopt_addon_grant_enablement(
        &self,
        business_id: i64,
        addon_id: &str,
        removed_id: i64,
    ) -> Result<(), ConsoleError>;

    async fn list_recent_ai_cache_events(
        &self,
        cutoff: NaiveDateTime,
        limit: i64,
    ) -> Result<Vec<AiCacheEventRow>, ConsoleError>;
}

pub struct ConsoleService {
    repository: Arc<dyn ConsoleRepository>,
    backplane: Arc<Backplane>,
}

impl ConsoleService {
    pub fn new(repository: Arc<dyn ConsoleRepository>, backplane: Arc<Backplane>) -> Self {
        Self {
            repository,
            backplane,
        }
    }

    async fn invalidate(&self, patterns: &[String]) {
        self.backplane.invalidate(patterns).await;
    }

    async fn invalidate_console_scope(&self) {
        self.invalidate(&["cache:console:*".to_string()]).await;
    }

    async fn invalidate_user_scope(&self, user_id: i64) {
        self.invalidate(&[format!("cache:user:{user_id}:*")]).await;
    }

    fn subscription_scope_patterns(business_id: i64) -> Vec<String> {
        vec![
            format!("cache:subscription:business:{business_id}"),
            format!("cache:subscription:business:{business_id}:*"),
        ]
    }

    async fn invalidate_business_subscription_scope(&self, business_id: i64) {
        let mut patterns = Self::subscription_scope_patterns(business_id);
        patterns.push(format!("cache:user:*:business:{business_id}:me"));
        self.invalidate(&patterns).await;
    }

    async fn invalidate_business_addon_scope(&self, business_id: i64) {
        self.invalidate(&[
            format!("cache:addons:{business_id}:*"),
            format!("cache:business:{business_id}:*"),
        ])
        .await;
    }

    pub async fn list_resources(&self) -> Result<Vec<ResourceTableRow>, ConsoleError> {
        self.repository.list_resource_tables().await
    }

    pub async fn describe_resource(
        &self,
        table: &str,
    ) -> Result<(Vec<ResourceColumnRow>, String), ConsoleError> {
        self.repository.describe_resource_table(table).await
    }

    pub async fn list_resource_rows(
        &self,
        table: &str,
        mut limit: i64,
        mut offset: i64,
    ) -> Result<ResourceRowsResult, ConsoleError> {
        if limit <= 0 || limit > 200 {
            limit = 50;
        }
        if offset < 0 {
            offset = 0;
        }
        let result = self
            .repository
            .list_resource_rows(table, limit, offset)
            .await?;
        Ok(ResourceRowsResult {
            columns: result.columns,
            primary_key: result.primary_key,
            rows: result.rows,
            total: result.total,
        })
    }

    pub async fn get_resource_row(
        &self,
        table: &str,
        id: &str,
    ) -> Result<
        (
            BTreeMap<String, Option<String>>,
            Vec<ResourceColumnRow>,
            String,
        ),
        ConsoleError,
    > {
        self.repository.get_resource_row(table, id).await
    }

    pub async fn create_resource_row(
        &self,
        table: &str,
        values: &serde_json::Map<String, Value>,
    ) -> Result<i64, ConsoleError> {
        let result = self.repository.create_resource_row(table, values).await;
        self.invalidate_console_scope().await;
        result
    }

    pub async fn update_resource_row(
        &self,
        table: &str,
        id: &str,
        values: &serde_json::Map<String, Value>,
    ) -> Result<(), ConsoleError> {
        let result = self.repository.update_resource_row(table, id, values).await;
        self.invalidate_console_scope().await;
        result
    }

    pub async fn delete_resource_row(&self, table: &str, id: &str) -> Result<(), ConsoleError> {
        let result = self.repository.delete_resource_row(table, id).await;
        self.invalidate_console_scope().await;
        result
    }

    pub async fn get_stats(&self) -> Result<StatsRow, ConsoleError> {
        self.repository.get_stats().await
    }

    pub async fn list_users(
        &self,
        limit: i64,
        offset: i64,
        id: i64,
        email: &str,
        full_name: &str,
    ) -> Result<(Vec<UserRow>, i64), ConsoleError> {
        let email = email.trim().to_lowercase();
        let full_name = full_name.trim();
        self.repository
            .list_users(limit, offset, id, &email, full_name)
            .await
    }

    pub async fn get_user(&self, id: i64) -> Result<UserRow, ConsoleError> {
        self.repository.get_user_by_id(id).await
    }

    pub async fn create_user(
        &self,
        email: &str,
        password: &str,
        full_name: &str,
        is_console_admin: bool,
    ) -> Result<UserRow, ConsoleError> {
        let result = async {
            let hash = hash_password(password)?;
            let id = self
                .repository
                .create_user(email, &hash, full_name, is_console_admin)
                .await?;
            self.repository.get_user_by_id(id).await
        }
        .await;
        self.invalidate_console_scope().await;
        result
    }

    pub async fn update_user(
        &self,
        id: i64,
        full_name: &str,
        email: &str,
    ) -> Result<(), ConsoleError> {
        let result = self.repository.update_user(id, full_name, email).await;
        self.invalidate_console_scope().await;
        result
    }

    pub async fn ban_user(&self, id: i64, reason: &str) -> Result<(), ConsoleError> {
        let result = self.repository.ban_user(id, reason).await;
        self.invalidate_console_scope().await;
        result
    }

    pub async fn unban_user(&self, id: i64) -> Result<(), ConsoleError> {
        let result = self.repository.unban_user(id).await;
        self.invalidate_console_scope().await;
        result
    }

    pub async fn set_console_admin(&self, id: i64, is_admin: bool) -> Result<(), ConsoleError> {
        let result = self.repository.set_console_admin(id, is_admin).await;
        self.invalidate_console_scope().await;
        result
    }

    pub async fn delete_user(&self, actor_id: i64, id: i64) -> Result<DeletedUser, ConsoleError> {
        if actor_id > 0 && actor_id == id {
            return Err(ConsoleError::DeleteSelf);
        }
        let user = self.repository.get_user_by_id(id).await?;
        if user.is_console_admin {
            return Err(ConsoleError::DeleteConsoleAdmin);
        }
        self.repository.check_user_deletable(id).await?;

        for module in [
            "pos member locations",
            "pos users",
            "flow",
            "hr employees",
            "hr staff",
            "notifications",
            "caret",
        ] {
            if let Err(error) = self.repository.erase_user_data(module, id).await {
                return Err(ConsoleError::partly_erased(ConsoleError::Other(format!(
                    "{module}: {error}"
                ))));
            }
        }

        let deleted = self
            .repository
            .delete_user(id)
            .await
            .map_err(ConsoleError::partly_erased)?;

        self.invalidate_console_scope().await;
        self.invalidate_user_scope(id).await;
        for business_id in &deleted.deactivated_business_ids {
            self.invalidate_business_subscription_scope(*business_id)
                .await;
        }
        for business_id in deleted
            .deactivated_business_ids
            .iter()
            .chain(deleted.member_business_ids.iter())
        {
            self.invalidate(&[format!("cache:business:{business_id}:*")])
                .await;
        }
        for business_id in &deleted.seat_business_ids {
            if let Err(error) = self.repository.record_seat_change(*business_id).await {
                eprintln!("Failed to record seat change after deleting a user: {error}");
            } else {
                self.invalidate(&Self::subscription_scope_patterns(*business_id))
                    .await;
            }
        }
        Ok(deleted)
    }

    pub async fn list_businesses(
        &self,
        limit: i64,
        offset: i64,
        id: i64,
        name: &str,
        owner_id: i64,
    ) -> Result<(Vec<BusinessRow>, i64), ConsoleError> {
        let name = name.trim();
        self.repository
            .list_businesses(limit, offset, id, name, owner_id)
            .await
    }

    pub async fn update_business(&self, id: i64, name: &str) -> Result<(), ConsoleError> {
        let result = self.repository.update_business(id, name).await;
        self.invalidate_console_scope().await;
        result
    }

    pub async fn delete_business(&self, id: i64) -> Result<(), ConsoleError> {
        let result = self.repository.delete_business(id).await;
        self.invalidate_console_scope().await;
        if result.is_ok() {
            self.invalidate(&[
                format!("cache:business:{id}:*"),
                format!("cache:user:*:business:{id}:*"),
                format!("cache:menu:{id}:*"),
            ])
            .await;
        }
        result
    }

    pub async fn create_business_owner(
        &self,
        input: CreateBusinessOwnerInput,
    ) -> Result<CreateBusinessOwnerResult, ConsoleError> {
        let result = self.create_business_owner_inner(input).await;
        self.invalidate_console_scope().await;
        result
    }

    async fn create_business_owner_inner(
        &self,
        input: CreateBusinessOwnerInput,
    ) -> Result<CreateBusinessOwnerResult, ConsoleError> {
        let email = input.email.trim().to_lowercase();
        if email.is_empty() {
            return Err(ConsoleError::Other("owner email is required".into()));
        }
        if input.password.trim().is_empty() {
            return Err(ConsoleError::Other("password is required".into()));
        }
        if input.password.len() < 8 {
            return Err(ConsoleError::Other(
                "password must be at least 8 characters".into(),
            ));
        }
        let business_name = input.business_name.trim().to_string();
        if business_name.is_empty() {
            return Err(ConsoleError::Other("business name is required".into()));
        }
        let mut timezone = input.timezone.trim().to_string();
        if timezone.is_empty() {
            timezone = "UTC".to_string();
        }
        let mut currency = input.currency.trim().to_ascii_uppercase();
        if currency.is_empty() {
            currency = "USD".to_string();
        }
        let mut status = input.subscription_status.trim().to_ascii_lowercase();
        if status.is_empty() {
            status = if input.grant_days > 0 {
                "trial".to_string()
            } else {
                "active".to_string()
            };
        }
        if status != "active" && status != "trial" {
            return Err(ConsoleError::Other(
                "subscription status must be active or trial".into(),
            ));
        }
        if input.grant_days < 0 {
            return Err(ConsoleError::Other("grant days cannot be negative".into()));
        }
        if input.grant_plan && input.plan_id <= 0 {
            return Err(ConsoleError::Other(
                "plan is required when granting access".into(),
            ));
        }

        match self.repository.get_user_by_email(&email).await {
            Ok(_) => return Err(ConsoleError::Other("owner email already exists".into())),
            Err(ConsoleError::NoRows) => {}
            Err(error) => return Err(error),
        }
        let (_, total) = self
            .repository
            .list_businesses(1, 0, 0, &business_name, 0)
            .await?;
        if total > 0 {
            return Err(ConsoleError::Other("business name already exists".into()));
        }

        let hash = hash_password(&input.password)?;
        let created = self
            .repository
            .create_business_owner(&CreateBusinessOwnerParams {
                email: email.clone(),
                password_hash: hash,
                full_name: input.full_name.trim().to_string(),
                business_name: business_name.clone(),
                industry: input.industry.trim().to_string(),
                country: input.country.trim().to_string(),
                timezone,
                currency,
                grant_plan: input.grant_plan,
                plan_id: input.plan_id,
                subscription_status: status,
                grant_days: input.grant_days,
            })
            .await?;

        let full_name = input.full_name.trim();
        let fields: Vec<&str> = full_name.split_whitespace().collect();
        let mut first_name = fields.first().copied().unwrap_or("").to_string();
        let last_name = if fields.len() > 1 {
            fields[1..].join(" ")
        } else {
            String::new()
        };
        let email_for_provision = email;
        if first_name.is_empty() && last_name.is_empty() && !email_for_provision.is_empty() {
            match email_for_provision.split_once('@') {
                Some((local, _)) if !local.trim().is_empty() => {
                    first_name = local.trim().to_string()
                }
                _ => first_name = email_for_provision.clone(),
            }
        }
        let provision_result = self
            .repository
            .ensure_employee_for_user(
                created.business_id,
                created.owner_id,
                &first_name,
                &last_name,
                &email_for_provision,
            )
            .await;
        self.invalidate(&[format!("cache:hr_core:{}:*", created.business_id)])
            .await;
        if let Err(provision_error) = provision_result {
            let mut cleanup_errors = Vec::new();
            if let Err(error) = self
                .repository
                .delete_employee_for_user(created.business_id, created.owner_id)
                .await
            {
                cleanup_errors.push(format!("delete partially provisioned HR employee: {error}"));
            }
            self.invalidate(&[format!("cache:hr_core:{}:*", created.business_id)])
                .await;
            if let Err(error) = self
                .repository
                .delete_created_business_owner(created.owner_id, created.business_id)
                .await
            {
                cleanup_errors.push(format!("remove created owner and business: {error}"));
            }
            if cleanup_errors.is_empty() {
                return Err(ConsoleError::Other(provision_error.to_string()));
            }
            return Err(ConsoleError::Other(format!(
                "provision business owner employee: {provision_error}; compensation failed: {}",
                cleanup_errors.join("\n")
            )));
        }

        let owner = self.repository.get_user_by_id(created.owner_id).await?;
        let business = self
            .repository
            .get_business_by_id(created.business_id)
            .await?;
        let subscription = if created.subscription_id.is_some() {
            Some(
                self.repository
                    .get_subscription_by_business(created.business_id)
                    .await?,
            )
        } else {
            None
        };
        Ok(CreateBusinessOwnerResult {
            owner,
            business,
            subscription,
            message: "Owner and business created".to_string(),
        })
    }

    pub async fn get_subscription_for_user(
        &self,
        user_id: i64,
        business_id: i64,
    ) -> Result<SubscriptionRow, ConsoleError> {
        let business = match self.resolve_billing_business(user_id, business_id).await {
            Err(ConsoleError::NotOrganizationOwner) => return Err(ConsoleError::RecordNotFound),
            Err(error) => return Err(error),
            Ok(business) => business,
        };
        let subscription = self
            .repository
            .get_subscription_by_business(business.id)
            .await;
        match subscription {
            Err(ConsoleError::NoRows) => Err(ConsoleError::RecordNotFound),
            other => other,
        }
    }

    pub async fn list_subscriptions(
        &self,
        limit: i64,
        offset: i64,
        status: &str,
    ) -> Result<(Vec<SubscriptionRow>, i64), ConsoleError> {
        self.repository
            .list_subscriptions(limit, offset, status)
            .await
    }

    pub async fn upsert_subscription(
        &self,
        input: SubscriptionWriteInput,
    ) -> Result<(), ConsoleError> {
        let business = self
            .resolve_billing_business(input.owner_id, input.business_id)
            .await?;
        let mut input = input;
        input.business_id = business.id;
        let params = self.subscription_write_params(input).await?;
        let result = self.repository.upsert_subscription(&params).await;
        self.invalidate_console_scope().await;
        self.invalidate_business_subscription_scope(business.id)
            .await;
        result
    }

    async fn subscription_write_params(
        &self,
        input: SubscriptionWriteInput,
    ) -> Result<SubscriptionWriteParams, ConsoleError> {
        if input.business_id <= 0 || input.plan_id <= 0 {
            return Err(ConsoleError::InvalidSubscription(
                "business_id and plan_id are required".into(),
            ));
        }
        let status = normalize_subscription_status(&input.status)?;
        let mut seat_count = input.seat_count;
        if seat_count <= 0 {
            seat_count = self
                .repository
                .count_active_seats_for_business(input.business_id)
                .await?;
        }
        let mut trial_ends_at = input.trial_ends_at;
        let mut current_period_ends_at = input.current_period_ends_at;
        if let Some(days) = input.total_days {
            if days < 0 {
                return Err(ConsoleError::InvalidSubscription(
                    "total_days cannot be negative".into(),
                ));
            }
            let ends_at = Utc::now().naive_utc() + ChronoDuration::days(days);
            current_period_ends_at = Some(ends_at);
            if status == "trial" {
                trial_ends_at = Some(ends_at);
            }
        }
        Ok(SubscriptionWriteParams {
            business_id: input.business_id,
            plan_id: input.plan_id,
            status,
            seat_count,
            trial_ends_at,
            next_billing_date: input.next_billing_date,
            current_period_ends_at,
            paddle_subscription_id: nullable_input_string(&input.paddle_subscription_id),
            paddle_customer_id: nullable_input_string(&input.paddle_customer_id),
        })
    }

    pub async fn delete_subscription(&self, id: i64) -> Result<(), ConsoleError> {
        let result = self.repository.delete_subscription(id).await;
        self.invalidate_console_scope().await;
        result
    }

    pub async fn list_plans(&self) -> Result<Vec<PlanRow>, ConsoleError> {
        self.repository.list_plans().await
    }

    pub async fn update_plan(
        &self,
        id: i64,
        name: &str,
        price_per_seat_cents: i64,
        annual_price_per_seat_cents: i64,
        is_active: bool,
    ) -> Result<(), ConsoleError> {
        self.repository
            .update_plan(
                id,
                name,
                price_per_seat_cents,
                annual_price_per_seat_cents,
                is_active,
            )
            .await
    }

    pub async fn list_plan_region_prices(&self) -> Result<Vec<PlanRegionPriceRow>, ConsoleError> {
        self.repository.list_plan_region_prices().await
    }

    pub async fn upsert_plan_region_price(
        &self,
        row: PlanRegionPriceRow,
    ) -> Result<(), ConsoleError> {
        let row = normalize_region_price(row)?;
        self.repository.upsert_plan_region_price(&row).await
    }

    pub async fn delete_plan_region_price(
        &self,
        plan_id: i64,
        region: &str,
    ) -> Result<bool, ConsoleError> {
        let region = normalize_region(region);
        if region.is_empty() {
            return Err(ConsoleError::InvalidRegionPrice);
        }
        self.repository
            .delete_plan_region_price(plan_id, &region)
            .await
    }

    pub async fn list_grants(
        &self,
        limit: i64,
        offset: i64,
    ) -> Result<(Vec<GrantRow>, i64), ConsoleError> {
        self.repository.list_grants(limit, offset).await
    }

    pub async fn create_grant(
        &self,
        owner_id: i64,
        business_id: i64,
        plan_id: i64,
        granted_by: i64,
        note: &str,
        expires_at: Option<NaiveDateTime>,
    ) -> Result<GrantRow, ConsoleError> {
        let result = async {
            let business = self.resolve_billing_business(owner_id, business_id).await?;
            let result = async {
                let seat_count = self
                    .repository
                    .count_active_seats_for_business(business.id)
                    .await?;
                let id = self
                    .repository
                    .create_grant_and_activate_subscription(
                        business.id,
                        plan_id,
                        granted_by,
                        note,
                        expires_at,
                        &SubscriptionWriteParams {
                            business_id: business.id,
                            plan_id,
                            status: "active".to_string(),
                            seat_count,
                            trial_ends_at: None,
                            next_billing_date: None,
                            current_period_ends_at: expires_at,
                            paddle_subscription_id: None,
                            paddle_customer_id: None,
                        },
                    )
                    .await?;
                match self.repository.get_grant(id).await {
                    Ok(grant) => Ok(grant),
                    Err(_) => Ok(GrantRow {
                        id,
                        ..Default::default()
                    }),
                }
            }
            .await;
            self.invalidate_business_subscription_scope(business.id)
                .await;
            result
        }
        .await;
        self.invalidate_console_scope().await;
        result
    }

    pub async fn revoke_grant(&self, id: i64) -> Result<(), ConsoleError> {
        let result = async {
            let business_id = self.repository.get_grant_business_id(id).await.ok();
            let result = self.repository.revoke_grant(id).await;
            if let Some(business_id) = business_id.filter(|value| *value > 0) {
                self.invalidate_business_subscription_scope(business_id)
                    .await;
            }
            result
        }
        .await;
        self.invalidate_console_scope().await;
        result
    }

    pub async fn delete_grant(&self, id: i64) -> Result<(), ConsoleError> {
        let result = async {
            let business_id = self.repository.get_grant_business_id(id).await.ok();
            let result = self.repository.delete_grant(id).await;
            if let Some(business_id) = business_id.filter(|value| *value > 0) {
                self.invalidate_business_subscription_scope(business_id)
                    .await;
            }
            result
        }
        .await;
        self.invalidate_console_scope().await;
        result
    }

    pub async fn list_addons(&self) -> Result<Vec<AddonCatalogRow>, ConsoleError> {
        self.repository.list_addons().await
    }

    pub async fn list_addon_grants(
        &self,
        limit: i64,
        offset: i64,
    ) -> Result<(Vec<AddonGrantRow>, i64), ConsoleError> {
        self.repository.list_addon_grants(limit, offset).await
    }

    pub async fn create_addon_grant(
        &self,
        owner_id: i64,
        business_id: i64,
        addon_id: &str,
        granted_by: i64,
        note: &str,
        expires_at: Option<NaiveDateTime>,
    ) -> Result<AddonGrantRow, ConsoleError> {
        let result = async {
            if !self.repository.addon_exists(addon_id).await? {
                return Err(ConsoleError::AddonNotFound);
            }
            let business = self.resolve_billing_business(owner_id, business_id).await?;
            let result = async {
                let was_enabled = self
                    .repository
                    .is_business_addon_enabled(business.id, addon_id)
                    .await?;
                let enabled_by_grant = !was_enabled;
                let id = self
                    .repository
                    .create_addon_grant(
                        business.id,
                        addon_id,
                        granted_by,
                        note,
                        expires_at,
                        enabled_by_grant,
                    )
                    .await?;
                self.repository
                    .enable_business_addon(business.id, addon_id)
                    .await?;
                match self.repository.get_addon_grant(id).await {
                    Ok(grant) => Ok(grant),
                    Err(_) => Ok(AddonGrantRow {
                        id,
                        ..Default::default()
                    }),
                }
            }
            .await;
            self.invalidate_business_subscription_scope(business.id)
                .await;
            self.invalidate_business_addon_scope(business.id).await;
            result
        }
        .await;
        self.invalidate_console_scope().await;
        result
    }

    pub async fn revoke_addon_grant(&self, id: i64) -> Result<(), ConsoleError> {
        let result = async {
            let scope = self.repository.get_addon_grant_scope(id).await?;
            let result = async {
                self.repository.revoke_addon_grant(id).await?;
                if let Err(error) = self.adopt_addon_grant_enablement(&scope, id).await {
                    return Err(error);
                }
                self.cleanup_addon_grant_enablement(&scope).await
            }
            .await;
            self.invalidate_business_subscription_scope(scope.business_id)
                .await;
            self.invalidate_business_addon_scope(scope.business_id)
                .await;
            result
        }
        .await;
        self.invalidate_console_scope().await;
        result
    }

    pub async fn delete_addon_grant(&self, id: i64) -> Result<(), ConsoleError> {
        let result = async {
            let scope = self.repository.get_addon_grant_scope(id).await?;
            let result = async {
                self.repository.delete_addon_grant(id).await?;
                if let Err(error) = self.adopt_addon_grant_enablement(&scope, id).await {
                    return Err(error);
                }
                self.cleanup_addon_grant_enablement(&scope).await
            }
            .await;
            self.invalidate_business_subscription_scope(scope.business_id)
                .await;
            self.invalidate_business_addon_scope(scope.business_id)
                .await;
            result
        }
        .await;
        self.invalidate_console_scope().await;
        result
    }

    async fn adopt_addon_grant_enablement(
        &self,
        scope: &AddonGrantScopeRow,
        removed_id: i64,
    ) -> Result<(), ConsoleError> {
        if !scope.enabled_by_grant {
            return Ok(());
        }
        let has_active = self
            .repository
            .has_active_addon_grant(scope.business_id, &scope.addon_id)
            .await?;
        if !has_active {
            return Ok(());
        }
        self.repository
            .adopt_addon_grant_enablement(scope.business_id, &scope.addon_id, removed_id)
            .await
    }

    async fn cleanup_addon_grant_enablement(
        &self,
        scope: &AddonGrantScopeRow,
    ) -> Result<(), ConsoleError> {
        if !scope.enabled_by_grant {
            return Ok(());
        }
        let has_active = self
            .repository
            .has_active_addon_grant(scope.business_id, &scope.addon_id)
            .await?;
        if has_active {
            return Ok(());
        }
        self.repository
            .disable_business_addon(scope.business_id, &scope.addon_id)
            .await
    }

    async fn resolve_billing_business(
        &self,
        owner_id: i64,
        business_id: i64,
    ) -> Result<BusinessRow, ConsoleError> {
        if business_id > 0 {
            let business = self.repository.get_business_by_id(business_id).await?;
            if owner_id > 0 && business.owner_id != owner_id {
                return Err(ConsoleError::BusinessNotOwnedByUser);
            }
            return Ok(business);
        }
        if owner_id <= 0 {
            return Err(ConsoleError::BusinessRequired);
        }
        let businesses = self
            .repository
            .list_active_businesses_by_owner(owner_id)
            .await?;
        match businesses.len() {
            0 => Err(ConsoleError::NotOrganizationOwner),
            1 => Ok(businesses.into_iter().next().expect("one business")),
            _ => Err(ConsoleError::OwnerHasSeveralBusinesses),
        }
    }

    pub async fn ai_cache_analytics(&self) -> AiCacheAnalyticsSnapshot {
        let cutoff = (Utc::now() - ChronoDuration::days(AI_CACHE_EVENT_TTL_DAYS)).naive_utc();
        let events = tokio::time::timeout(
            Duration::from_millis(750),
            self.repository
                .list_recent_ai_cache_events(cutoff, AI_CACHE_MAX_EVENTS),
        )
        .await
        .ok()
        .and_then(Result::ok)
        .unwrap_or_default();
        if !events.is_empty() {
            let snapshot = snapshot_from_events(events);
            return with_analytics_source(snapshot, "mysql", true);
        }
        process_snapshot()
    }
}

fn hash_password(password: &str) -> Result<String, ConsoleError> {
    bcrypt::hash_with_result(password, 12)
        .map(|parts| parts.format_for_version(bcrypt::Version::TwoA))
        .map_err(|error| ConsoleError::Other(error.to_string()))
}

fn nullable_input_string(value: &str) -> Option<String> {
    let value = value.trim();
    if value.is_empty() {
        None
    } else {
        Some(value.to_string())
    }
}

fn normalize_subscription_status(status: &str) -> Result<String, ConsoleError> {
    let status = status.trim().to_ascii_lowercase();
    if status.is_empty() {
        return Ok("active".to_string());
    }
    match status.as_str() {
        "active" | "trial" | "cancelled" | "expired" => Ok(status),
        _ => Err(ConsoleError::InvalidSubscription(
            "status must be active, trial, cancelled, or expired".into(),
        )),
    }
}

fn format_go_time(value: DateTime<Utc>) -> String {
    let base = value.format("%Y-%m-%dT%H:%M:%S").to_string();
    let nanos = value.timestamp_subsec_nanos();
    if nanos == 0 {
        format!("{base}Z")
    } else {
        let fraction = format!("{nanos:09}");
        let trimmed = fraction.trim_end_matches('0');
        format!("{base}.{trimmed}Z")
    }
}

fn exact_cache_enabled() -> bool {
    match std::env::var("AI_RESPONSE_CACHE_ENABLED") {
        Ok(value) => !matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "0" | "false" | "off" | "no"
        ),
        Err(_) => true,
    }
}

fn parse_go_duration_seconds(raw: &str) -> Option<i64> {
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    let mut total_nanos: f64 = 0.0;
    let mut rest = raw;
    let mut consumed = false;
    while !rest.is_empty() {
        let number_end = rest
            .find(|character: char| {
                !(character.is_ascii_digit()
                    || character == '.'
                    || character == '+'
                    || character == '-')
            })
            .unwrap_or(rest.len());
        if number_end == 0 {
            return None;
        }
        let number: f64 = rest[..number_end].parse().ok()?;
        rest = &rest[number_end..];
        let unit_len = rest
            .find(|character: char| {
                character.is_ascii_digit()
                    || character == '.'
                    || character == '+'
                    || character == '-'
            })
            .unwrap_or(rest.len());
        let unit = &rest[..unit_len];
        if unit.is_empty() {
            return None;
        }
        rest = &rest[unit_len..];
        let multiplier = match unit {
            "ns" => 1.0,
            "us" | "µs" | "μs" => 1_000.0,
            "ms" => 1_000_000.0,
            "s" => 1_000_000_000.0,
            "m" => 60.0 * 1_000_000_000.0,
            "h" => 3600.0 * 1_000_000_000.0,
            _ => return None,
        };
        total_nanos += number * multiplier;
        consumed = true;
    }
    if !consumed || !total_nanos.is_finite() {
        return None;
    }
    Some((total_nanos / 1_000_000_000.0) as i64)
}

fn exact_ttl_seconds() -> i64 {
    match std::env::var("AI_RESPONSE_CACHE_TTL") {
        Ok(value) if !value.trim().is_empty() => parse_go_duration_seconds(&value)
            .filter(|seconds| {
                *seconds >= MIN_EXACT_TTL_SECONDS && *seconds <= MAX_EXACT_TTL_SECONDS
            })
            .unwrap_or(DEFAULT_EXACT_TTL_SECONDS),
        _ => DEFAULT_EXACT_TTL_SECONDS,
    }
}

fn policies_snapshot() -> Vec<AiCachePolicyStatus> {
    let ttl = exact_ttl_seconds();
    let enabled_env = exact_cache_enabled();
    ["ask", "support", "analyst", "agent"]
        .into_iter()
        .map(|mode| {
            let (enabled, reason) = if !enabled_env {
                (false, "exact cache disabled by AI_RESPONSE_CACHE_ENABLED")
            } else {
                match mode {
                    "agent" => (false, "agent mode may mutate data or call tools"),
                    "analyst" => (false, "analyst mode depends on live business data"),
                    _ => (true, "exact cache is enabled for tenant-scoped replay"),
                }
            };
            AiCachePolicyStatus {
                mode: mode.to_string(),
                enabled,
                reason: reason.to_string(),
                ttl_seconds: ttl,
            }
        })
        .collect()
}

struct NormalizedEvent {
    at: DateTime<Utc>,
    event: AiCacheEvent,
    estimated_savings: i32,
}

fn normalize_event(row: AiCacheEventRow) -> NormalizedEvent {
    let now = Utc::now();
    let at = row.occurred_at.map(|time| time.and_utc()).unwrap_or(now);
    let mode = match row.mode.trim().to_ascii_lowercase().as_str() {
        "agent" => "agent",
        "analyst" => "analyst",
        "support" => "support",
        _ => "ask",
    };
    let mut outcome = row.outcome.trim().to_string();
    if outcome.is_empty() {
        outcome = "error".to_string();
    }
    let clamp_i32 = |value: Option<i32>| value.unwrap_or(0).max(0);
    let prompt_chars = clamp_i32(row.prompt_chars);
    let response_chars = clamp_i32(row.response_chars);
    let provider_tokens = clamp_i32(row.provider_tokens);
    let estimated_savings_tokens = clamp_i32(row.estimated_savings_tokens);
    let latency_ms = row.latency_ms.unwrap_or(0).max(0);
    let formatted_at = format_go_time(at);
    NormalizedEvent {
        at,
        event: AiCacheEvent {
            at: formatted_at,
            outcome,
            mode: mode.to_string(),
            provider: row.provider.unwrap_or_default(),
            reason: row.reason.unwrap_or_default(),
            cache_key_preview: row.cache_key_preview.unwrap_or_default(),
            business_id: row.business_id.unwrap_or(0),
            user_id: row.user_id.unwrap_or(0),
            prompt_chars,
            response_chars,
            provider_tokens,
            estimated_savings_tokens,
            latency_ms,
        },
        estimated_savings: estimated_savings_tokens,
    }
}

fn breakdowns(counts: &BTreeMap<String, i64>) -> Vec<AiCacheBreakdown> {
    let mut items: Vec<AiCacheBreakdown> = counts
        .iter()
        .map(|(key, count)| AiCacheBreakdown {
            key: key.clone(),
            count: *count,
        })
        .collect();
    items.sort_by(|left, right| {
        right
            .count
            .cmp(&left.count)
            .then_with(|| left.key.cmp(&right.key))
    });
    items
}

fn snapshot_from_events(rows: Vec<AiCacheEventRow>) -> AiCacheAnalyticsSnapshot {
    let mut events: Vec<NormalizedEvent> = rows.into_iter().map(normalize_event).collect();
    events.sort_by(|left, right| right.at.cmp(&left.at));
    let window_started_at = events
        .last()
        .map(|event| format_go_time(event.at.to_owned()))
        .unwrap_or_else(|| "0001-01-01T00:00:00Z".to_string());
    let mut totals = AiCacheTotals::default();
    let mut outcomes: BTreeMap<String, i64> = BTreeMap::new();
    let mut modes: BTreeMap<String, i64> = BTreeMap::new();
    let mut recent: Vec<AiCacheEvent> = Vec::new();
    for normalized in events.into_iter().rev() {
        let event = &normalized.event;
        *outcomes.entry(event.outcome.clone()).or_default() += 1;
        if !event.mode.is_empty() {
            *modes.entry(event.mode.clone()).or_default() += 1;
        }
        match event.outcome.as_str() {
            "hit" => {
                totals.lookups += 1;
                totals.hits += 1;
                totals.tokens_saved += normalized.estimated_savings as i64;
            }
            "miss" => {
                totals.lookups += 1;
                totals.misses += 1;
            }
            "skip" => {
                totals.lookups += 1;
                totals.skips += 1;
            }
            "write" => {
                totals.writes += 1;
                totals.provider_tokens += event.provider_tokens as i64;
                totals.response_bytes += event.response_chars as i64;
            }
            "error" => {
                totals.errors += 1;
            }
            _ => {}
        }
        if event.latency_ms > 0 {
            totals.total_latency_ms += event.latency_ms;
            totals.latency_samples += 1;
        }
        recent.insert(0, event.clone());
        if recent.len() > AI_CACHE_MAX_RECENT {
            recent.truncate(AI_CACHE_MAX_RECENT);
        }
    }
    let hit_miss = totals.hits + totals.misses;
    let hit_rate = if hit_miss > 0 {
        totals.hits as f64 / hit_miss as f64
    } else {
        0.0
    };
    let average_latency_ms = if totals.latency_samples > 0 {
        totals.total_latency_ms / totals.latency_samples
    } else {
        0
    };
    AiCacheAnalyticsSnapshot {
        generated_at: format_go_time(Utc::now()),
        window_started_at,
        cache_version: AI_CACHE_VERSION.to_string(),
        exact_cache_enabled: exact_cache_enabled(),
        analytics_source: "process".to_string(),
        analytics_durable: false,
        hit_rate,
        average_latency_ms,
        totals,
        outcomes: breakdowns(&outcomes),
        modes: breakdowns(&modes),
        policies: policies_snapshot(),
        recent,
    }
}

fn process_snapshot() -> AiCacheAnalyticsSnapshot {
    AiCacheAnalyticsSnapshot {
        generated_at: format_go_time(Utc::now()),
        window_started_at: format_go_time((*PROCESS_STARTED_AT).to_owned()),
        cache_version: AI_CACHE_VERSION.to_string(),
        exact_cache_enabled: exact_cache_enabled(),
        analytics_source: "process".to_string(),
        analytics_durable: false,
        hit_rate: 0.0,
        average_latency_ms: 0,
        totals: AiCacheTotals::default(),
        outcomes: Vec::new(),
        modes: Vec::new(),
        policies: policies_snapshot(),
        recent: Vec::new(),
    }
}

fn with_analytics_source(
    mut snapshot: AiCacheAnalyticsSnapshot,
    source: &str,
    durable: bool,
) -> AiCacheAnalyticsSnapshot {
    snapshot.analytics_source = source.to_string();
    snapshot.analytics_durable = durable;
    snapshot
}

#[allow(dead_code)]
fn _unused_imports() {
    let _ = is_writable_column;
    let _ = parse_optional_time;
    let _ = FREE_INCLUDED_SEAT_LIMIT;
    let _ = BusinessRef::default();
}
