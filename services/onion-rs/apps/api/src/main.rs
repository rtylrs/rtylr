mod auth;
mod probe;

use std::net::SocketAddr;
use std::sync::Arc;

use axum::extract::State;
use axum::http::StatusCode;
use axum::middleware::{from_fn, from_fn_with_state};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use onion_activity::application::{ActivityService, TenantResolver as ActivityTenantResolver};
use onion_activity::infrastructure::{ActorNameReader, SqlxActivityRepository};
use onion_aiquota::application::QuotaService;
use onion_aiquota::infrastructure::SqlxQuotaRepository;
use onion_booking_appointments::application::{
    BookingAppointmentsService, BookingAppointmentsTenantResolver,
};
use onion_booking_appointments::infrastructure::SqlxAppointmentRepository;
use onion_booking_calendar::application::{BookingCalendarService, BookingCalendarTenantResolver};
use onion_booking_calendar::infrastructure::SqlxCalendarRepository;
use onion_booking_dashboard::application::{
    BookingDashboardService, BookingDashboardTenantResolver,
};
use onion_booking_dashboard::infrastructure::SqlxBookingDashboardRepository;
use onion_booking_reminders::application::{
    BookingRemindersService, BookingRemindersTenantResolver,
};
use onion_booking_reminders::infrastructure::SqlxReminderRepository;
use onion_booking_resources::application::{
    BookingResourcesService, BookingResourcesTenantResolver,
};
use onion_booking_resources::infrastructure::SqlxResourceRepository;
use onion_booking_services::application::{
    BookingServicesDomainService, BookingServicesTenantResolver,
};
use onion_booking_services::infrastructure::SqlxBookingServiceRepository;
use onion_booking_waitlist::application::{BookingWaitlistService, BookingWaitlistTenantResolver};
use onion_booking_waitlist::infrastructure::SqlxWaitlistRepository;
use onion_crm_feedback::application::FeedbackService;
use onion_crm_feedback::application::FeedbackTenantResolver;
use onion_crm_feedback::infrastructure::SqlxFeedbackRepository;
use onion_crm_settings::application::CrmSettingsService;
use onion_crm_settings::application::CrmSettingsTenantResolver;
use onion_crm_settings::infrastructure::SqlxCrmSettingsRepository;
use onion_crm_templates::application::{TemplatesService, TemplatesTenantResolver};
use onion_crm_templates::infrastructure::SqlxTemplateRepository;
use onion_erp_price_lists::application::{PriceListService, PriceListTenantResolver};
use onion_erp_price_lists::infrastructure::SqlxPriceListRepository;
use onion_erp_settings::application::ErpSettingsService;
use onion_erp_settings::application::ErpSettingsTenantResolver;
use onion_erp_settings::infrastructure::SqlxErpSettingsRepository;
use onion_flow_settings::application::{FlowSettingsService, FlowSettingsTenantResolver};
use onion_flow_settings::infrastructure::SqlxSettingsRepository as SqlxFlowSettingsRepository;
use onion_hr_benefits::application::{BenefitsService, BenefitsTenantResolver};
use onion_hr_benefits::infrastructure::SqlxBenefitRepository;
use onion_hr_dashboard::application::{HrDashboardService, HrDashboardTenantResolver};
use onion_hr_dashboard::infrastructure::SqlxHrDashboardRepository;
use onion_hr_departments::application::{DepartmentsService, DepartmentsTenantResolver};
use onion_hr_departments::infrastructure::SqlxDepartmentRepository;
use onion_hr_documents::application::{DocumentsService, DocumentsTenantResolver};
use onion_hr_documents::infrastructure::SqlxDocumentRepository;
use onion_hr_one_on_ones::application::{OneOnOnesService, OneOnOnesTenantResolver};
use onion_hr_one_on_ones::infrastructure::SqlxOneOnOneRepository;
use onion_hr_reviews::application::{ReviewsService, ReviewsTenantResolver};
use onion_hr_reviews::infrastructure::SqlxReviewRepository;
use onion_hr_setup::application::{SetupService, SetupTenantResolver};
use onion_hr_setup::infrastructure::SqlxSetupRepository;
use onion_hr_timesheets::application::{TimesheetsService, TimesheetsTenantResolver};
use onion_hr_timesheets::infrastructure::SqlxTimesheetRepository;
use onion_hr_training::application::{TrainingService, TrainingTenantResolver};
use onion_hr_training::infrastructure::SqlxTrainingRepository;
use onion_hub_onboarding::application::OnboardingService;
use onion_hub_onboarding::infrastructure::SqlxOnboardingRepository;
use onion_identity::application::IdentityService;
use onion_identity::infrastructure::IdentityRepository;
use onion_integrations::application::{IntegrationsService, IntegrationsTenantResolver};
use onion_integrations::infrastructure::SqlxIntegrationRepository;
use onion_organization_addons::application::AddonsService;
use onion_organization_addons::infrastructure::SqlxAddonRepository;
use onion_organization_apps::application::{AppsService, AppsTenantResolver};
use onion_organization_apps::infrastructure::SqlxAppRepository;
use onion_organization_billing::application::BillingService;
use onion_organization_billing::infrastructure::SqlxBillingRepository;
use onion_platform::config::{self, AppConfig};
use onion_platform::database::Database;
use onion_platform::http::{
    cors_middleware, json_response, raw_json_response, recover_middleware,
    security_headers_middleware,
};
use onion_pos_cash_movements::application::{CashMovementsService, CashMovementsTenantResolver};
use onion_pos_cash_movements::infrastructure::SqlxCashMovementRepository;
use onion_pos_combos::application::{CombosService, CombosTenantResolver};
use onion_pos_combos::infrastructure::SqlxComboRepository;
use onion_pos_dashboard::application::{DashboardService, DashboardTenantResolver};
use onion_pos_dashboard::infrastructure::SqlxDashboardRepository;
use onion_pos_day_summary::application::{DaySummaryService, DaySummaryTenantResolver};
use onion_pos_day_summary::infrastructure::SqlxDaySummaryRepository;
use onion_pos_floors::application::{FloorsService, FloorsTenantResolver};
use onion_pos_floors::infrastructure::SqlxFloorRepository;
use onion_pos_kds::application::{KdsService, KdsTenantResolver};
use onion_pos_kds::infrastructure::SqlxKdsRepository;
use onion_pos_loyalty::application::{LoyaltyService, LoyaltyTenantResolver};
use onion_pos_loyalty::infrastructure::SqlxLoyaltyRepository;
use onion_pos_modifiers::application::{ModifiersService, ModifiersTenantResolver};
use onion_pos_modifiers::infrastructure::SqlxModifierRepository;
use onion_pos_settings::application::PosSettingsService;
use onion_pos_settings::infrastructure::SqlxSettingsRepository;
use onion_pos_tables::application::{TablesService, TablesTenantResolver};
use onion_pos_tables::infrastructure::SqlxTableRepository;
use onion_store_checkout::application::{StoreCheckoutService, StoreCheckoutTenantResolver};
use onion_store_checkout::infrastructure::SqlxCheckoutRepository;
use onion_store_payments::application::{StorePaymentsService, StorePaymentsTenantResolver};
use onion_store_payments::infrastructure::SqlxPaymentMethodRepository;
use onion_store_shipping::application::{StoreShippingService, StoreShippingTenantResolver};
use onion_store_shipping::infrastructure::SqlxShippingMethodRepository;
use onion_store_storefronts::application::{StorefrontsService, StorefrontsTenantResolver};
use onion_store_storefronts::infrastructure::SqlxStorefrontRepository;
use onion_store_themes::application::{StoreThemesService, StoreThemesTenantResolver};
use onion_store_themes::infrastructure::SqlxThemeRepository;
use onion_support_canned::application::SupportCannedService;
use onion_support_canned::infrastructure::SqlxCannedResponseRepository;
use onion_support_customers::application::SupportCustomersService;
use onion_support_customers::infrastructure::SqlxCustomerRepository;
use onion_support_inbox::application::SupportInboxService;
use onion_support_inbox::infrastructure::SqlxInboxRepository;
use onion_support_knowledge::application::SupportKnowledgeService;
use onion_support_knowledge::infrastructure::SqlxArticleRepository;
use onion_support_settings::application::{SettingsTenantResolver, SupportSettingsService};
use onion_support_settings::infrastructure::SqlxSupportSettingsRepository;
use onion_support_tickets::application::SupportTicketsService;
use onion_support_tickets::infrastructure::SqlxTicketRepository;
use serde::Serialize;

const GO_RUNTIME_VERSION: &str = "go1.27.3";

#[derive(Clone)]
struct AppState {
    config: Arc<AppConfig>,
    database: Database,
}

struct IdentityAdapter(Arc<IdentityService>);

#[async_trait::async_trait]
impl ActorNameReader for IdentityAdapter {
    async fn business_user_name(&self, business_id: i64, user_id: i64) -> Result<String, String> {
        self.0.business_user_name(business_id, user_id).await
    }
}

#[async_trait::async_trait]
impl ActivityTenantResolver for IdentityAdapter {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.0.resolve_business_id(business_id, user_id).await
    }
}

#[async_trait::async_trait]
impl FeedbackTenantResolver for IdentityAdapter {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.0.resolve_business_id(business_id, user_id).await
    }
}

#[async_trait::async_trait]
impl SettingsTenantResolver for IdentityAdapter {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.0.resolve_business_id(business_id, user_id).await
    }
}

#[async_trait::async_trait]
impl CrmSettingsTenantResolver for IdentityAdapter {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.0.resolve_business_id(business_id, user_id).await
    }
}

#[async_trait::async_trait]
impl TemplatesTenantResolver for IdentityAdapter {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.0.resolve_business_id(business_id, user_id).await
    }
}

#[async_trait::async_trait]
impl ErpSettingsTenantResolver for IdentityAdapter {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.0.resolve_business_id(business_id, user_id).await
    }
}

#[async_trait::async_trait]
impl BookingDashboardTenantResolver for IdentityAdapter {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.0.resolve_business_id(business_id, user_id).await
    }
}

#[async_trait::async_trait]
impl BookingCalendarTenantResolver for IdentityAdapter {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.0.resolve_business_id(business_id, user_id).await
    }
}

#[async_trait::async_trait]
impl BookingAppointmentsTenantResolver for IdentityAdapter {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.0.resolve_business_id(business_id, user_id).await
    }
}

#[async_trait::async_trait]
impl PriceListTenantResolver for IdentityAdapter {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.0.resolve_business_id(business_id, user_id).await
    }
}

#[async_trait::async_trait]
impl BookingRemindersTenantResolver for IdentityAdapter {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.0.resolve_business_id(business_id, user_id).await
    }
}

#[async_trait::async_trait]
impl BookingResourcesTenantResolver for IdentityAdapter {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.0.resolve_business_id(business_id, user_id).await
    }
}

#[async_trait::async_trait]
impl BookingServicesTenantResolver for IdentityAdapter {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.0.resolve_business_id(business_id, user_id).await
    }
}

#[async_trait::async_trait]
impl BookingWaitlistTenantResolver for IdentityAdapter {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.0.resolve_business_id(business_id, user_id).await
    }
}

#[async_trait::async_trait]
impl IntegrationsTenantResolver for IdentityAdapter {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.0.resolve_business_id(business_id, user_id).await
    }
}

#[async_trait::async_trait]
impl FlowSettingsTenantResolver for IdentityAdapter {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.0.resolve_business_id(business_id, user_id).await
    }
}

#[async_trait::async_trait]
impl TimesheetsTenantResolver for IdentityAdapter {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.0.resolve_business_id(business_id, user_id).await
    }
}

#[async_trait::async_trait]
impl OneOnOnesTenantResolver for IdentityAdapter {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.0.resolve_business_id(business_id, user_id).await
    }
}

#[async_trait::async_trait]
impl ReviewsTenantResolver for IdentityAdapter {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.0.resolve_business_id(business_id, user_id).await
    }
}

#[async_trait::async_trait]
impl SetupTenantResolver for IdentityAdapter {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.0.resolve_business_id(business_id, user_id).await
    }
}

#[async_trait::async_trait]
impl DocumentsTenantResolver for IdentityAdapter {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.0.resolve_business_id(business_id, user_id).await
    }
}

#[async_trait::async_trait]
impl DepartmentsTenantResolver for IdentityAdapter {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.0.resolve_business_id(business_id, user_id).await
    }
}

#[async_trait::async_trait]
impl HrDashboardTenantResolver for IdentityAdapter {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.0.resolve_business_id(business_id, user_id).await
    }
}

#[async_trait::async_trait]
impl BenefitsTenantResolver for IdentityAdapter {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.0.resolve_business_id(business_id, user_id).await
    }
}

#[async_trait::async_trait]
impl AppsTenantResolver for IdentityAdapter {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.0.resolve_business_id(business_id, user_id).await
    }
}

#[async_trait::async_trait]
impl DaySummaryTenantResolver for IdentityAdapter {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.0.resolve_business_id(business_id, user_id).await
    }
}

#[async_trait::async_trait]
impl CombosTenantResolver for IdentityAdapter {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.0.resolve_business_id(business_id, user_id).await
    }
}

#[async_trait::async_trait]
impl CashMovementsTenantResolver for IdentityAdapter {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.0.resolve_business_id(business_id, user_id).await
    }
}

#[async_trait::async_trait]
impl FloorsTenantResolver for IdentityAdapter {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.0.resolve_business_id(business_id, user_id).await
    }
}

#[async_trait::async_trait]
impl ModifiersTenantResolver for IdentityAdapter {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.0.resolve_business_id(business_id, user_id).await
    }
}

#[async_trait::async_trait]
impl LoyaltyTenantResolver for IdentityAdapter {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.0.resolve_business_id(business_id, user_id).await
    }
}

#[async_trait::async_trait]
impl KdsTenantResolver for IdentityAdapter {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.0.resolve_business_id(business_id, user_id).await
    }
}

#[async_trait::async_trait]
impl TablesTenantResolver for IdentityAdapter {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.0.resolve_business_id(business_id, user_id).await
    }
}

#[async_trait::async_trait]
impl TrainingTenantResolver for IdentityAdapter {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.0.resolve_business_id(business_id, user_id).await
    }
}

#[async_trait::async_trait]
impl StoreThemesTenantResolver for IdentityAdapter {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.0.resolve_business_id(business_id, user_id).await
    }
}

#[async_trait::async_trait]
impl StorefrontsTenantResolver for IdentityAdapter {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.0.resolve_business_id(business_id, user_id).await
    }
}

#[async_trait::async_trait]
impl StorePaymentsTenantResolver for IdentityAdapter {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.0.resolve_business_id(business_id, user_id).await
    }
}

#[async_trait::async_trait]
impl StoreCheckoutTenantResolver for IdentityAdapter {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.0.resolve_business_id(business_id, user_id).await
    }
}

#[async_trait::async_trait]
impl StoreShippingTenantResolver for IdentityAdapter {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.0.resolve_business_id(business_id, user_id).await
    }
}

fn build_version() -> &'static str {
    option_env!("VERSION").unwrap_or("dev")
}

fn build_commit() -> &'static str {
    option_env!("COMMIT").unwrap_or("unknown")
}

fn build_time() -> &'static str {
    option_env!("BUILD_TIME").unwrap_or("unknown")
}

#[derive(Serialize)]
struct VersionResponse {
    version: &'static str,
    commit: &'static str,
    build_time: &'static str,
    go_version: &'static str,
}

#[tokio::main]
async fn main() {
    config::load_dotenv();

    if let Err(error) = config::load_and_validate() {
        eprintln!("Configuration validation failed: {error}");
        std::process::exit(1);
    }

    loop {
        match run_server().await {
            Ok(()) => break,
            Err(error) => {
                eprintln!("API server crashed, restarting in 5 seconds..: {error}");
                tokio::time::sleep(std::time::Duration::from_secs(5)).await;
            }
        }
    }
}

async fn run_server() -> Result<(), String> {
    let config = config::global()
        .cloned()
        .ok_or_else(|| "configuration was not initialized".to_string())?;

    let database = Database::connect(&config).await?;

    let probe_stop = Arc::new(tokio::sync::Notify::new());
    let probe_db = database.clone();
    let _probe_handle = probe::start(probe_db, probe_stop.clone()).await?;

    let state = AppState {
        config: Arc::new(config.clone()),
        database,
    };

    let cache_service = Arc::new(onion_cache::application::CacheService::new(Arc::new(
        onion_cache::application::NoopCacheInvalidator,
    )));
    let cache_router =
        onion_cache::api::default_router(cache_service, config.internal_token.clone());
    let websitelead_repo = Arc::new(onion_websitelead::infrastructure::SqlxLeadRepository::new(
        state.database.pool().clone(),
    ));
    let websitelead_service = Arc::new(onion_websitelead::application::WebsiteLeadService::new(
        websitelead_repo,
        Arc::new(onion_websitelead::application::NoopLeadNotifier),
    ));
    let websitelead_router = onion_websitelead::api::router(websitelead_service);
    let identity_service = Arc::new(IdentityService::new(
        IdentityRepository::new(state.database.pool().clone()),
        config.jwt_secret.clone(),
        config.jwt_duration,
    ));
    let identity_adapter = Arc::new(IdentityAdapter(identity_service.clone()));
    let activity_repo = Arc::new(
        SqlxActivityRepository::new(state.database.pool().clone())
            .with_actor_names(identity_adapter.clone()),
    );
    let activity_service = Arc::new(ActivityService::new(
        activity_repo,
        identity_adapter.clone(),
    ));
    let activity_router = onion_activity::api::router(activity_service);
    let quota_repo = Arc::new(SqlxQuotaRepository::new(state.database.pool().clone()));
    let quota_service = Arc::new(QuotaService::new(quota_repo.clone(), quota_repo));
    let quota_router = onion_aiquota::api::router(quota_service);
    let feedback_repo = Arc::new(SqlxFeedbackRepository::new(state.database.pool().clone()));
    let feedback_service = Arc::new(FeedbackService::new(
        feedback_repo,
        identity_adapter.clone(),
    ));
    let feedback_router = onion_crm_feedback::api::router(feedback_service);
    let support_settings_repo = Arc::new(SqlxSupportSettingsRepository::new(
        state.database.pool().clone(),
    ));
    let support_settings_service = Arc::new(SupportSettingsService::new(
        support_settings_repo,
        identity_adapter.clone(),
    ));
    let support_settings_router = onion_support_settings::api::router(support_settings_service);
    let crm_settings_repo = Arc::new(SqlxCrmSettingsRepository::new(
        state.database.pool().clone(),
    ));
    let crm_settings_service = Arc::new(CrmSettingsService::new(
        crm_settings_repo,
        identity_adapter.clone(),
    ));
    let crm_settings_router = onion_crm_settings::api::router(crm_settings_service);
    let template_repo = Arc::new(SqlxTemplateRepository::new(state.database.pool().clone()));
    let template_service = Arc::new(TemplatesService::new(
        template_repo,
        identity_adapter.clone(),
    ));
    let template_router = onion_crm_templates::api::router(template_service);
    let erp_settings_repo = Arc::new(SqlxErpSettingsRepository::new(
        state.database.pool().clone(),
    ));
    let erp_settings_service = Arc::new(ErpSettingsService::new(
        erp_settings_repo,
        identity_adapter.clone(),
    ));
    let erp_settings_router = onion_erp_settings::api::router(erp_settings_service);
    let booking_dashboard_repo = Arc::new(SqlxBookingDashboardRepository::new(
        state.database.pool().clone(),
    ));
    let booking_dashboard_service = Arc::new(BookingDashboardService::new(
        booking_dashboard_repo,
        identity_adapter.clone(),
    ));
    let booking_dashboard_router = onion_booking_dashboard::api::router(booking_dashboard_service);
    let calendar_repo = Arc::new(SqlxCalendarRepository::new(state.database.pool().clone()));
    let calendar_service = Arc::new(BookingCalendarService::new(
        calendar_repo,
        identity_adapter.clone(),
    ));
    let calendar_router = onion_booking_calendar::api::router(calendar_service);
    let appointment_repo = Arc::new(SqlxAppointmentRepository::new(
        state.database.pool().clone(),
    ));
    let appointment_service = Arc::new(BookingAppointmentsService::new(
        appointment_repo,
        identity_adapter.clone(),
    ));
    let appointment_router = onion_booking_appointments::api::router(appointment_service);
    let price_list_repo = Arc::new(SqlxPriceListRepository::new(state.database.pool().clone()));
    let price_list_service = Arc::new(PriceListService::new(
        price_list_repo,
        identity_adapter.clone(),
    ));
    let price_list_router = onion_erp_price_lists::api::router(price_list_service);
    let reminder_repo = Arc::new(SqlxReminderRepository::new(state.database.pool().clone()));
    let reminder_service = Arc::new(BookingRemindersService::new(
        reminder_repo,
        identity_adapter.clone(),
    ));
    let reminder_router = onion_booking_reminders::api::router(reminder_service);
    let resource_repo = Arc::new(SqlxResourceRepository::new(state.database.pool().clone()));
    let resource_service = Arc::new(BookingResourcesService::new(
        resource_repo,
        identity_adapter.clone(),
    ));
    let resource_router = onion_booking_resources::api::router(resource_service);
    let booking_service_repo = Arc::new(SqlxBookingServiceRepository::new(
        state.database.pool().clone(),
    ));
    let booking_service_service = Arc::new(BookingServicesDomainService::new(
        booking_service_repo,
        identity_adapter.clone(),
    ));
    let booking_service_router = onion_booking_services::api::router(booking_service_service);
    let waitlist_repo = Arc::new(SqlxWaitlistRepository::new(state.database.pool().clone()));
    let waitlist_service = Arc::new(BookingWaitlistService::new(
        waitlist_repo,
        identity_adapter.clone(),
    ));
    let waitlist_router = onion_booking_waitlist::api::router(waitlist_service);
    let integration_repo = Arc::new(SqlxIntegrationRepository::new(
        state.database.pool().clone(),
    ));
    let integration_service = Arc::new(IntegrationsService::new(
        integration_repo,
        identity_adapter.clone(),
    ));
    let integration_router = onion_integrations::api::router(integration_service);
    let flow_settings_repo = Arc::new(SqlxFlowSettingsRepository::new(
        state.database.pool().clone(),
    ));
    let flow_settings_service = Arc::new(FlowSettingsService::new(
        flow_settings_repo,
        identity_adapter.clone(),
    ));
    let flow_settings_router = onion_flow_settings::api::router(flow_settings_service);
    let timesheet_repo = Arc::new(SqlxTimesheetRepository::new(state.database.pool().clone()));
    let timesheet_service = Arc::new(TimesheetsService::new(
        timesheet_repo,
        identity_adapter.clone(),
    ));
    let hr_timesheet_router = onion_hr_timesheets::api::router(timesheet_service);
    let one_on_one_repo = Arc::new(SqlxOneOnOneRepository::new(state.database.pool().clone()));
    let one_on_one_service = Arc::new(OneOnOnesService::new(
        one_on_one_repo,
        identity_adapter.clone(),
    ));
    let hr_one_on_one_router = onion_hr_one_on_ones::api::router(one_on_one_service);
    let review_repo = Arc::new(SqlxReviewRepository::new(state.database.pool().clone()));
    let review_service = Arc::new(ReviewsService::new(review_repo, identity_adapter.clone()));
    let hr_reviews_router = onion_hr_reviews::api::router(review_service);
    let hr_setup_repo = Arc::new(SqlxSetupRepository::new(state.database.pool().clone()));
    let hr_setup_service = Arc::new(SetupService::new(hr_setup_repo, identity_adapter.clone()));
    let hr_setup_router = onion_hr_setup::api::router(hr_setup_service);
    let hub_onboarding_repo =
        Arc::new(SqlxOnboardingRepository::new(state.database.pool().clone()));
    let hub_onboarding_service = Arc::new(OnboardingService::new(hub_onboarding_repo));
    let hub_onboarding_router = onion_hub_onboarding::api::router(hub_onboarding_service);
    let hr_document_repo = Arc::new(SqlxDocumentRepository::new(state.database.pool().clone()));
    let hr_document_service = Arc::new(DocumentsService::new(
        hr_document_repo,
        identity_adapter.clone(),
    ));
    let hr_document_router = onion_hr_documents::api::router(hr_document_service);
    let hr_department_repo = Arc::new(SqlxDepartmentRepository::new(state.database.pool().clone()));
    let hr_department_service = Arc::new(DepartmentsService::new(
        hr_department_repo,
        identity_adapter.clone(),
    ));
    let hr_department_router = onion_hr_departments::api::router(hr_department_service);
    let hr_dashboard_repo = Arc::new(SqlxHrDashboardRepository::new(
        state.database.pool().clone(),
    ));
    let hr_dashboard_service = Arc::new(HrDashboardService::new(
        hr_dashboard_repo,
        identity_adapter.clone(),
    ));
    let hr_dashboard_router = onion_hr_dashboard::api::router(hr_dashboard_service);
    let hr_benefits_repo = Arc::new(SqlxBenefitRepository::new(state.database.pool().clone()));
    let hr_benefits_service = Arc::new(BenefitsService::new(
        hr_benefits_repo,
        identity_adapter.clone(),
    ));
    let hr_benefits_router = onion_hr_benefits::api::router(hr_benefits_service);
    let training_repo = Arc::new(SqlxTrainingRepository::new(state.database.pool().clone()));
    let training_service = Arc::new(TrainingService::new(
        training_repo,
        identity_adapter.clone(),
    ));
    let hr_training_router = onion_hr_training::api::router(training_service);
    let billing_repo = Arc::new(SqlxBillingRepository::new(state.database.pool().clone()));
    let billing_service = Arc::new(BillingService::new(billing_repo));
    let billing_router = onion_organization_billing::api::router(billing_service);
    let addons_repo = Arc::new(SqlxAddonRepository::new(state.database.pool().clone()));
    let addons_service = Arc::new(AddonsService::new(addons_repo));
    let addons_router = onion_organization_addons::api::router(addons_service);
    let apps_repo = Arc::new(SqlxAppRepository::new(state.database.pool().clone()));
    let apps_service = Arc::new(AppsService::new(apps_repo, identity_adapter.clone()));
    let apps_router = onion_organization_apps::api::router(apps_service);
    let day_summary_repo = Arc::new(SqlxDaySummaryRepository::new(state.database.pool().clone()));
    let day_summary_service = Arc::new(DaySummaryService::new(
        day_summary_repo,
        identity_adapter.clone(),
    ));
    let day_summary_router = onion_pos_day_summary::api::router(day_summary_service);
    let pos_dashboard_repo = Arc::new(SqlxDashboardRepository::new(state.database.pool().clone()));
    let pos_dashboard_service = Arc::new(DashboardService::new(
        pos_dashboard_repo,
        identity_adapter.clone(),
    ));
    let pos_dashboard_router = onion_pos_dashboard::api::router(pos_dashboard_service);
    let combo_repo = Arc::new(SqlxComboRepository::new(state.database.pool().clone()));
    let combo_service = Arc::new(CombosService::new(combo_repo, identity_adapter.clone()));
    let combos_router = onion_pos_combos::api::router(combo_service);
    let cash_movement_repo = Arc::new(SqlxCashMovementRepository::new(
        state.database.pool().clone(),
    ));
    let cash_movement_service = Arc::new(CashMovementsService::new(
        cash_movement_repo,
        identity_adapter.clone(),
    ));
    let cash_movements_router = onion_pos_cash_movements::api::router(cash_movement_service);
    let floor_repo = Arc::new(SqlxFloorRepository::new(state.database.pool().clone()));
    let floor_service = Arc::new(FloorsService::new(floor_repo, identity_adapter.clone()));
    let floors_router = onion_pos_floors::api::router(floor_service);
    let modifier_repo = Arc::new(SqlxModifierRepository::new(state.database.pool().clone()));
    let modifier_service = Arc::new(ModifiersService::new(
        modifier_repo,
        identity_adapter.clone(),
    ));
    let modifiers_router = onion_pos_modifiers::api::router(modifier_service);
    let pos_settings_repo = Arc::new(SqlxSettingsRepository::new(state.database.pool().clone()));
    let pos_settings_service = Arc::new(PosSettingsService::new(pos_settings_repo));
    let pos_settings_router = onion_pos_settings::api::router(pos_settings_service);
    let pos_table_repo = Arc::new(SqlxTableRepository::new(state.database.pool().clone()));
    let pos_table_service = Arc::new(TablesService::new(pos_table_repo, identity_adapter.clone()));
    let pos_tables_router = onion_pos_tables::api::router(pos_table_service);
    let loyalty_repo = Arc::new(SqlxLoyaltyRepository::new(state.database.pool().clone()));
    let loyalty_service = Arc::new(LoyaltyService::new(loyalty_repo, identity_adapter.clone()));
    let loyalty_router = onion_pos_loyalty::api::router(loyalty_service);
    let kds_repo = Arc::new(SqlxKdsRepository::new(state.database.pool().clone()));
    let kds_service = Arc::new(KdsService::new(kds_repo, identity_adapter.clone()));
    let kds_router = onion_pos_kds::api::router(kds_service);
    let canned_repo = Arc::new(SqlxCannedResponseRepository::new(
        state.database.pool().clone(),
    ));
    let canned_service = Arc::new(SupportCannedService::new(canned_repo));
    let canned_router = onion_support_canned::api::router(canned_service);
    let support_customer_repo =
        Arc::new(SqlxCustomerRepository::new(state.database.pool().clone()));
    let support_customer_service = Arc::new(SupportCustomersService::new(support_customer_repo));
    let support_customer_router = onion_support_customers::api::router(support_customer_service);
    let support_article_repo = Arc::new(SqlxArticleRepository::new(state.database.pool().clone()));
    let support_article_service = Arc::new(SupportKnowledgeService::new(support_article_repo));
    let support_article_router = onion_support_knowledge::api::router(support_article_service);
    let support_inbox_repo = Arc::new(SqlxInboxRepository::new(state.database.pool().clone()));
    let support_inbox_service = Arc::new(SupportInboxService::new(support_inbox_repo));
    let support_inbox_router = onion_support_inbox::api::router(support_inbox_service);
    let support_ticket_repo = Arc::new(SqlxTicketRepository::new(state.database.pool().clone()));
    let support_ticket_service = Arc::new(SupportTicketsService::new(support_ticket_repo));
    let support_ticket_router = onion_support_tickets::api::router(support_ticket_service);
    let store_theme_repo = Arc::new(SqlxThemeRepository::new(state.database.pool().clone()));
    let store_theme_service = Arc::new(StoreThemesService::new(
        store_theme_repo,
        identity_adapter.clone(),
    ));
    let store_theme_router = onion_store_themes::api::router(store_theme_service);
    let storefront_repo = Arc::new(SqlxStorefrontRepository::new(state.database.pool().clone()));
    let storefront_service = Arc::new(StorefrontsService::new(
        storefront_repo,
        identity_adapter.clone(),
    ));
    let storefront_router = onion_store_storefronts::api::router(storefront_service);
    let store_payment_repo = Arc::new(SqlxPaymentMethodRepository::new(
        state.database.pool().clone(),
    ));
    let store_payment_service = Arc::new(StorePaymentsService::new(
        store_payment_repo,
        identity_adapter.clone(),
    ));
    let store_payment_router = onion_store_payments::api::router(store_payment_service);
    let store_shipping_repo = Arc::new(SqlxShippingMethodRepository::new(
        state.database.pool().clone(),
    ));
    let store_shipping_service = Arc::new(StoreShippingService::new(
        store_shipping_repo,
        identity_adapter.clone(),
    ));
    let store_shipping_router = onion_store_shipping::api::router(store_shipping_service);
    let checkout_repo = Arc::new(SqlxCheckoutRepository::new(state.database.pool().clone()));
    let checkout_service = Arc::new(StoreCheckoutService::new(
        checkout_repo,
        identity_adapter.clone(),
    ));
    let checkout_router = onion_store_checkout::api::router(checkout_service);

    let router = Router::new()
        .route("/", get(root))
        .route("/health", get(health))
        .route("/favicon.ico", get(favicon))
        .route("/version", get(version))
        .with_state(state)
        .merge(cache_router)
        .merge(websitelead_router)
        .merge(activity_router)
        .merge(quota_router)
        .merge(feedback_router)
        .merge(support_settings_router)
        .merge(crm_settings_router)
        .merge(template_router)
        .merge(erp_settings_router)
        .merge(booking_dashboard_router)
        .merge(calendar_router)
        .merge(appointment_router)
        .merge(price_list_router)
        .merge(reminder_router)
        .merge(resource_router)
        .merge(booking_service_router)
        .merge(waitlist_router)
        .merge(integration_router)
        .merge(flow_settings_router)
        .merge(hr_timesheet_router)
        .merge(hr_one_on_one_router)
        .merge(hr_reviews_router)
        .merge(hr_setup_router)
        .merge(hub_onboarding_router)
        .merge(hr_document_router)
        .merge(hr_department_router)
        .merge(hr_dashboard_router)
        .merge(hr_benefits_router)
        .merge(hr_training_router)
        .merge(billing_router)
        .merge(addons_router)
        .merge(apps_router)
        .merge(day_summary_router)
        .merge(pos_dashboard_router)
        .merge(combos_router)
        .merge(cash_movements_router)
        .merge(floors_router)
        .merge(modifiers_router)
        .merge(loyalty_router)
        .merge(kds_router)
        .merge(pos_settings_router)
        .merge(pos_tables_router)
        .merge(canned_router)
        .merge(support_customer_router)
        .merge(support_article_router)
        .merge(support_inbox_router)
        .merge(support_ticket_router)
        .merge(store_theme_router)
        .merge(storefront_router)
        .merge(store_payment_router)
        .merge(store_shipping_router)
        .merge(checkout_router)
        .layer(from_fn_with_state(identity_service, auth::auth_middleware))
        .layer(axum::extract::DefaultBodyLimit::max(4 << 20))
        .layer(from_fn(security_headers_middleware))
        .layer(from_fn(cors_middleware))
        .layer(from_fn(recover_middleware));

    let port = config::listen_port("9999");
    let address: SocketAddr = format!("0.0.0.0:{port}")
        .parse()
        .map_err(|error| format!("invalid listen port {port:?}: {error}"))?;
    let listener = tokio::net::TcpListener::bind(address)
        .await
        .map_err(|error| format!("failed to bind {address}: {error}"))?;

    axum::serve(listener, router)
        .with_graceful_shutdown(async move {
            tokio::select! {
                _ = shutdown_signal() => {}
                _ = probe_stop.notified() => {}
            }
        })
        .await
        .map_err(|error| format!("api server failed: {error}"))
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };

    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut signal) =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            signal.recv().await;
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {}
        _ = terminate => {}
    }
}

async fn root() -> Response {
    raw_json_response(
        StatusCode::OK,
        "{\"message\":\"Why are you here?\",\"status\":\"ok\"}",
    )
}

async fn health(State(state): State<AppState>) -> Response {
    if state.database.ping().await {
        raw_json_response(StatusCode::OK, "{\"status\":\"ok\"}")
    } else {
        raw_json_response(
            StatusCode::SERVICE_UNAVAILABLE,
            "{\"status\":\"unhealthy\"}",
        )
    }
}

async fn favicon() -> Response {
    StatusCode::NO_CONTENT.into_response()
}

async fn version() -> Response {
    json_response(
        StatusCode::OK,
        &VersionResponse {
            version: build_version(),
            commit: build_commit(),
            build_time: build_time(),
            go_version: GO_RUNTIME_VERSION,
        },
    )
}
