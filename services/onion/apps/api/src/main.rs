mod auth;
mod caret_quota;
mod hr;
#[cfg(test)]
mod notification_recipients;
mod partials;
mod pos_sessions;
mod probe;
mod safe_locations;
mod sales;
mod subscriptions;

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use axum::extract::State;
use axum::http::{header, StatusCode};
use axum::middleware::{from_fn, from_fn_with_state};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use onion_activity::application::ActivityService;
use onion_activity::infrastructure::{ActorNameReader, SqlxActivityRepository};
use onion_aiquota::application::QuotaService;
use onion_aiquota::infrastructure::SqlxQuotaRepository;
use onion_booking_appointments::application::BookingAppointmentsService;
use onion_booking_appointments::infrastructure::SqlxAppointmentRepository;
use onion_booking_calendar::application::BookingCalendarService;
use onion_booking_calendar::infrastructure::SqlxCalendarRepository;
use onion_booking_dashboard::application::BookingDashboardService;
use onion_booking_dashboard::infrastructure::SqlxBookingDashboardRepository;
use onion_booking_reminders::application::BookingRemindersService;
use onion_booking_reminders::infrastructure::SqlxReminderRepository;
use onion_booking_resources::application::BookingResourcesService;
use onion_booking_resources::infrastructure::SqlxResourceRepository;
use onion_booking_services::application::BookingServicesDomainService;
use onion_booking_services::infrastructure::SqlxBookingServiceRepository;
use onion_booking_waitlist::application::BookingWaitlistService;
use onion_booking_waitlist::infrastructure::SqlxWaitlistRepository;
use onion_crm_feedback::application::FeedbackService;
use onion_crm_feedback::infrastructure::SqlxFeedbackRepository;
use onion_crm_settings::application::CrmSettingsService;
use onion_crm_settings::infrastructure::SqlxCrmSettingsRepository;
use onion_crm_templates::application::TemplatesService;
use onion_crm_templates::infrastructure::SqlxTemplateRepository;
use onion_erp_price_lists::application::PriceListService;
use onion_erp_price_lists::infrastructure::SqlxPriceListRepository;
use onion_erp_settings::application::ErpSettingsService;
use onion_erp_settings::infrastructure::SqlxErpSettingsRepository;
use onion_flow_settings::application::FlowSettingsService;
use onion_flow_settings::infrastructure::SqlxSettingsRepository as SqlxFlowSettingsRepository;
use onion_hr_attendance::application::AttendanceService as HrAttendanceService;
use onion_hr_attendance::infrastructure::SqlxAttendanceRepository as SqlxHrAttendanceRepository;
use onion_hr_benefits::application::BenefitsService;
use onion_hr_benefits::infrastructure::SqlxBenefitRepository;
use onion_hr_core::application::CoreService as HrCoreService;
use onion_hr_core::infrastructure::SqlxCoreRepository as SqlxHrCoreRepository;
use onion_hr_dashboard::application::HrDashboardService;
use onion_hr_dashboard::infrastructure::SqlxHrDashboardRepository;
use onion_hr_departments::application::DepartmentsService;
use onion_hr_departments::infrastructure::SqlxDepartmentRepository;
use onion_hr_documents::application::DocumentsService;
use onion_hr_documents::infrastructure::SqlxDocumentRepository;
use onion_hr_one_on_ones::application::OneOnOnesService;
use onion_hr_one_on_ones::infrastructure::SqlxOneOnOneRepository;
use onion_hr_payroll::application::PayrollService as HrPayrollService;
use onion_hr_payroll::infrastructure::SqlxPayrollRepository as SqlxHrPayrollRepository;
use onion_hr_performance::application::PerformanceService as HrPerformanceService;
use onion_hr_performance::infrastructure::SqlxPerformanceRepository;
use onion_hr_reports::application::ReportService as HrReportService;
use onion_hr_reports::infrastructure::SqlxReportRepository as SqlxHrReportRepository;
use onion_hr_reviews::application::ReviewsService;
use onion_hr_reviews::infrastructure::SqlxReviewRepository;
use onion_hr_setup::application::SetupService;
use onion_hr_setup::infrastructure::SqlxSetupRepository;
use onion_hr_shifts::application::ShiftService;
use onion_hr_shifts::infrastructure::SqlxShiftRepository;
use onion_hr_staff::application::StaffService as HrStaffService;
use onion_hr_staff::infrastructure::SqlxStaffRepository as SqlxHrStaffRepository;
use onion_hr_time::application::TimeService as HrTimeService;
use onion_hr_time::infrastructure::SqlxTimeRepository;
use onion_hr_time_off::application::TimeOffService as HrTimeOffService;
use onion_hr_time_off::infrastructure::SqlxTimeOffRepository as SqlxHrTimeOffRepository;
use onion_hr_timesheets::application::TimesheetsService;
use onion_hr_timesheets::infrastructure::SqlxTimesheetRepository;
use onion_hr_training::application::TrainingService;
use onion_hr_training::infrastructure::SqlxTrainingRepository;
use onion_hr_work_schedules::application::WorkScheduleService;
use onion_hr_work_schedules::infrastructure::SqlxWorkScheduleRepository;
use onion_hub_business::application::BusinessService as HubBusinessService;
use onion_hub_business::infrastructure::SqlxBusinessRepository;
use onion_hub_caret::application::CaretService as HubCaretService;
use onion_hub_currency::application::CurrencyService as HubCurrencyService;
use onion_hub_currency::infrastructure::SqlxCurrencyRepository;
use onion_hub_dashboard::application::DashboardService as HubDashboardService;
use onion_hub_dashboard::infrastructure::SqlxKpiRepository;
use onion_hub_menu::application::HubMenuService;
use onion_hub_menu::infrastructure::{
    SqlFeatureFlagChecker, SqlGuestCapturer, SqlHostResolver, SqlMenuRepository,
    SqlTenantValidator, WebhookEventDispatcher,
};
use onion_hub_onboarding::application::OnboardingService;
use onion_hub_onboarding::infrastructure::SqlxOnboardingRepository;
use onion_hub_user::application::UserService as HubUserService;
use onion_hub_user::infrastructure::SqlxUserRepository;
use onion_identity::application::IdentityService;
use onion_identity::infrastructure::IdentityRepository;
use onion_integrations::application::IntegrationsService;
use onion_integrations::infrastructure::SqlxIntegrationRepository;
use onion_organization_addons::application::AddonsService;
use onion_organization_addons::infrastructure::SqlxAddonRepository;
use onion_organization_apps::application::AppsService;
use onion_organization_apps::infrastructure::SqlxAppRepository;
use onion_organization_billing::application::BillingService;
use onion_organization_billing::infrastructure::SqlxBillingRepository;
use onion_organization_console::application::ConsoleService;
use onion_organization_console::infrastructure::SqlxConsoleRepository;
use onion_organization_subscriptions::application::SubscriptionService;
use onion_organization_subscriptions::infrastructure::SqlxSubscriptionRepository;
use onion_platform::config::{self, AppConfig};
use onion_platform::database::Database;
use onion_platform::http::{
    cors_middleware, json_response, raw_json_response, recover_middleware,
    security_headers_middleware,
};
use onion_pos_access::application::MemberLocationsService;
use onion_pos_access::infrastructure::SqlxMemberLocationRepository;
use onion_pos_combos::application::CombosService;
use onion_pos_combos::infrastructure::SqlxComboRepository;
use onion_pos_dashboard::application::DashboardService;
use onion_pos_dashboard::infrastructure::SqlxDashboardRepository;
use onion_pos_day_summary::application::DaySummaryService;
use onion_pos_day_summary::infrastructure::SqlxDaySummaryRepository;
use onion_pos_floors::application::FloorsService;
use onion_pos_floors::infrastructure::SqlxFloorRepository;
use onion_pos_kds::application::KdsService;
use onion_pos_kds::infrastructure::SqlxKdsRepository;
use onion_pos_locations::application::{LocationCreatedHook, LocationsService};
use onion_pos_locations::infrastructure::SqlxLocationRepository;
use onion_pos_loyalty::application::LoyaltyService;
use onion_pos_loyalty::infrastructure::SqlxLoyaltyRepository;
use onion_pos_modifiers::application::ModifiersService;
use onion_pos_modifiers::infrastructure::SqlxModifierRepository;
use onion_pos_settings::application::PosSettingsService;
use onion_pos_settings::infrastructure::SqlxSettingsRepository;
use onion_pos_tables::application::TablesService;
use onion_pos_tables::infrastructure::SqlxTableRepository;
use onion_pos_terminals::application::TerminalsService;
use onion_pos_terminals::infrastructure::SqlxTerminalRepository;
use onion_store_categories::application::StoreCategoriesService;
use onion_store_categories::infrastructure::SqlxCategoryRepository;
use onion_store_checkout::application::StoreCheckoutService;
use onion_store_checkout::infrastructure::SqlxCheckoutRepository;
use onion_store_orders::application::StoreOrdersService;
use onion_store_orders::infrastructure::SqlxStoreOrderRepository;
use onion_store_payments::application::StorePaymentsService;
use onion_store_payments::infrastructure::SqlxPaymentMethodRepository;
use onion_store_products::application::StoreProductsService;
use onion_store_products::infrastructure::SqlxStoreProductRepository;
use onion_store_shipping::application::StoreShippingService;
use onion_store_shipping::infrastructure::SqlxShippingMethodRepository;
use onion_store_storefronts::application::StorefrontsService;
use onion_store_storefronts::infrastructure::SqlxStorefrontRepository;
use onion_store_themes::application::StoreThemesService;
use onion_store_themes::infrastructure::SqlxThemeRepository;
use onion_support_canned::application::SupportCannedService;
use onion_support_canned::infrastructure::SqlxCannedResponseRepository;
use onion_support_customers::application::SupportCustomersService;
use onion_support_customers::infrastructure::SqlxCustomerRepository;
use onion_support_inbox::application::SupportInboxService;
use onion_support_inbox::infrastructure::SqlxInboxRepository;
use onion_support_knowledge::application::SupportKnowledgeService;
use onion_support_knowledge::infrastructure::SqlxArticleRepository;
use onion_support_settings::application::SupportSettingsService;
use onion_support_settings::infrastructure::SqlxSupportSettingsRepository;
use onion_support_tickets::application::SupportTicketsService;
use onion_support_tickets::infrastructure::SqlxTicketRepository;
use serde::Serialize;

#[derive(Clone)]
struct AppState {
    config: Arc<AppConfig>,
    database: Database,
}

struct RegisterSettingsAccess {
    orders: onion_pos_orders::application::Orders,
    gate: Arc<onion_pos_orders::application::resume::Gate>,
}

#[async_trait::async_trait]
impl onion_pos_settings::api::RegisterAccess for RegisterSettingsAccess {
    async fn authorize(
        &self,
        user: &onion_platform::auth::AuthUser,
        location: i64,
        request: axum::extract::Request,
    ) -> Result<(), Response> {
        onion_pos_orders::api::register_access(
            &self.orders,
            &self.gate,
            user,
            user.business_id,
            location,
            request,
        )
        .await
    }
}

#[async_trait::async_trait]
impl onion_platform::posoperator::SignIns for RegisterSettingsAccess {
    async fn current(
        &self,
        token: &str,
        business: i64,
        device: i64,
    ) -> sqlx::Result<Option<onion_platform::posoperator::SignIn>> {
        self.gate.current(token, business, device).await
    }
}

struct IdentityAdapter(Arc<IdentityService>);

#[async_trait::async_trait]
impl onion_pos_orders::application::resume::EmployeeAccess for IdentityAdapter {
    async fn load_employee(
        &self,
        business: i64,
        user: i64,
    ) -> Option<onion_platform::auth::AuthUser> {
        Some(onion_platform::auth::AuthUser {
            business_id: business,
            user_id: user,
            effective_access: Some(self.0.effective_access(business, user).await.ok()?),
            provisioning_status: self.0.provisioning_status(business, user).await.ok()?,
            ..Default::default()
        })
    }
}

struct ReceiptMailer(onion_platform::email::Mailer);

#[async_trait::async_trait]
impl onion_pos_receipts::application::ReceiptEmailSender for ReceiptMailer {
    async fn send_receipt_email(
        &self,
        email: onion_pos_receipts::application::ReceiptEmail,
    ) -> Result<(), String> {
        self.0
            .send(&email.to, &email.subject, &email.html, &email.text)
            .await
    }
}

#[async_trait::async_trait]
impl onion_platform::tenant::TenantResolver for IdentityAdapter {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.0.resolve_business_id(business_id, user_id).await
    }
}

struct FinanceInvoiceExistence(sqlx::MySqlPool);

#[async_trait::async_trait]
impl onion_hr_time::application::InvoiceExistenceProvider for FinanceInvoiceExistence {
    async fn invoice_exists(&self, business_id: i64, invoice_id: i64) -> Result<bool, String> {
        let row =
            sqlx::query("SELECT 1 FROM finance_invoices WHERE business_id = ? AND id = ? LIMIT 1")
                .bind(business_id)
                .bind(invoice_id)
                .fetch_optional(&self.0)
                .await
                .map_err(|error| error.to_string())?;
        Ok(row.is_some())
    }
}

#[async_trait::async_trait]
impl ActorNameReader for IdentityAdapter {
    async fn business_user_name(&self, business_id: i64, user_id: i64) -> Result<String, String> {
        self.0.business_user_name(business_id, user_id).await
    }
}

struct LocationCreatorHook {
    member_locations: Arc<MemberLocationsService>,
}

#[async_trait::async_trait]
impl LocationCreatedHook for LocationCreatorHook {
    async fn on_location_created(&self, business_id: i64, creator_user_id: i64, location_id: i64) {
        if business_id <= 0 || creator_user_id <= 0 || location_id <= 0 {
            return;
        }
        let _ = self
            .member_locations
            .assign(business_id, creator_user_id, location_id, true, true, true)
            .await;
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

    let backplane = Arc::new(onion_platform::backplane::Backplane::from_env()?);
    let cache_service = Arc::new(onion_cache::application::CacheService::new(
        backplane.clone(),
    ));
    let cache_router =
        onion_cache::api::default_router(cache_service, config.internal_token.clone());
    let portal_router = onion_portal::api::router(Arc::new(
        onion_portal::application::PortalService::new(Arc::new(
            onion_portal::infrastructure::SqlxPortalRepository::new(state.database.pool().clone()),
        )),
    ));
    let guide_router = onion_portal::guide_api::router(Arc::new(
        onion_portal::infrastructure::SqlxPortalRepository::new(state.database.pool().clone()),
    ));
    let emailtest_router = onion_emailtest::api::router(Arc::new(
        onion_emailtest::application::EmailTestService::new(Arc::new(
            onion_emailtest::infrastructure::SqlxEmailQueue::new(state.database.pool().clone()),
        )),
    ));
    let caret_repository = Arc::new(onion_caret::infrastructure::SqlxCaretRepository::new(
        state.database.pool().clone(),
    ));
    let caret_router = onion_caret::api::router(Arc::new(
        onion_caret::application::CaretService::new(caret_repository.clone()),
    ));
    let websitelead_repo = Arc::new(onion_websitelead::infrastructure::SqlxLeadRepository::new(
        state.database.pool().clone(),
    ));
    let websitelead_service = Arc::new(onion_websitelead::application::WebsiteLeadService::new(
        websitelead_repo,
    ));
    let websitelead_router = onion_websitelead::api::router(websitelead_service);
    let identity_service = Arc::new(
        IdentityService::new(
            IdentityRepository::new(state.database.pool().clone()),
            config.jwt_secret.clone(),
            config.jwt_duration,
        )
        .with_backplane(backplane.clone()),
    );
    let identity_router = onion_identity::api::router(identity_service.clone());
    let identity_adapter = Arc::new(IdentityAdapter(identity_service.clone()));
    let topics = Arc::new(subscriptions::Topics {
        pool: state.database.pool().clone(),
        identity: identity_service.clone(),
    });
    let activity_repo = Arc::new(SqlxActivityRepository::new(state.database.pool().clone()));
    let activity_service = Arc::new(ActivityService::new(
        activity_repo,
        identity_adapter.clone(),
    ));
    let activity_router = onion_activity::api::router(activity_service);
    let quota_repo = Arc::new(SqlxQuotaRepository::new(state.database.pool().clone()));
    let quota_service = Arc::new(QuotaService::new(quota_repo.clone(), quota_repo));
    let caret_gateway = Arc::new(onion_caret::chat_tools::ApiGateway::default());
    let caret_chat_router = onion_caret::chat::router(Arc::new(onion_caret::chat::ChatService {
        repository: caret_repository,
        quota: Arc::new(caret_quota::CaretQuota(quota_service.clone())),
        gateway: caret_gateway.clone(),
        providers: onion_caret::provider::providers_from_env(),
        http: reqwest::Client::new(),
    }));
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
    let inbox = onion_notifications::application::Inbox::new(
        Arc::new(onion_notifications::infrastructure::SqlxInbox(
            state.database.pool().clone(),
        )),
        identity_adapter.clone(),
        backplane.clone(),
    );
    let notification_inbox = onion_notifications::api::inbox_router(inbox.clone());
    let api_key = std::env::var("CDN_API_KEY").unwrap_or_default();
    let cdn_secret = if api_key.is_empty() {
        config.jwt_secret.clone()
    } else {
        api_key.clone()
    };
    let cdn_base = ["UPLOAD_URL", "CDN_BASE_URL"]
        .into_iter()
        .map(config::env_trimmed)
        .find(|v| !v.is_empty())
        .unwrap_or_else(|| "https://api.voxire.com".into())
        .trim_end_matches('/')
        .to_owned();
    let hub_user_service = Arc::new(HubUserService::new(
        Arc::new(SqlxUserRepository::new(state.database.pool().clone())),
        identity_service.clone(),
        config.jwt_secret.clone(),
        config.jwt_duration,
        cdn_base.clone(),
    ));
    let hub_user_router = onion_hub_user::api::router(hub_user_service.clone());
    let hub_business_service = Arc::new(HubBusinessService::new(
        Arc::new(SqlxBusinessRepository::new(state.database.pool().clone())),
        hub_user_service,
        identity_adapter.clone(),
    ));
    let hub_business_router = onion_hub_business::api::router(hub_business_service.clone());
    let hub_business_public_router = onion_hub_business::api::public_router(hub_business_service);
    let currencies = Arc::new(SqlxCurrencyRepository::new(state.database.pool().clone()));
    let hub_currency_service = Arc::new(HubCurrencyService::new(
        currencies.clone(),
        identity_adapter.clone(),
        onion_organization_currency::refresher(state.database.pool()),
    ));
    let hub_currency_router = onion_hub_currency::api::router(hub_currency_service);
    let hub_dashboard_service = Arc::new(HubDashboardService::new(
        Arc::new(SqlxKpiRepository::new(state.database.pool().clone())),
        identity_adapter.clone(),
    ));
    let hub_dashboard_router = onion_hub_dashboard::api::router(hub_dashboard_service);
    let hub_caret_router = onion_hub_caret::api::router(Arc::new(HubCaretService::new()));
    let work = Arc::new(onion_flow_workspaces::application::Workspaces {
        files: onion_cdn::file_links::FileLinks {
            base: cdn_base.clone(),
            secret: cdn_secret.clone(),
        },
        inbox: inbox.clone(),
        identity: identity_service.clone(),
        backplane: backplane.clone(),
        github: onion_flow_workspaces::application::github_from_env(),
        store: onion_flow_workspaces::infrastructure::Store(state.database.pool().clone()),
    });
    let flow_workspaces = onion_flow_workspaces::api::router(work.clone());
    let unsubscribe = onion_notifications::api::public_router(inbox.clone());
    let sales = Arc::new(onion_crm_sales::application::Sales {
        backplane: backplane.clone(),
        repo: Arc::new(onion_crm_sales::infrastructure::SqlSales(
            state.database.pool().clone(),
        )),
        tenant: identity_adapter.clone(),
        notices: Arc::new(sales::Notices {
            inbox: inbox.clone(),
            identity: identity_service.clone(),
            work,
        }),
    });
    let customers = Arc::new(onion_crm_customers::application::Customers {
        repo: Arc::new(onion_crm_customers::infrastructure::SqlCustomers(
            state.database.pool().clone(),
        )),
        tenant: identity_adapter.clone(),
        backplane: backplane.clone(),
    });
    let automations = Arc::new(onion_automations::application::Automations {
        repo: Arc::new(onion_automations::infrastructure::SqlAutomations(
            state.database.pool().clone(),
        )),
        tenant: identity_adapter.clone(),
        backplane: backplane.clone(),
    });
    let flow_notifications = onion_flow_notifications::api::router(Arc::new(
        onion_flow_notifications::application::Inbox::new(
            Arc::new(onion_flow_notifications::infrastructure::SqlxInbox(
                state.database.pool().clone(),
            )),
            inbox.clone(),
        ),
    ));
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
    let hr_core_repo = Arc::new(SqlxHrCoreRepository::new(state.database.pool().clone()));
    let hr_core_service = Arc::new(HrCoreService::new(hr_core_repo, identity_adapter.clone()));
    let hr_core_router = onion_hr_core::api::router(hr_core_service.clone());
    let hr_staff_repo = Arc::new(SqlxHrStaffRepository::new(state.database.pool().clone()));
    let hr_staff_service = Arc::new(HrStaffService::new(
        hr_staff_repo,
        identity_adapter.clone(),
        Some(hr_core_service.clone()),
    ));
    let hr_staff_router = onion_hr_staff::api::router(hr_staff_service);
    let hr_attendance_repo = Arc::new(SqlxHrAttendanceRepository::new(
        state.database.pool().clone(),
    ));
    let hr_attendance_service = Arc::new(HrAttendanceService::new(
        hr_attendance_repo,
        identity_adapter.clone(),
        Some(hr_core_service.clone()),
    ));
    let hr_attendance_router = onion_hr_attendance::api::router(hr_attendance_service);
    let hr_payroll_repo = Arc::new(SqlxHrPayrollRepository::new(state.database.pool().clone()));
    let mut hr_payroll_service = HrPayrollService::new(
        hr_payroll_repo.clone(),
        identity_adapter.clone(),
        Some(hr_core_service.clone()),
    );
    let hr_payroll_poster: Arc<dyn onion_hr_payroll::application::FinanceJournalPoster> =
        hr_payroll_repo.clone();
    hr_payroll_service.set_finance_poster(hr_payroll_poster);
    let hr_payroll_service = Arc::new(hr_payroll_service);
    let hr_payroll_router = onion_hr_payroll::api::router(hr_payroll_service);
    let hr_report_repo = Arc::new(SqlxHrReportRepository::new(state.database.pool().clone()));
    let hr_report_service = Arc::new(HrReportService::new(
        hr_report_repo,
        identity_adapter.clone(),
        Some(hr_core_service.clone()),
    ));
    let hr_report_router = onion_hr_reports::api::router(hr_report_service);
    let hr_time_off_repo = Arc::new(SqlxHrTimeOffRepository::new(state.database.pool().clone()));
    let hr_time_off_service = Arc::new(
        HrTimeOffService::new(hr_time_off_repo, identity_adapter.clone()).with_notifier(Arc::new(
            hr::TimeOffNotices {
                inbox: inbox.clone(),
                identity: identity_service.clone(),
            },
        )),
    );
    let hr_time_off_router = onion_hr_time_off::api::router(hr_time_off_service);
    let hr_setup_repo = Arc::new(SqlxSetupRepository::new(state.database.pool().clone()));
    let hr_setup_service = Arc::new(
        SetupService::new(hr_setup_repo, identity_adapter.clone())
            .with_core(hr_core_service.clone()),
    );
    let hr_setup_router = onion_hr_setup::api::router(hr_setup_service);
    let hub_onboarding_repo =
        Arc::new(SqlxOnboardingRepository::new(state.database.pool().clone()));
    let hub_onboarding_service = Arc::new(OnboardingService::new(hub_onboarding_repo));
    let hub_onboarding_router = onion_hub_onboarding::api::router(hub_onboarding_service);
    let hub_menu_service = Arc::new(
        HubMenuService::new(
            Arc::new(SqlMenuRepository::new(state.database.pool().clone())),
            identity_adapter.clone(),
            backplane.clone(),
        )
        .with_host_resolver(Arc::new(SqlHostResolver::new(
            state.database.pool().clone(),
        )))
        .with_event_dispatcher(Arc::new(WebhookEventDispatcher::new(
            state.database.pool().clone(),
        )))
        .with_tenant_validator(Arc::new(SqlTenantValidator::new(
            state.database.pool().clone(),
        )))
        .with_feature_flag_checker(Arc::new(SqlFeatureFlagChecker::new(
            state.database.pool().clone(),
        )))
        .with_guest_capturer(Arc::new(SqlGuestCapturer::new(
            state.database.pool().clone(),
            backplane.clone(),
        ))),
    );
    let hub_menu_router = onion_hub_menu::api::router(hub_menu_service.clone());
    let hub_menu_public_router = onion_hub_menu::api::public_router(hub_menu_service);
    let hub_admin = onion_hub_admin::api::HubAdmin::new(
        state.database.pool().clone(),
        backplane.clone(),
        identity_adapter.clone(),
        config.auth_app_url.clone(),
    );
    let hub_admin_router = hub_admin.router();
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
    let hr_performance_repo = Arc::new(SqlxPerformanceRepository::new(
        state.database.pool().clone(),
    ));
    let hr_performance_service = Arc::new(HrPerformanceService::new(
        hr_performance_repo,
        identity_adapter.clone(),
    ));
    let hr_performance_router = onion_hr_performance::api::router(hr_performance_service);
    let hr_work_schedule_repo = Arc::new(SqlxWorkScheduleRepository::new(
        state.database.pool().clone(),
    ));
    let hr_work_schedule_service = Arc::new(WorkScheduleService::new(
        hr_work_schedule_repo,
        identity_adapter.clone(),
    ));
    let hr_work_schedule_router = onion_hr_work_schedules::api::router(hr_work_schedule_service);
    let hr_shift_repo = Arc::new(SqlxShiftRepository::new(state.database.pool().clone()));
    let hr_shift_service = Arc::new(ShiftService::new(hr_shift_repo, identity_adapter.clone()));
    let hr_shift_router = onion_hr_shifts::api::router(hr_shift_service);
    let hr_time_repo = Arc::new(SqlxTimeRepository::new(state.database.pool().clone()));
    let mut hr_time_service = HrTimeService::new(hr_time_repo, identity_adapter.clone());
    hr_time_service.set_invoice_existence_provider(Arc::new(FinanceInvoiceExistence(
        state.database.pool().clone(),
    )));
    let hr_time_router = onion_hr_time::api::router(Arc::new(hr_time_service));
    let billing_repo = Arc::new(SqlxBillingRepository::new(state.database.pool().clone()));
    let billing_service = Arc::new(BillingService::new(billing_repo));
    let billing_router = onion_organization_billing::api::router(billing_service);
    let console_repo = Arc::new(SqlxConsoleRepository::new(state.database.pool().clone()));
    let console_service = Arc::new(ConsoleService::new(console_repo, backplane.clone()));
    let console_router = onion_organization_console::api::router(console_service);
    let subscription_repo = Arc::new(SqlxSubscriptionRepository::new(
        state.database.pool().clone(),
    ));
    let subscription_service = Arc::new(SubscriptionService::new(subscription_repo));
    let subscription_state = Arc::new(
        onion_platform::subscription::SubscriptionEnforcementState::new_with_backplane(
            state.database.pool().clone(),
            Some(backplane.clone()),
        ),
    );
    let subscription_router = onion_organization_subscriptions::api::router(
        subscription_service.clone(),
    )
    .merge(onion_organization_subscriptions::whop::router(
        subscription_state.clone(),
        subscription_service,
        state.database.pool().clone(),
    ));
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
    let member_location_repo = Arc::new(SqlxMemberLocationRepository::new(
        state.database.pool().clone(),
    ));
    let member_location_service = Arc::new(MemberLocationsService::new(
        member_location_repo,
        identity_adapter.clone(),
    ));
    let campaigns = Arc::new(onion_crm_campaigns::application::CampaignsService::new(
        Arc::new(
            onion_crm_campaigns::infrastructure::SqlxCampaignRepository::new(
                state.database.pool().clone(),
            ),
        ),
        identity_adapter.clone(),
        &config.jwt_secret,
        backplane.clone(),
    ));
    let marketing = onion_crm_campaigns::api::public_router(campaigns.clone());
    let crm_campaigns_router = onion_crm_campaigns::api::router(campaigns);
    let crm_segments_router = onion_crm_segments::api::router(Arc::new(
        onion_crm_segments::application::SegmentsService::new(
            Arc::new(
                onion_crm_segments::infrastructure::SqlxSegmentRepository::new(
                    state.database.pool().clone(),
                ),
            ),
            identity_adapter.clone(),
        ),
    ));
    let erp_brands_router =
        onion_erp_brands::api::router(Arc::new(onion_erp_brands::application::BrandService::new(
            Arc::new(onion_erp_brands::infrastructure::SqlxBrandRepository::new(
                state.database.pool().clone(),
            )),
            identity_adapter.clone(),
        )));
    let erp_categories_router = onion_erp_categories::api::router(Arc::new(
        onion_erp_categories::application::CategoryService::new(
            Arc::new(
                onion_erp_categories::infrastructure::SqlxCategoryRepository::new(
                    state.database.pool().clone(),
                ),
            ),
            identity_adapter.clone(),
        ),
    ));
    let erp_stock_takes_router = onion_erp_stock_takes::api::router(Arc::new(
        onion_erp_stock_takes::application::StockTakeService::new(
            Arc::new(
                onion_erp_stock_takes::infrastructure::SqlxStockTakeRepository::new(
                    state.database.pool().clone(),
                ),
            ),
            identity_adapter.clone(),
        ),
    ));
    let erp_stock_transfers_router = onion_erp_stock_transfers::api::router(Arc::new(
        onion_erp_stock_transfers::application::StockTransferService::new(
            Arc::new(
                onion_erp_stock_transfers::infrastructure::SqlxStockTransferRepository::new(
                    state.database.pool().clone(),
                ),
            ),
            identity_adapter.clone(),
        ),
    ));
    let suppliers = Arc::new(onion_erp_suppliers::application::SupplierService::new(
        Arc::new(
            onion_erp_suppliers::infrastructure::SqlxSupplierRepository::new(
                state.database.pool().clone(),
            ),
        ),
        identity_adapter.clone(),
    ));
    let erp_suppliers_router = onion_erp_suppliers::api::router(suppliers.clone());
    let recipes =
        onion_erp_recipes::api::router(Arc::new(onion_erp_recipes::application::Recipes {
            tenant: identity_adapter.clone(),
            store: onion_erp_recipes::infrastructure::Store(state.database.pool().clone()),
        }));
    let inventory_reports =
        onion_erp_inventory::api::router(Arc::new(onion_erp_inventory::application::Inventory {
            tenant: identity_adapter.clone(),
            backplane: backplane.clone(),
            store: onion_erp_inventory::infrastructure::Store(state.database.pool().clone()),
        }));
    let purchasing =
        onion_erp_purchases::api::router(Arc::new(onion_erp_purchases::application::Purchases {
            tenant: identity_adapter.clone(),
            backplane: backplane.clone(),
            store: onion_erp_purchases::infrastructure::Store(state.database.pool().clone()),
        }));
    let erp_catalog =
        onion_erp_products::api::router(Arc::new(onion_erp_products::application::Catalog {
            tenant: identity_adapter.clone(),
            backplane: backplane.clone(),
            store: onion_erp_products::infrastructure::Store(state.database.pool().clone()),
        }));
    let erp_variants_router = onion_erp_variants::api::router(Arc::new(
        onion_erp_variants::application::VariantService::new(
            Arc::new(
                onion_erp_variants::infrastructure::SqlxVariantRepository::new(
                    state.database.pool().clone(),
                ),
            ),
            identity_adapter.clone(),
        ),
    ));
    let erp_warehouses_router = onion_erp_warehouses::api::router(Arc::new(
        onion_erp_warehouses::application::WarehouseService::new(
            Arc::new(
                onion_erp_warehouses::infrastructure::SqlxWarehouseRepository::new(
                    state.database.pool().clone(),
                ),
            ),
            identity_adapter.clone(),
        ),
    ));
    let ledger = Arc::new(onion_finance_accounts::application::Accounts {
        tenant: identity_adapter.clone(),
        backplane: backplane.clone(),
        store: onion_finance_accounts::infrastructure::Store(state.database.pool().clone()),
    });
    let accounts = onion_finance_accounts::api::router(ledger.clone());
    let insights = onion_insights::api::router(Arc::new(onion_insights::application::Insights {
        tenant: identity_adapter.clone(),
        store: onion_insights::infrastructure::Store(state.database.pool().clone()),
    }));
    let finance_reports =
        onion_finance_reports::api::router(Arc::new(onion_finance_reports::application::Reports {
            ledger,
            tenant: identity_adapter.clone(),
            backplane: backplane.clone(),
            store: onion_finance_reports::infrastructure::Store(state.database.pool().clone()),
        }));
    let finance_settings = onion_finance_settings::api::router(Arc::new(
        onion_finance_settings::application::FinanceSettingsService::new(
            Arc::new(
                onion_finance_settings::infrastructure::SqlxSettingsRepository::new(
                    state.database.pool().clone(),
                ),
            ),
            identity_adapter.clone(),
        ),
    ));
    let invoices = onion_finance_invoices::api::router(Arc::new(
        onion_finance_invoices::application::Invoices {
            identity: identity_service.clone(),
            inbox: inbox.clone(),
            backplane: backplane.clone(),
            tenant: identity_adapter.clone(),
            store: onion_finance_invoices::infrastructure::Store(state.database.pool().clone()),
        },
    ));
    let recurring = onion_finance_recurring::api::router(Arc::new(
        onion_finance_recurring::application::Schedules {
            tenant: identity_adapter.clone(),
            backplane: backplane.clone(),
            store: onion_finance_recurring::infrastructure::Store(state.database.pool().clone()),
        },
    ));
    let finance_bills_router = onion_finance_bills::api::router(Arc::new(
        onion_finance_bills::application::BillsService::new(
            Arc::new(
                onion_finance_bills::infrastructure::SqlxBillRepository::new(
                    state.database.pool().clone(),
                ),
            ),
            identity_adapter.clone(),
        ),
    ));
    let finance_quotes_router = onion_finance_quotes::api::router(Arc::new(
        onion_finance_quotes::application::QuotesService::new(
            Arc::new(
                onion_finance_quotes::infrastructure::SqlxQuoteRepository::new(
                    state.database.pool().clone(),
                ),
            ),
            identity_adapter.clone(),
        ),
    ));
    let hr_equipment_router = onion_hr_equipment::api::router(Arc::new(
        onion_hr_equipment::application::EquipmentService::new(
            Arc::new(
                onion_hr_equipment::infrastructure::SqlxEquipmentRepository::new(
                    state.database.pool().clone(),
                ),
            ),
            identity_adapter.clone(),
        ),
    ));
    let hr_leave_router =
        onion_hr_leave::api::router(Arc::new(onion_hr_leave::application::LeaveService::new(
            Arc::new(onion_hr_leave::infrastructure::SqlxLeaveRepository::new(
                state.database.pool().clone(),
            )),
            identity_adapter.clone(),
        )));
    let hr_onboarding_router = onion_hr_onboarding::api::router(Arc::new(
        onion_hr_onboarding::application::OnboardingService::new(
            Arc::new(
                onion_hr_onboarding::infrastructure::SqlxOnboardingRepository::new(
                    state.database.pool().clone(),
                ),
            ),
            identity_adapter.clone(),
        ),
    ));
    let hr_overtime_router = onion_hr_overtime::api::router(Arc::new(
        onion_hr_overtime::application::OvertimeService::new(
            Arc::new(
                onion_hr_overtime::infrastructure::SqlxOvertimeRepository::new(
                    state.database.pool().clone(),
                ),
            ),
            identity_adapter.clone(),
        ),
    ));
    let pos_gift_cards_router = onion_pos_gift_cards::api::router(Arc::new(
        onion_pos_gift_cards::application::GiftCardsService::new(
            Arc::new(
                onion_pos_gift_cards::infrastructure::SqlxGiftCardRepository::new(
                    state.database.pool().clone(),
                ),
            ),
            identity_adapter.clone(),
        ),
    ));
    let gate = Arc::new(
        onion_pos_orders::application::resume::Gate::new(
            &config.jwt_secret,
            identity_adapter.clone(),
        )
        .with_history(state.database.pool().clone()),
    );
    let pos_manager_router = onion_pos_manager::api::router(
        Arc::new(onion_pos_manager::application::ManagerService::new(
            Arc::new(
                onion_pos_manager::infrastructure::SqlxManagerRepository::new(
                    state.database.pool().clone(),
                ),
            ),
            Arc::new(onion_pos_manager::infrastructure::SqlxPinAttemptStore::new(
                state.database.pool().clone(),
            )),
            Arc::new(
                onion_pos_manager::infrastructure::SqlxOwnerCredentialVerifier::new(
                    state.database.pool().clone(),
                ),
            ),
            identity_adapter.clone(),
        )),
        gate.clone(),
    );
    let pos_reasons_router = onion_pos_reasons::api::router(Arc::new(
        onion_pos_reasons::application::ReasonsService::new(
            Arc::new(
                onion_pos_reasons::infrastructure::SqlxReasonRepository::new(
                    state.database.pool().clone(),
                ),
            ),
            identity_adapter.clone(),
        ),
    ));
    let pos_receipts_router = onion_pos_receipts::api::router(Arc::new(
        onion_pos_receipts::application::ReceiptsService::new(
            Arc::new(
                onion_pos_receipts::infrastructure::SqlxReceiptRepository::new(
                    state.database.pool().clone(),
                ),
            ),
            identity_adapter.clone(),
            Arc::new(ReceiptMailer(onion_platform::email::Mailer::new(
                state.config.resend_key.clone(),
            ))),
        ),
    ));
    let pos_sessions_router = onion_pos_sessions::api::router(Arc::new(pos_sessions::service(
        state.database.pool().clone(),
        identity_adapter.clone(),
        currencies,
    )));
    let pos_access_router = onion_pos_access::api::router(member_location_service.clone());
    let roster = onion_pos_users::application::Roster {
        access: member_location_service.clone(),
        repository: onion_pos_users::infrastructure::Users(state.database.pool().clone()),
        backplane: backplane.clone(),
    };
    let location_repo = Arc::new(SqlxLocationRepository::new(state.database.pool().clone()));
    let location_service = Arc::new(
        LocationsService::new(location_repo, identity_adapter.clone()).with_on_location_created(
            Arc::new(LocationCreatorHook {
                member_locations: member_location_service.clone(),
            }),
        ),
    );
    let pos_locations_router = onion_pos_locations::api::router(location_service);
    let terminal_repo = Arc::new(SqlxTerminalRepository::new(state.database.pool().clone()));
    let terminal_service = Arc::new(TerminalsService::new(
        terminal_repo,
        identity_adapter.clone(),
    ));
    let pos_terminals_router = onion_pos_terminals::api::router(terminal_service);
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
    let pos_table_repo = Arc::new(SqlxTableRepository::new(state.database.pool().clone()));
    let pos_table_service = Arc::new(TablesService::new(pos_table_repo, identity_adapter.clone()));
    let pos_tables_router = onion_pos_tables::api::router(pos_table_service);
    let loyalty_repo = Arc::new(SqlxLoyaltyRepository::new(state.database.pool().clone()));
    let loyalty_service = Arc::new(LoyaltyService::new(loyalty_repo, identity_adapter.clone()));
    let loyalty_router = onion_pos_loyalty::api::router(loyalty_service);
    let kds_repo = Arc::new(SqlxKdsRepository::new(state.database.pool().clone()));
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
    let store_category_repo = Arc::new(SqlxCategoryRepository::new(state.database.pool().clone()));
    let store_category_service = Arc::new(StoreCategoriesService::new(
        store_category_repo,
        identity_adapter.clone(),
    ));
    let store_categories_router = onion_store_categories::api::router(store_category_service);
    let store_product_repo = Arc::new(SqlxStoreProductRepository::new(
        state.database.pool().clone(),
    ));
    let store_product_service = Arc::new(StoreProductsService::new(
        store_product_repo,
        identity_adapter.clone(),
    ));
    let store_products_router = onion_store_products::api::router(store_product_service);
    let store_order_repo = Arc::new(SqlxStoreOrderRepository::new(state.database.pool().clone()));
    let store_order_service = Arc::new(StoreOrdersService::new(
        store_order_repo,
        identity_adapter.clone(),
    ));
    let store_orders_router = onion_store_orders::api::router(store_order_service);

    let push_key = onion_platform::webpush::public_key();
    let notifications =
        onion_notifications::api::router(onion_notifications::application::Profiles::new(
            Arc::new(onion_notifications::infrastructure::SqlxProfiles(
                state.database.pool().clone(),
            )),
            push_key.clone(),
        ));
    let orders = onion_pos_orders::application::Orders {
        repository: Arc::new(onion_pos_orders::infrastructure::SqlOrders(
            state.database.pool().clone(),
        )),
        backplane: backplane.clone(),
    };
    let pager = onion_pager::application::Pager::new(
        orders.clone(),
        Arc::new(onion_pager::infrastructure::SqlxVenues(
            state.database.pool().clone(),
        )),
        identity_adapter.clone(),
        push_key,
    );
    let pager = pager.with_activation(Arc::new(sales::Activation(sales.clone())));
    let public_pager = onion_pager::api::public_router(pager.clone());
    let observer = Arc::new(pager.clone());
    let public_orders = onion_pos_orders::api::public_router(orders.clone(), observer.clone());
    let tickets = onion_platform::backplane::realtime::tickets(orders.backplane.clone());
    let sockets = onion_platform::backplane::realtime::sockets(
        orders.backplane.clone(),
        onion_platform::auth::JwtHelper::new(
            config.jwt_secret.clone(),
            "onion-platform",
            config.jwt_duration,
        ),
        topics,
    );
    let kds_service = Arc::new(KdsService::new(
        kds_repo,
        identity_adapter.clone(),
        observer.clone(),
        orders.backplane.clone(),
    ));
    let kds_router = onion_pos_kds::api::router(kds_service);
    let register_catalog = Arc::new(onion_pos_register::application::Register {
        tenant: identity_adapter.clone(),
        orders: orders.clone(),
        gate: gate.clone(),
        catalog: onion_pos_register::infrastructure::Catalog(state.database.pool().clone()),
    });
    let pos_settings_router = onion_pos_settings::api::router(
        pos_settings_service,
        Arc::new(RegisterSettingsAccess {
            orders: orders.clone(),
            gate: gate.clone(),
        }),
        Arc::new(onion_pos_audit::infrastructure::people::Reviewers {
            pool: state.database.pool().clone(),
            identity: identity_service.clone(),
        }),
    );
    let public_menu = onion_pos_register::api::public_router(register_catalog.clone());
    let picker_router = onion_pos_register::api::router(register_catalog);
    let audit_router = onion_pos_audit::api::router(onion_pos_audit::application::History {
        tenant: identity_adapter.clone(),
        orders: orders.clone(),
        gate: gate.clone(),
        logs: onion_pos_audit::infrastructure::Logs(state.database.pool().clone()),
    });
    let pos_users_router = onion_pos_users::api::router(roster, orders.clone(), gate.clone());
    let expenses = Arc::new(onion_finance_expenses::application::Expenses {
        names: identity_adapter.clone(),
        tenant: identity_adapter.clone(),
        backplane: backplane.clone(),
        files: onion_cdn::file_links::FileLinks {
            base: cdn_base.clone(),
            secret: cdn_secret.clone(),
        },
        store: onion_finance_expenses::infrastructure::Store(state.database.pool().clone()),
    });
    let expense_router = onion_finance_expenses::api::router(expenses.clone());
    let register_review_router = onion_pos_cash_movements::register::review::router(
        onion_pos_cash_movements::register::review::Reviews {
            tenant: identity_adapter.clone(),
            orders: orders.clone(),
            gate: gate.clone(),
            files: onion_cdn::file_links::FileLinks {
                base: cdn_base.clone(),
                secret: cdn_secret.clone(),
            },
            pool: state.database.pool().clone(),
            expenses,
        },
    );
    let register_router =
        onion_pos_cash_movements::register::router(onion_pos_cash_movements::register::Register {
            safe_locations: Arc::new(safe_locations::Locations(member_location_service)),
            files: onion_cdn::file_links::FileLinks {
                base: cdn_base.clone(),
                secret: cdn_secret.clone(),
            },
            tenant: identity_adapter.clone(),
            orders: orders.clone(),
            gate: gate.clone(),
            ledger: onion_pos_store_credit::infrastructure::Ledger(state.database.pool().clone()),
        });
    let statements =
        onion_pos_store_credit::api::router(onion_pos_store_credit::application::Statements {
            tenant: identity_adapter.clone(),
            orders: orders.clone(),
            gate: gate.clone(),
            ledger: onion_pos_store_credit::infrastructure::Ledger(state.database.pool().clone()),
        });
    let order_router =
        onion_pos_orders::api::router(orders, identity_adapter.clone(), observer, gate);
    let recruit_mailer = Arc::new(onion_platform::email::Mailer::new(
        config.resend_key.clone(),
    ));
    let recruit_file_links = Arc::new(onion_cdn::file_links::FileLinks {
        base: cdn_base.clone(),
        secret: cdn_secret.clone(),
    });
    let recruit_careers_router = onion_recruit_careers::api::router(Arc::new(
        onion_recruit_careers::application::Service::new(
            onion_recruit_careers::infrastructure::Repository::new(state.database.pool().clone()),
            identity_service.clone(),
            inbox.clone(),
        )
        .with_mailer(recruit_mailer.clone())
        .with_file_links(recruit_file_links)
        .with_backplane(backplane.clone()),
    ));
    let recruit_voxhire_router = onion_recruit_voxhire::api::router(Arc::new(
        onion_recruit_voxhire::application::Service::new(
            onion_recruit_voxhire::infrastructure::Repository::new(state.database.pool().clone()),
            config.jwt_secret.clone(),
        )
        .with_mailer(recruit_mailer)
        .with_backplane(backplane.clone()),
    ));
    let storage = onion_platform::storage::Storage::from_env().map(Arc::new);
    let cdn = onion_cdn::api::router(onion_cdn::application::Delivery {
        transforms: Default::default(),
        moderator: onion_cdn::moderation::Moderator::from_env(),
        max_upload: config::env_trimmed("CDN_MAX_UPLOAD_MB")
            .parse::<usize>()
            .ok()
            .filter(|v| *v > 0)
            .and_then(|v| v.checked_mul(1 << 20))
            .unwrap_or(100 << 20),
        catalog: Arc::new(onion_cdn::infrastructure::SqlCatalog(
            state.database.pool().clone(),
        )),
        analyzer: Arc::new(onion_cdn::infrastructure::Sidecar::from_env(
            storage.clone(),
        )),
        storage,
        tenant: identity_adapter.clone(),
        jwt: onion_platform::auth::JwtHelper::new(
            config.jwt_secret.clone(),
            "onion-platform",
            config.jwt_duration,
        ),
        secret: cdn_secret,
        api_key,
        base_url: cdn_base,
        development: matches!(
            config.app_env.trim().to_ascii_lowercase().as_str(),
            "dev" | "development" | "local" | "test"
        ),
    });
    let status_registry = Arc::new(onion_platform::status::StatusRegistry::default_providers(
        Some(state.database.pool().clone()),
        Some(backplane.clone()),
    ));
    let status_router = Router::new()
        .route("/status", get(onion_platform::status::status_handler))
        .with_state(status_registry);
    let metrics_auth = onion_platform::metrics::MetricsAuth::new(
        config.metrics_user.clone(),
        config.metrics_pass.clone(),
    );
    let metrics_router = Router::new()
        .route("/metrics", get(onion_platform::metrics::metrics_handler))
        .with_state(metrics_auth);
    let idempotency_redis = if config::env_trimmed("REDIS_ENABLED").eq_ignore_ascii_case("true")
        && backplane.redis_available().await
    {
        Some(backplane.clone())
    } else {
        None
    };
    let idempotency_state = Arc::new(onion_platform::idempotency::IdempotencyState::new(
        idempotency_redis,
    ));
    let global_rate_limit = Arc::new(onion_platform::rate_limit::RouteLimit::global(
        1000,
        Duration::from_secs(1),
    ));
    let auth_rate_limits = Arc::new(onion_platform::rate_limit::AuthRouteLimitTable::new());

    let bare = Router::new()
        .route("/", get(root))
        .route("/health", get(health))
        .route("/favicon.ico", get(favicon))
        .route("/version", get(version))
        .with_state(state)
        .merge(cache_router)
        .merge(portal_router)
        .merge(guide_router)
        .merge(emailtest_router)
        .merge(caret_router)
        .merge(caret_chat_router)
        .merge(cdn)
        .merge(websitelead_router)
        .merge(activity_router)
        .merge(quota_router)
        .merge(feedback_router)
        .merge(support_settings_router)
        .merge(crm_settings_router)
        .merge(onion_crm_sales::api::router(sales))
        .merge(onion_crm_customers::api::router(customers))
        .merge(onion_automations::api::router(automations))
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
        .merge(flow_workspaces)
        .merge(flow_notifications)
        .merge(hr_timesheet_router)
        .merge(hr_one_on_one_router)
        .merge(hr_reviews_router)
        .merge(hr_setup_router)
        .merge(hr_core_router)
        .merge(hr_staff_router)
        .merge(hr_attendance_router)
        .merge(hr_payroll_router)
        .merge(hr_report_router)
        .merge(hr_time_off_router)
        .merge(hub_onboarding_router)
        .merge(hub_menu_router)
        .merge(hub_admin_router)
        .merge(hr_document_router)
        .merge(hr_department_router)
        .merge(hr_dashboard_router)
        .merge(hr_benefits_router)
        .merge(hr_training_router)
        .merge(hr_performance_router)
        .merge(hr_work_schedule_router)
        .merge(hr_shift_router)
        .merge(hr_time_router)
        .merge(billing_router)
        .merge(console_router)
        .merge(subscription_router)
        .merge(addons_router)
        .merge(apps_router)
        .merge(day_summary_router)
        .merge(pos_dashboard_router)
        .merge(combos_router)
        .merge(crm_campaigns_router)
        .merge(crm_segments_router)
        .merge(erp_brands_router)
        .merge(erp_categories_router)
        .merge(erp_stock_takes_router)
        .merge(erp_stock_transfers_router)
        .merge(erp_suppliers_router)
        .merge(erp_variants_router)
        .merge(recipes)
        .merge(inventory_reports)
        .merge(purchasing)
        .merge(erp_catalog)
        .merge(erp_warehouses_router)
        .merge(finance_bills_router)
        .merge(accounts)
        .merge(finance_reports)
        .merge(finance_settings)
        .merge(insights)
        .merge(recurring)
        .merge(invoices)
        .merge(expense_router)
        .merge(finance_quotes_router)
        .merge(hr_equipment_router)
        .merge(hr_leave_router)
        .merge(hr_onboarding_router)
        .merge(hr_overtime_router)
        .merge(pos_gift_cards_router)
        .merge(pos_manager_router)
        .merge(pos_reasons_router)
        .merge(pos_receipts_router)
        .merge(pos_sessions_router)
        .merge(pos_access_router)
        .merge(pos_users_router)
        .merge(register_router)
        .merge(register_review_router)
        .merge(picker_router)
        .merge(audit_router)
        .merge(statements)
        .merge(pos_locations_router)
        .merge(pos_terminals_router)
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
        .merge(store_categories_router)
        .merge(store_products_router)
        .merge(store_orders_router)
        .merge(hub_user_router)
        .merge(hub_business_router)
        .merge(hub_currency_router)
        .merge(hub_dashboard_router)
        .merge(hub_caret_router)
        .merge(onion_pager::api::staff_router(pager))
        .merge(order_router)
        .merge(recruit_careers_router)
        .merge(recruit_voxhire_router)
        .merge(notifications)
        .merge(notification_inbox)
        .merge(tickets)
        .merge(identity_router)
        .merge(status_router)
        .merge(metrics_router)
        .merge(sockets)
        .merge(public_pager)
        .merge(public_orders)
        .merge(public_menu)
        .merge(hub_menu_public_router)
        .merge(hub_business_public_router)
        .merge(unsubscribe)
        .merge(marketing)
        .fallback(go_not_found)
        .method_not_allowed_fallback(go_method_not_allowed)
        .layer(axum::extract::DefaultBodyLimit::disable());
    let authenticated = bare
        .clone()
        // Applied innermost first; runtime order outer -> inner is:
        // recover, security headers, CORS, compression, body limit, global
        // rate limit, auth-route rate limit, timeout, metrics, Partials key,
        // auth, device, subscription enforcement, idempotency, POS operator
        // header.
        .layer(from_fn(onion_platform::posoperator::header_middleware))
        .layer(from_fn_with_state(
            idempotency_state,
            onion_platform::idempotency::idempotency_middleware,
        ))
        .layer(from_fn_with_state(
            subscription_state,
            onion_platform::subscription::subscription_enforcement_middleware,
        ))
        .layer(from_fn(onion_platform::device::device_middleware))
        .layer(from_fn_with_state(identity_service, auth::auth_middleware));
    // A request with the Partials key skips auth and everything inside it,
    // and still passes every layer outside it.
    let authenticated = match partials::PartialsBypass::from_env(bare) {
        Some(bypass) => authenticated.layer(from_fn_with_state(
            Arc::new(bypass),
            partials::bypass_middleware,
        )),
        None => authenticated,
    };
    let router = authenticated
        .layer(from_fn(onion_platform::metrics::metrics_middleware))
        .layer(from_fn(onion_platform::http::request_timeout_middleware))
        .layer(from_fn_with_state(
            auth_rate_limits,
            onion_platform::rate_limit::auth_route_rate_limit_middleware,
        ))
        .layer(from_fn_with_state(
            global_rate_limit,
            onion_platform::rate_limit::enforce,
        ))
        .layer(from_fn(onion_platform::http::request_body_limit_middleware))
        .layer(from_fn(onion_platform::http::compression_middleware))
        .layer(from_fn(cors_middleware))
        .layer(from_fn(security_headers_middleware))
        .layer(from_fn(recover_middleware));
    // Caret reads through this router, so its reads pass every check above.
    caret_gateway.connect(router.clone());

    let port = config::listen_port("9999");
    let address: SocketAddr = format!("0.0.0.0:{port}")
        .parse()
        .map_err(|error| format!("invalid listen port {port:?}: {error}"))?;
    let listener = tokio::net::TcpListener::bind(address)
        .await
        .map_err(|error| format!("failed to bind {address}: {error}"))?;

    axum::serve(
        listener,
        router.into_make_service_with_connect_info::<std::net::SocketAddr>(),
    )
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
        },
    )
}

async fn go_not_found() -> Response {
    Response::builder()
        .status(StatusCode::NOT_FOUND)
        .header(header::CONTENT_TYPE, "text/plain; charset=utf-8")
        .header("x-content-type-options", "nosniff")
        .body(Body::from("404 page not found\n"))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

async fn go_method_not_allowed() -> Response {
    Response::builder()
        .status(StatusCode::METHOD_NOT_ALLOWED)
        .header(header::CONTENT_TYPE, "text/plain; charset=utf-8")
        .header("x-content-type-options", "nosniff")
        .body(Body::from("Method Not Allowed\n"))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}
