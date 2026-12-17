package main

import (
	crmcontract "github.com/voxire/onion/internal/contracts/crm"
	poscontract "github.com/voxire/onion/internal/contracts/pos"
	flowreferences "github.com/voxire/onion/internal/modules/flow/references"
	identityadapter "github.com/voxire/onion/internal/modules/flow/workspaces/adapters/identity"
	posreferences "github.com/voxire/onion/internal/modules/pos/references"
	"github.com/voxire/onion/internal/platform/authorization"

	"context"
	"crypto/sha256"
	"encoding/json"
	"errors"
	"fmt"
	"os"
	"strconv"
	"strings"
	"time"

	"github.com/voxire/onion/internal/platform/eventbus"
	"github.com/voxire/onion/internal/platform/posoperator"
	"github.com/voxire/onion/internal/platform/snips"

	"github.com/voxire/onion/internal/modules/activity"
	"github.com/voxire/onion/internal/modules/aiquery"
	"github.com/voxire/onion/internal/modules/aiquota"
	"github.com/voxire/onion/internal/modules/automations"
	booking_appointments "github.com/voxire/onion/internal/modules/booking/appointments"
	booking_calendar "github.com/voxire/onion/internal/modules/booking/calendar"
	booking_dashboard "github.com/voxire/onion/internal/modules/booking/dashboard"
	booking_reminders "github.com/voxire/onion/internal/modules/booking/reminders"
	booking_resources "github.com/voxire/onion/internal/modules/booking/resources"
	booking_services "github.com/voxire/onion/internal/modules/booking/services"
	booking_waitlist "github.com/voxire/onion/internal/modules/booking/waitlist"
	"github.com/voxire/onion/internal/modules/cacheops"
	echo "github.com/voxire/onion/internal/modules/caret"
	"github.com/voxire/onion/internal/modules/caret/memory"
	"github.com/voxire/onion/internal/modules/crm/campaigns"
	crmsales "github.com/voxire/onion/internal/modules/crm/crm_sales"
	salesadapters "github.com/voxire/onion/internal/modules/crm/crm_sales/adapters"
	crmsettings "github.com/voxire/onion/internal/modules/crm/crm_settings"
	"github.com/voxire/onion/internal/modules/crm/customers"
	"github.com/voxire/onion/internal/modules/crm/feedback"
	"github.com/voxire/onion/internal/modules/crm/loyalty"
	"github.com/voxire/onion/internal/modules/crm/segments"
	"github.com/voxire/onion/internal/modules/crm/templates"
	"github.com/voxire/onion/internal/modules/emailtest"
	"github.com/voxire/onion/internal/modules/erp/brands"
	"github.com/voxire/onion/internal/modules/erp/categories"
	erpsettings "github.com/voxire/onion/internal/modules/erp/erp_settings"
	"github.com/voxire/onion/internal/modules/erp/inventory"
	"github.com/voxire/onion/internal/modules/erp/onlineorders"
	"github.com/voxire/onion/internal/modules/erp/price_lists"
	"github.com/voxire/onion/internal/modules/erp/products"
	"github.com/voxire/onion/internal/modules/erp/purchase_orders"
	"github.com/voxire/onion/internal/modules/erp/recipes"
	stocktakes "github.com/voxire/onion/internal/modules/erp/stock_takes"
	stocktransfers "github.com/voxire/onion/internal/modules/erp/stock_transfers"
	"github.com/voxire/onion/internal/modules/erp/store_categories"
	"github.com/voxire/onion/internal/modules/erp/store_products"
	"github.com/voxire/onion/internal/modules/erp/suppliers"
	"github.com/voxire/onion/internal/modules/erp/variants"
	"github.com/voxire/onion/internal/modules/erp/warehouses"
	"github.com/voxire/onion/internal/modules/finance/accounts"
	bankaccounts "github.com/voxire/onion/internal/modules/finance/bank_accounts"
	"github.com/voxire/onion/internal/modules/finance/bills"
	"github.com/voxire/onion/internal/modules/finance/expenses"
	financebankfeeds "github.com/voxire/onion/internal/modules/finance/finance_bank_feeds"
	financereconciliation "github.com/voxire/onion/internal/modules/finance/finance_reconciliation"
	financereports "github.com/voxire/onion/internal/modules/finance/finance_reports"
	"github.com/voxire/onion/internal/modules/finance/invoices"
	invoiceadapters "github.com/voxire/onion/internal/modules/finance/invoices/adapters"
	"github.com/voxire/onion/internal/modules/finance/journal"
	"github.com/voxire/onion/internal/modules/finance/quotes"
	recurringinvoices "github.com/voxire/onion/internal/modules/finance/recurring_invoices"
	"github.com/voxire/onion/internal/modules/finance/tax"
	flow_insights "github.com/voxire/onion/internal/modules/flow/insights"
	"github.com/voxire/onion/internal/modules/flow/workspaces"
	workspaceadapters "github.com/voxire/onion/internal/modules/flow/workspaces/adapters"
	"github.com/voxire/onion/internal/modules/hr/benefits"
	"github.com/voxire/onion/internal/modules/hr/departments"
	"github.com/voxire/onion/internal/modules/hr/documents"
	"github.com/voxire/onion/internal/modules/hr/hr_attendance"
	"github.com/voxire/onion/internal/modules/hr/hr_core"
	"github.com/voxire/onion/internal/modules/hr/hr_dashboard"
	"github.com/voxire/onion/internal/modules/hr/hr_documents"
	"github.com/voxire/onion/internal/modules/hr/hr_equipment"
	"github.com/voxire/onion/internal/modules/hr/hr_leave"
	leaveadapters "github.com/voxire/onion/internal/modules/hr/hr_leave/adapters"
	"github.com/voxire/onion/internal/modules/hr/hr_onboarding"
	"github.com/voxire/onion/internal/modules/hr/hr_overtime"
	"github.com/voxire/onion/internal/modules/hr/hr_payroll"
	"github.com/voxire/onion/internal/modules/hr/hr_performance"
	"github.com/voxire/onion/internal/modules/hr/hr_reports"
	"github.com/voxire/onion/internal/modules/hr/hr_setup"
	"github.com/voxire/onion/internal/modules/hr/hr_shifts"
	"github.com/voxire/onion/internal/modules/hr/hr_time"
	oneonones "github.com/voxire/onion/internal/modules/hr/one_on_ones"
	"github.com/voxire/onion/internal/modules/hr/payroll"
	"github.com/voxire/onion/internal/modules/hr/reviews"
	"github.com/voxire/onion/internal/modules/hr/staff"
	"github.com/voxire/onion/internal/modules/hr/time_off"
	timeoffadapters "github.com/voxire/onion/internal/modules/hr/time_off/adapters"
	"github.com/voxire/onion/internal/modules/hr/timesheets"
	"github.com/voxire/onion/internal/modules/hr/training"
	hubmenu "github.com/voxire/onion/internal/modules/hub_menu"
	"github.com/voxire/onion/internal/modules/insights"
	insightsadapters "github.com/voxire/onion/internal/modules/insights/adapters"
	"github.com/voxire/onion/internal/modules/insights/kpis"
	"github.com/voxire/onion/internal/modules/integrations"
	"github.com/voxire/onion/internal/modules/notifications"
	"github.com/voxire/onion/internal/modules/organization/addons"
	apikeys "github.com/voxire/onion/internal/modules/organization/api_keys"
	"github.com/voxire/onion/internal/modules/organization/apps"
	"github.com/voxire/onion/internal/modules/organization/billing"
	"github.com/voxire/onion/internal/modules/organization/business"
	businessadapters "github.com/voxire/onion/internal/modules/organization/business/adapters"
	"github.com/voxire/onion/internal/modules/organization/config"
	"github.com/voxire/onion/internal/modules/organization/console"
	orgcurrency "github.com/voxire/onion/internal/modules/organization/currency"
	"github.com/voxire/onion/internal/modules/organization/featuresupport"
	"github.com/voxire/onion/internal/modules/organization/oauth"
	"github.com/voxire/onion/internal/modules/organization/roles"
	"github.com/voxire/onion/internal/modules/organization/scopes"
	"github.com/voxire/onion/internal/modules/organization/security"
	"github.com/voxire/onion/internal/modules/organization/subscriptions"
	"github.com/voxire/onion/internal/modules/organization/team"
	teamadapters "github.com/voxire/onion/internal/modules/organization/team/adapters"
	"github.com/voxire/onion/internal/modules/organization/user"
	"github.com/voxire/onion/internal/modules/pager"
	"github.com/voxire/onion/internal/modules/portal"
	"github.com/voxire/onion/internal/modules/pos/audit"
	"github.com/voxire/onion/internal/modules/pos/cashmovements"
	"github.com/voxire/onion/internal/modules/pos/combos"
	"github.com/voxire/onion/internal/modules/pos/daysummary"
	"github.com/voxire/onion/internal/modules/pos/floors"
	"github.com/voxire/onion/internal/modules/pos/giftcards"
	"github.com/voxire/onion/internal/modules/pos/kds"
	"github.com/voxire/onion/internal/modules/pos/locations"
	posloyalty "github.com/voxire/onion/internal/modules/pos/loyalty"
	"github.com/voxire/onion/internal/modules/pos/manager"
	"github.com/voxire/onion/internal/modules/pos/memberlocations"
	"github.com/voxire/onion/internal/modules/pos/modifiers"
	"github.com/voxire/onion/internal/modules/pos/orders"
	"github.com/voxire/onion/internal/modules/pos/reasons"
	"github.com/voxire/onion/internal/modules/pos/receipts"
	"github.com/voxire/onion/internal/modules/pos/sessions"
	"github.com/voxire/onion/internal/modules/pos/settings"
	"github.com/voxire/onion/internal/modules/pos/storecredit"
	"github.com/voxire/onion/internal/modules/pos/tables"
	"github.com/voxire/onion/internal/modules/pos/terminals"
	"github.com/voxire/onion/internal/modules/pos/users"
	"github.com/voxire/onion/internal/modules/recruit/careers"
	careersadapters "github.com/voxire/onion/internal/modules/recruit/careers/adapters"
	"github.com/voxire/onion/internal/modules/recruit/voxhire"
	store_checkout "github.com/voxire/onion/internal/modules/store/checkout"
	store_payments "github.com/voxire/onion/internal/modules/store/payments"
	store_shipping "github.com/voxire/onion/internal/modules/store/shipping"
	"github.com/voxire/onion/internal/modules/store/storefronts"
	store_themes "github.com/voxire/onion/internal/modules/store/themes"
	supportcanned "github.com/voxire/onion/internal/modules/support/canned"
	supportcustomers "github.com/voxire/onion/internal/modules/support/customers"
	supportinbox "github.com/voxire/onion/internal/modules/support/inbox"
	supportknowledge "github.com/voxire/onion/internal/modules/support/knowledge"
	supportsettings "github.com/voxire/onion/internal/modules/support/settings"
	supporttickets "github.com/voxire/onion/internal/modules/support/tickets"
	"github.com/voxire/onion/internal/modules/webhooks"
	"github.com/voxire/onion/internal/modules/websitelead"
	"github.com/voxire/onion/internal/platform/cdn"
	platformConfig "github.com/voxire/onion/internal/platform/config"
	"github.com/voxire/onion/internal/platform/database/dbclient"
	"github.com/voxire/onion/internal/platform/logger"
	"github.com/voxire/onion/internal/platform/tenant"
)

// posRegisterFlag is the per-business flag that turns on the POS Register.
const posRegisterFlag = "app.pos.register"

func initializeModules(ctx context.Context) *apiModules {
	tenant.SetScopeResolver(scopes.NewCachedReader(scopes.NewReader(dbclient.Pool()), 30*time.Second))
	flowReferenceReader := flowreferences.NewReader(dbclient.Pool())
	posReferenceReader := posreferences.NewReader(dbclient.Pool())
	_ = authorization.SetScopeLookup(func(ctx context.Context, businessID int64, scopeType string, id int64) (bool, error) {
		if scopeType == "flow_project" {
			return flowReferenceReader.ProjectExists(ctx, businessID, id)
		}
		return posReferenceReader.LocationExists(ctx, businessID, id)
	})

	memoryModule := memory.NewModule(ctx, dbclient.Pool()).WithIdentityReaders(scopes.NewReader(dbclient.Pool()).DefaultBusiness, scopes.NewReader(dbclient.Pool()).AssistantIdentity)
	subscriptionsModule := subscriptions.NewModule(ctx, dbclient.Pool())
	aiQuotaModule := aiquota.NewModule(ctx, dbclient.Pool(), subscriptionsModule)
	aiQueryModule := aiquery.NewModule(ctx)
	businessModule := business.NewModule(ctx, dbclient.Pool())
	addonsModule := addons.NewModule(ctx, dbclient.Pool())
	hrCoreModule := hr_core.NewModule(ctx, dbclient.Pool()).
		WithAccountEmailReader(scopes.NewReader(dbclient.Pool()).AccountEmail).
		WithBusinessOwnerResolver(businessModule).
		WithBusinessIdentityResolver(businessModule)
	hrPublicLocationReader := businessadapters.NewHRPublicLocationReader(hrCoreModule)
	businessModule.WithPublicLocationReader(hrPublicLocationReader)
	hrStaffModule := staff.NewModule(ctx, dbclient.Pool(), hrCoreModule)
	hrAttendanceModule := hr_attendance.NewModule(ctx, dbclient.Pool(), hrCoreModule)
	hrLeaveModule := hr_leave.NewModule(ctx, dbclient.Pool(), hrCoreModule)
	hrOvertimeModule := hr_overtime.NewModule(ctx, dbclient.Pool(), hrCoreModule)
	hrPayrollModule := hr_payroll.NewModule(ctx, dbclient.Pool(), hrCoreModule)
	hrTimeModule := hr_time.NewModule(ctx, dbclient.Pool(), hrCoreModule)
	configModule := config.NewModule(ctx, dbclient.Pool())
	customersModule := customers.NewModule(ctx, dbclient.Pool()).
		WithReportingTimezone(businessModule.ReportingTimezone).
		WithBusinessOwnerResolver(businessModule.GetBusinessOwnerID).
		WithCampaignDelivery(crmCampaignSender(configModule, businessModule), crmUnsubscribeKey(platformConfig.GlobalConfig.JWTSecret), platformConfig.GlobalConfig.PublicAPIURL)
	automationContacts := func(ctx context.Context, customerID, businessID int64) (automations.CustomerContact, bool, error) {
		recipient, found, err := customersModule.ResolveEmailRecipient(ctx, businessID, customerID)
		return automations.CustomerContact{Email: recipient.Email, Name: recipient.Name}, found, err
	}
	campaignsModule := campaigns.NewModule(ctx, dbclient.Pool())
	inventoryModule := inventory.NewModule(ctx, dbclient.Pool())
	productsModule := products.NewModule(ctx, dbclient.Pool())
	productsModule.SetCatalogOnlineOrdering(addonsModule.PublicMenuEnabled)
	categoriesModule := categories.NewModule(ctx, dbclient.Pool())
	brandsModule := brands.NewModule(ctx, dbclient.Pool())
	loyaltyModule := loyalty.NewModule(ctx, dbclient.Pool())
	reviewsModule := reviews.NewModule(ctx, dbclient.Pool())
	segmentsModule := segments.NewModule(ctx, dbclient.Pool())
	// flowInsights is constructed first: insights.dashboard.v1's Flow-shaped
	// projections delegate to it rather than querying flow_* directly.
	flowInsightsModule := flow_insights.NewModule(ctx, dbclient.Pool())
	teamModule := team.NewModule(ctx, dbclient.Pool())
	workspacesModule := workspaces.NewModule(ctx, dbclient.Pool()).WithIdentityReaders(identityadapter.NewIdentityReader(scopes.NewReader(dbclient.Pool())), scopes.NewReader(dbclient.Pool()).AccountByEmail, scopes.NewReader(dbclient.Pool()).BusinessUserByUsername)
	userModule := func() *user.Module {
		cfg := platformConfig.GlobalConfig
		m := user.NewModule(ctx, dbclient.Pool(), cfg.GoogleOAuthClientID)
		m.WithBusinessProvisioner(hrCoreModule)
		m.SetEmployeeProvisioner(hrCoreModule)
		m.WithGoogleOAuth(cfg.GoogleOAuthClientID, cfg.GoogleOAuthClientSecret, cfg.GoogleOAuthRedirectURI)
		m.WithAvatarPhotoBaseURL(cfg.CDNBaseURL)
		return m
	}()
	workspacesModule.SetWorkDayLineStore(workspaceadapters.NewHRTimeWorkDayLineStore(hrTimeModule, hrCoreModule))
	workspacesModule.SetWorkdayRosterSource(workspaceadapters.NewWorkdayRosterSource(hrCoreModule, teamModule))
	workspacesModule.SetInsightsMemberProfileSource(workspaceadapters.NewInsightsMemberProfileSource(userModule))
	workspacesModule.SetPresenceSource(workspaceadapters.NewPresenceSource(hrCoreModule, hrLeaveModule))
	workspacesModule.SetCycleLeaveSource(workspaceadapters.NewCycleLeaveSource(hrCoreModule, hrLeaveModule))
	workspacesModule.Service().SetLabourCostProvider(hrPayrollModule.LabourCostProvider())
	// The project dashboard asks Flow who may see a project rather than
	// restating Flow's privacy rules.
	flowInsightsModule.SetProjectAccess(workspacesModule)
	notificationScopes := scopes.NewReader(dbclient.Pool())
	notificationsModule := notifications.NewModule(ctx, dbclient.Pool()).
		WithMembers(notificationScopes).
		WithActorNames(notificationActorNames(notificationScopes)).
		WithPeople(notificationPeople(notificationScopes)).
		WithAccess(teamModule.Service().GetEffectiveAccess).
		WithPushFromEnv(ctx)
	workspacesModule.SetNotificationStore(workspaceadapters.NewNotificationStore(notificationsModule))
	hrLeaveModule.SetNotifier(leaveadapters.NewLeaveNotifier(notificationsModule))
	timeOffModule := time_off.NewModule(ctx, dbclient.Pool())
	timeOffModule.SetNotifier(timeoffadapters.NewTimeOffNotifier(notificationsModule))
	workspacesModule.SetTargeting(workspaceadapters.NewTargeting(notificationsModule, notificationScopes))
	teamModule.SetNotificationPublisher(teamadapters.NewNotificationPublisher(notificationsModule))
	teamModule.SetMemberProvisioner(teamadapters.NewHRMemberProvisioner(hrCoreModule, hrStaffModule))
	teamModule.SetTerminatedEmployeeSource(teamadapters.NewTerminatedEmployeeSource(hrCoreModule))
	fileLinks := cdn.NewFileURLs(dbclient.Pool(), platformConfig.GlobalConfig.CDNBaseURL).
		WithSigningSecret(platformConfig.GlobalConfig.CDNAPIKey)
	workspacesModule.WithFileLinks(fileLinks)
	expensesModule := expenses.NewModule(ctx, dbclient.Pool()).WithFileLinks(fileLinks)
	webhooksModule := webhooks.NewModule(ctx, dbclient.Pool())
	validateMenuLocation := newMenuLocationValidator(dbclient.Pool())
	validateMenuTable := newMenuTableValidator(dbclient.Pool())
	validateMenuItem := newMenuItemValidator(dbclient.Pool())
	featureSupportModule := featuresupport.NewModule(ctx, dbclient.Pool())
	// Unlaunched Flow features are off unless their flag is on for the
	// business or user; a missing flag row counts as off.
	workspacesModule.SetFeatureGate(func(gateCtx context.Context, key string, businessID, userID int64) bool {
		return featureSupportModule.IsEnabledFor(gateCtx, key, businessID, userID, false)
	})
	hubMenuModule := hubmenu.NewModule(ctx, dbclient.Pool()).
		WithFeatureFlagChecker(featureSupportModule.IsFlagEnabled).
		WithGuestCapturer(func(capCtx context.Context, businessID, _ int64, name, phone, email, _ string) error {
			_, err := customersModule.CapturePublicContact(capCtx, businessID, crmcontract.CustomerContactCaptured{
				Name:  name,
				Phone: phone,
				Email: email,
			})
			return err
		}).
		WithHostResolver(func(resolveCtx context.Context, host string) (int64, string, bool, error) {
			bizID, found, err := configModule.ResolveVerifiedDomainBusinessID(resolveCtx, host)
			if err != nil {
				return 0, "", false, err
			}
			if found {
				cfg, cfgErr := configModule.ConfigService.GetConfig(resolveCtx, strconv.FormatInt(bizID, 10))
				if cfgErr != nil {
					return bizID, "", true, nil
				}
				return bizID, strings.TrimSpace(cfg.BusinessSlug), true, nil
			}
			// Fallback: resolve `<business-slug>.rtylr.com` subdomains for branded
			// menu links while ignoring reserved platform hosts.
			const suffix = ".rtylr.com"
			if strings.HasSuffix(host, suffix) {
				sub := strings.TrimSuffix(host, suffix)
				if sub != "" && !strings.Contains(sub, ".") && !isReservedPlatformSubdomain(sub) {
					slugBizID, _, _, slugErr := businessModule.PublicBusinessBySlug(resolveCtx, sub)
					if slugErr == nil && slugBizID > 0 {
						return slugBizID, sub, true, nil
					}
				}
			}
			return 0, "", false, nil
		}).
		WithEventDispatcher(webhooksModule.DispatchEvent).
		WithTenantValidator(hubmenu.TenantValidator{
			ValidateLocation: validateMenuLocation,
			ValidateTable:    validateMenuTable,
			ValidateMenuItem: validateMenuItem,
		}).
		WithTranslator(func(trCtx context.Context, targetLocale string, inputs []string) ([]string, error) {
			if len(inputs) == 0 {
				return inputs, nil
			}
			aiClient, clientErr := snips.NewClient(trCtx)
			if clientErr != nil || aiClient == nil {
				return inputs, nil
			}
			payload, _ := json.Marshal(inputs)
			prompt := fmt.Sprintf(
				"Translate each restaurant/retail menu string in this JSON array into locale %q. Return ONLY a JSON array of strings with the exact same length and order.\nInput: %s",
				targetLocale, string(payload),
			)
			raw, compErr := aiClient.CompleteTextWithOptions(trCtx, prompt, snips.DeterministicJSONCompletionOptions())
			if compErr != nil {
				return nil, compErr
			}
			trimmed := strings.TrimSpace(raw)
			if strings.HasPrefix(trimmed, "```") {
				trimmed = strings.TrimPrefix(trimmed, "```json")
				trimmed = strings.TrimPrefix(trimmed, "```")
				trimmed = strings.TrimSuffix(trimmed, "```")
				trimmed = strings.TrimSpace(trimmed)
			}
			var out []string
			if err := json.Unmarshal([]byte(trimmed), &out); err != nil || len(out) != len(inputs) {
				return nil, fmt.Errorf("translation output format mismatch")
			}
			return out, nil
		})
	posOrdersModule := orders.NewModule(ctx, dbclient.Pool()).
		WithSalesProductReader(productsModule.SalesProduct).
		WithCustomerExistsReader(customersModule.CustomerExists).
		WithBaseCurrencyReader(businessModule.ReportingCurrency).
		WithProductStockReader(productsModule.ProductStockAvailability).
		WithOnlineOrderingReader(func(ordCtx context.Context, businessID int64) (bool, error) {
			if !featureSupportModule.IsFlagEnabled(ordCtx, "app.menu.ordering", true) {
				return false, nil
			}
			enabled, err := addonsModule.OnlineOrderingEnabled(ordCtx, businessID)
			if err != nil {
				return false, err
			}
			if enabled {
				return true, nil
			}
			// Allow standalone Digital Menu ordering (routing into Portal Orders)
			// when the Menu app is active and ordering is enabled on the published menu.
			menuEnabled, menuErr := addonsModule.PublicMenuEnabled(ordCtx, businessID)
			if menuErr != nil || !menuEnabled {
				return false, menuErr
			}
			return hubMenuModule.IsPublishedOrderingEnabled(ordCtx, businessID), nil
		}).
		WithPaymentRedirectResolver(hubMenuModule.ResolvePaymentRedirectURL).
		WithBranchItemPriceResolver(hubMenuModule.ResolveBranchItemOverride).
		WithPublicOrderTenancyValidator(func(vCtx context.Context, businessID, locationID, tableID int64) error {
			if err := validateMenuLocation(vCtx, businessID, locationID); err != nil {
				return err
			}
			return validateMenuTable(vCtx, businessID, tableID)
		}).
		WithPublicOrderHook(func(hookCtx context.Context, businessID, locationID, tableID, orderID int64, orderNumber, fulfillmentMode, customerName, customerPhone, customerEmail string, crmOptIn bool, total float64) {
			if crmOptIn && (customerPhone != "" || customerEmail != "") {
				if customerPhone != "" {
					_ = hubMenuModule.AwardStampsForOrder(hookCtx, businessID, locationID, orderID, customerPhone, customerName, total)
				}
				_, _ = customersModule.CapturePublicContact(hookCtx, businessID, crmcontract.CustomerContactCaptured{
					Name:       customerName,
					Phone:      customerPhone,
					Email:      customerEmail,
					TotalSpent: total,
					CountVisit: true,
				})
			}
			_ = webhooksModule.DispatchEvent(hookCtx, eventbus.Event{
				Type:        "menu.order.created",
				BusinessID:  businessID,
				SubjectType: "pos_order",
				SubjectID:   orderID,
				OccurredAt:  time.Now().UTC(),
				Payload: map[string]any{
					"order_id":         orderID,
					"order_number":     orderNumber,
					"business_id":      businessID,
					"location_id":      locationID,
					"table_id":         tableID,
					"fulfillment_mode": fulfillmentMode,
					"customer_name":    customerName,
					"customer_phone":   customerPhone,
					"customer_email":   customerEmail,
					"crm_opt_in":       crmOptIn,
					"total":            total,
				},
			})
		})
	posMemberLocationsModule := memberlocations.NewModule(ctx, dbclient.Pool()).
		WithIdentityReaders(scopes.NewReader(dbclient.Pool()).BusinessUserName, scopes.NewReader(dbclient.Pool()).IsBusinessUser)
	posLocationsModule := locations.NewModule(ctx, dbclient.Pool()).
		WithLocationLimitReader(scopes.NewReader(dbclient.Pool()).LocationLimit).
		WithOnLocationCreated(func(hookCtx context.Context, businessID, creatorUserID, locationID int64) {
			if businessID <= 0 || creatorUserID <= 0 || locationID <= 0 {
				return
			}
			_, _ = posMemberLocationsModule.Assign(hookCtx, businessID, creatorUserID, locationID, true, true, true)
		})
	businessModule.WithPublicLocationReader(func(locCtx context.Context, businessID int64) ([]business.PublicLocation, error) {
		hrLocs, hrErr := hrPublicLocationReader(locCtx, businessID)
		if hrErr != nil {
			hrLocs = nil
		}
		posLocs, posErr := posLocationsModule.ListLocations(locCtx, businessID)
		if posErr != nil {
			if hrErr != nil {
				return nil, hrErr
			}
			return hrLocs, nil
		}
		seenSlugs := make(map[string]struct{}, len(hrLocs))
		out := make([]business.PublicLocation, 0, len(hrLocs)+len(posLocs))
		for _, loc := range hrLocs {
			if loc.Slug != "" {
				seenSlugs[strings.ToLower(loc.Slug)] = struct{}{}
			}
			out = append(out, loc)
		}
		for _, pl := range posLocs {
			if !pl.IsActive {
				continue
			}
			slug := publicLocationSlug(pl.Name, pl.ID)
			if _, dup := seenSlugs[slug]; dup {
				continue
			}
			seenSlugs[slug] = struct{}{}
			out = append(out, business.PublicLocation{
				ID:       pl.ID,
				Name:     pl.Name,
				Slug:     slug,
				Address:  pl.Address,
				Timezone: "UTC",
				IsActive: true,
			})
		}
		return out, nil
	})
	inventoryModule.WithPOSBranchInfoReader(posLocationsModule.StockBranchInfo)
	posOrdersModule.WithStockEventHook(inventoryModule.DispatchEvent)
	posTerminalsModule := terminals.NewModule(ctx, dbclient.Pool())
	posOperator := posOperatorSigner(platformConfig.GlobalConfig.JWTSecret)
	posUsersModule := users.NewModule(ctx, dbclient.Pool()).
		WithAuthorizationVersionReader(scopes.NewReader(dbclient.Pool()).AuthorizationVersion).
		WithBusinessMemberReader(scopes.NewReader(dbclient.Pool()).IsBusinessUser).
		WithOperatorSigner(posOperator)
	// One Register gate for every Register route: entries and the lists a
	// Register step reads. It checks Use the Register against the PIN employee
	// whose token the till sends.
	registerGate := posoperator.NewGate(posOperator, teamModule.Service(), posUsersModule.OperatorOnRoster)
	posUsersModule.WithRegisterGate(registerGate)
	expensesModule.WithRegisterGate(registerGate)
	productsModule.WithRegisterGate(registerGate)
	posFloorsModule := floors.NewModule(ctx, dbclient.Pool())
	posTablesModule := tables.NewModule(ctx, dbclient.Pool())
	posModifiersModule := modifiers.NewModule(ctx, dbclient.Pool())
	posAuditModule := audit.NewModule(ctx, dbclient.Pool()).WithTill(registerGate)
	// Voids, refunds, discounts, splits, moves and reopens write History lines.
	posOrdersModule.WithOrderHistory(posAuditModule.History(), registerGate)
	posSessionsModule := sessions.NewModule(ctx, dbclient.Pool(), businessModule.ReportingCurrency).
		WithHistory(posAuditModule.History())
	// Register entries take their accepted currencies, decimals and rates
	// from Organization's currency module.
	currenciesModule := orgcurrency.NewModule(dbclient.Pool(), businessModule.ReportingCurrency)
	// A sale can be paid, and given change, in any currency the business
	// accepts; its flagged rates reach the same History as Register entries.
	posOrdersModule.WithCurrencyQuotes(currenciesModule).WithHistory(posAuditModule.History())
	posCashMovementsModule := cashmovements.NewModule(ctx, dbclient.Pool(), currenciesModule).
		WithOperator(registerGate).
		WithReceiptLinks(fileLinks).
		WithHistory(posAuditModule.History()).
		// Register entries post to the Finance journal only while the
		// business has the POS Register: Finance and the Register go live
		// together, and a Cash-only business keeps entering its own expenses.
		// A flag lookup that fails refuses the entry for the till to retry,
		// rather than recording it without its posting.
		WithFinancePosting(func(ctx context.Context, businessID int64) (bool, error) {
			return featureSupportModule.EnabledFor(ctx, posRegisterFlag, businessID, 0)
		}, businessModule.ReportingTimezone)
	// An expense paid at the till becomes a Finance expense. Port in
	// contracts/pos; expenses implements it; neither module imports the other.
	posCashMovementsModule.SetRegisterExpenses(expensesModule)
	// A manager's review of one comes back the same way.
	expensesModule.SetRegisterReviews(posCashMovementsModule, currenciesModule, scopes.NewReader(dbclient.Pool()).BusinessUserName)
	suppliersModule := suppliers.NewModule(ctx, dbclient.Pool()).WithRegisterGate(registerGate)
	warehousesModule := warehouses.NewModule(ctx, dbclient.Pool())
	purchaseOrdersModule := purchase_orders.NewModule(ctx, dbclient.Pool()).WithRegisterGate(registerGate)
	stockTransfersModule := stocktransfers.NewModule(ctx, dbclient.Pool())
	bankAccountsModule := bankaccounts.NewModule(ctx, dbclient.Pool()).WithReportingCurrency(businessModule.ReportingCurrency)
	billsModule := bills.NewModule(ctx, dbclient.Pool()).WithPurchaseOrderReader(purchaseOrdersModule.Exists).WithRegisterGate(registerGate)
	quotesModule := quotes.NewModule(ctx, dbclient.Pool())
	bookingDashboardModule := booking_dashboard.NewModule(ctx, dbclient.Pool())
	bookingAppointmentsModule := booking_appointments.NewModule(ctx, dbclient.Pool())
	bookingCalendarModule := booking_calendar.NewModule(ctx, dbclient.Pool())
	bookingRemindersModule := booking_reminders.NewModule(ctx, dbclient.Pool())
	bookingResourcesModule := booking_resources.NewModule(ctx, dbclient.Pool())
	bookingServicesModule := booking_services.NewModule(ctx, dbclient.Pool())
	bookingWaitlistModule := booking_waitlist.NewModule(ctx, dbclient.Pool())
	financeBankFeedsModule := financebankfeeds.NewModule(ctx, dbclient.Pool())
	financeReconciliationModule := financereconciliation.NewModule(ctx, dbclient.Pool())
	financeReportsModule := financereports.NewModule(ctx, dbclient.Pool()).WithReportingCurrency(businessModule.ReportingCurrency)
	hrReportsModule := hr_reports.NewModule(ctx, dbclient.Pool())
	crmSalesModule := crmsales.NewModule(ctx, dbclient.Pool()).WithMembershipReader(scopes.NewReader(dbclient.Pool()).IsBusinessUser).WithRepReader(crmSalesReps(scopes.NewReader(dbclient.Pool()))).
		WithNotifier(salesadapters.NewSalesNotifier(notificationsModule))
	// The project dashboard names overdue tasks' assignees the way Flow's task
	// list does, through Flow's own identity reader.
	flowInsightsModule.SetAssigneeNames(workspacesModule.AssigneeNames)
	insightsModule := insights.NewModule(ctx, dbclient.Pool(), insightsadapters.NewFlowReader(flowInsightsModule), insights.DashboardReaders{
		Finance:  financeReportsModule,
		POS:      posOrdersModule,
		CRM:      customersModule,
		CRMSales: crmSalesModule,
		// Invoices tagged with a Work project, for the project dashboard.
		FinanceProjects: financeReportsModule,
	}, insights.Sources{
		Finance:           financeReportsModule,
		HR:                hrReportsModule,
		ERP:               productsModule,
		POS:               posOrdersModule,
		CRM:               customersModule,
		RegisterCash:      cashmovements.NewInsightsReader(dbclient.Pool()),
		RegisterSessions:  sessions.NewInsightsReader(dbclient.Pool()),
		RegisterLocations: posLocationsModule,
		RegisterWasteERP:  inventory.NewInsightsWasteReader(dbclient.Pool()),
		RegisterWastePOS:  locations.NewInsightsWasteReader(dbclient.Pool()),
		Suppliers:         suppliers.NewInsightsReader(dbclient.Pool()),
		ExpenseCategories: financeReportsModule,
		Business:          businessModule,
		Users:             insightsadapters.NewBusinessUserNamesAdapter(scopes.NewReader(dbclient.Pool())),
	})
	insightsModule.SetRegisterFeatureGate(func(gateCtx context.Context, businessID, userID int64) bool {
		return featureSupportModule.IsEnabledFor(gateCtx, posRegisterFlag, businessID, userID, false)
	})
	accountsModule := accounts.NewModule(ctx, dbclient.Pool())
	journalModule := journal.NewModule(ctx, dbclient.Pool())
	journalModule.SetPayrollAccountProvider(accountsModule.PayrollAccountProvider())
	// Approved expenses and invoice payments post to the journal against the
	// standard ledger accounts; reports that read the ledger sync them first.
	journalModule.SetLedgerAccountProvider(accountsModule.LedgerAccountProvider())
	journalModule.SetRegisterAccountProvider(accountsModule.RegisterAccountProvider())
	accountsModule.SetLedgerSyncer(journalModule.LedgerSyncer())
	financeReportsModule.SetLedgerSyncer(journalModule.LedgerSyncer())
	hrPayrollModule.SetFinancePoster(journalModule.PayrollPoster())
	kpisModule := kpis.NewModule(ctx, kpis.Sources{
		Staff:     hrReportsModule,
		Customers: customersModule,
		Products:  productsModule,
		Orders:    posOrdersModule,
	})
	posDaySummaryModule := daysummary.NewModuleWithTimezone(ctx, dbclient.Pool(), businessModule.ReportingTimezone)
	invoicesModule := invoices.NewModule(ctx, dbclient.Pool()).WithRegisterGate(registerGate)
	invoicesModule.SetBillableTimeReader(invoiceadapters.NewBillableTimeReader(hrTimeModule))
	invoicesModule.SetNotifier(invoiceadapters.NewInvoiceNotifier(notificationsModule))
	hrTimeModule.SetInvoiceExistenceProvider(invoicesModule)
	// CRM->FIN-02 (#840): invoices verify a supplied customer_id against the
	// customers module and snapshot its name/email/address onto the invoice.
	// Port lives in invoices; customers implements it; no package imports.
	invoicesModule.SetCustomerSnapshotProvider(customersModule.SnapshotProvider())
	// Invoices can be tagged with the Work project they bill; the tag is
	// verified against the business through flow's reference reader.
	invoicesModule.SetProjectReferenceReader(flowReferenceReader)
	// A POS order put on account becomes an invoice for its customer. Port in
	// contracts/pos; invoices implements it; neither module imports the other.
	posOrdersModule.SetAccountCharger(invoicesModule)
	// A customer paying or leaving money at the till: payments settle their
	// open invoices, and deposits and what is left over become store credit.
	posStoreCreditModule := storecredit.NewModule(dbclient.Pool()).
		WithCustomerExistsReader(customersModule.CustomerExists).
		WithStatementSources(invoicesModule, customersModule.CustomerContact).
		WithRegisterGate(registerGate)
	posCashMovementsModule.WithCustomers(customersModule.CustomerExists, posStoreCreditModule.RegisterEntryHook(invoicesModule))

	storeCategoriesModule := store_categories.NewModule(ctx, dbclient.Pool())
	storeOrdersModule := onlineorders.NewModule(ctx, dbclient.Pool())
	storeProductsModule := store_products.NewModule(ctx, dbclient.Pool())
	supportCannedModule := supportcanned.NewModule(ctx, dbclient.Pool())
	supportCustomersModule := supportcustomers.NewModule(ctx, dbclient.Pool())
	supportInboxModule := supportinbox.NewModule(ctx, dbclient.Pool())
	supportKnowledgeModule := supportknowledge.NewModule(ctx, dbclient.Pool())
	supportTicketsModule := supporttickets.NewModule(ctx, dbclient.Pool())
	taxModule := tax.NewModule(ctx, dbclient.Pool())
	consoleModule := console.NewModule(ctx, dbclient.Pool())
	consoleModule.SetEmployeeProvisioner(hrCoreModule)
	consoleModule.SetSeatChangeRecorder(teamModule.Service())
	consoleModule.SetUserDataErasers(
		console.NamedUserDataEraser{Name: "pos member locations", Eraser: posMemberLocationsModule},
		console.NamedUserDataEraser{Name: "pos users", Eraser: posUsersModule},
		console.NamedUserDataEraser{Name: "flow", Eraser: workspacesModule},
		console.NamedUserDataEraser{Name: "hr employees", Eraser: hrCoreModule},
		console.NamedUserDataEraser{Name: "hr staff", Eraser: hrStaffModule},
		console.NamedUserDataEraser{Name: "notifications", Eraser: notificationsModule},
		console.NamedUserDataEraser{Name: "caret", Eraser: memoryModule},
	)

	s1FormsExecutor, s1FormsErr := echo.NewFormMappingToolExecutor(platformConfig.GlobalConfig.FormMappingCheckpointPath)
	if s1FormsErr != nil {
		logger.Ctx(ctx).Warn("Caret document mapping checkpoint unavailable; using lexical fallback", logger.Error(s1FormsErr))
	}

	portalModule := portal.NewModule(dbclient.Pool())

	// Rennili follows menu and counter orders: the POS and the kitchen tell it
	// about every status change, a menu checkout opens the ticket its order page
	// follows, and the board moves orders through the POS.
	pagerModule := pager.NewModule(ctx, dbclient.Pool(), businessModule).
		WithOnEnabled(renniliLeadRecorder(businessModule, userModule, crmSalesModule)).
		WithOrders(pagerOrders{orders: posOrdersModule, menu: hubMenuModule})
	posKDSModule := kds.NewModule(ctx, dbclient.Pool()).WithOrderObserver(pagerModule.OrderChanged)
	posOrdersModule.
		WithOrderObserver(pagerModule.OrderChanged).
		WithPublicOrderPager(func(pagerCtx context.Context, businessID, orderID int64, fulfillmentMode string) string {
			token, err := pagerModule.OpenMenuOrderTicket(pagerCtx, businessID, orderID, fulfillmentMode)
			if err != nil {
				logger.Ctx(pagerCtx).Warn("menu order ticket not opened", logger.Any("order_id", orderID), logger.Error(err))
			}
			return token
		})

	return &apiModules{
		Accounts:              accountsModule,
		Activity:              activity.NewModule(ctx, dbclient.Pool()).WithUserNameReader(scopes.NewReader(dbclient.Pool()).BusinessUserName),
		Addons:                addonsModule,
		APIKeys:               apikeys.NewModule(ctx, dbclient.Pool()),
		Apps:                  apps.NewModule(ctx, dbclient.Pool()),
		Automations:           automations.NewModule(ctx, dbclient.Pool(), automationContacts),
		BankAccounts:          bankAccountsModule,
		Benefits:              benefits.NewModule(ctx, dbclient.Pool(), hrCoreModule),
		Billing:               billing.NewModule(ctx, dbclient.Pool()),
		Subscriptions:         subscriptionsModule,
		Bills:                 billsModule,
		BookingAppointments:   bookingAppointmentsModule,
		BookingCalendar:       bookingCalendarModule,
		BookingDashboard:      bookingDashboardModule,
		BookingReminders:      bookingRemindersModule,
		BookingResources:      bookingResourcesModule,
		BookingServices:       bookingServicesModule,
		BookingWaitlist:       bookingWaitlistModule,
		Brands:                brandsModule,
		Business:              businessModule,
		Currencies:            currenciesModule,
		Campaigns:             campaignsModule,
		Careers:               careers.NewModule(ctx, dbclient.Pool()).WithFileLinks(fileLinks).WithApplicationNotifier(careersadapters.NewApplicationNotifier(notificationsModule)),
		Categories:            categoriesModule,
		Console:               consoleModule,
		Config:                configModule,
		CRMSettings:           crmsettings.NewModule(ctx, dbclient.Pool()),
		CRMSales:              crmSalesModule,
		Customers:             customersModule,
		FeatureSupport:        featureSupportModule,
		Departments:           departments.NewModule(ctx, dbclient.Pool(), hrCoreModule),
		Documents:             documents.NewModule(ctx, dbclient.Pool()).WithFileLinks(fileLinks),
		CacheOps:              cacheops.NewModule(),
		AIQuota:               aiQuotaModule,
		Echo:                  echo.NewModule(ctx, memoryModule, aiQuotaModule, aiQueryModule, memoryModule, insightsModule, financeReportsModule, flowInsightsModule, bookingDashboardModule, posDaySummaryModule, kpisModule, workspacesModule, customersModule, campaignsModule, segmentsModule, loyaltyModule, reviewsModule, inventoryModule, productsModule, categoriesModule, brandsModule, suppliersModule, warehousesModule, purchaseOrdersModule, stockTransfersModule, expensesModule, posOrdersModule, posLocationsModule, posTerminalsModule, posUsersModule, posFloorsModule, posTablesModule, posModifiersModule, posSessionsModule, posCashMovementsModule, hubMenuModule, hrCoreModule, hrAttendanceModule, hrLeaveModule, hrOvertimeModule, hrPayrollModule, hrTimeModule, billsModule, quotesModule, bookingAppointmentsModule, bookingCalendarModule, bookingRemindersModule, bookingResourcesModule, bookingServicesModule, bookingWaitlistModule, bankAccountsModule, financeBankFeedsModule, financeReconciliationModule, journalModule, taxModule, invoicesModule, storeOrdersModule, storeProductsModule, storeCategoriesModule, supportTicketsModule, supportInboxModule, supportCustomersModule, supportCannedModule, supportKnowledgeModule, s1FormsExecutor, portalModule),
		EmailTest:             emailtest.NewModule(ctx, dbclient.Pool()),
		Expenses:              expensesModule,
		ERPSettings:           erpsettings.NewModule(ctx, dbclient.Pool()),
		Feedback:              feedback.NewModule(ctx, dbclient.Pool()),
		Portal:                portalModule,
		FinanceBankFeeds:      financeBankFeedsModule,
		FinanceReconciliation: financeReconciliationModule,
		FinanceReports:        financeReportsModule,
		FlowInsights:          flowInsightsModule,
		HRAttendance:          hrAttendanceModule,
		HRCore:                hrCoreModule,
		HRDashboard:           hr_dashboard.NewModule(ctx, dbclient.Pool()),
		HRDocuments:           hr_documents.NewModule(ctx, dbclient.Pool()),
		HubMenu:               hubMenuModule,
		HREquipment:           hr_equipment.NewModule(ctx, dbclient.Pool(), hrCoreModule),
		HRLeave:               hrLeaveModule,
		HROnboarding:          hr_onboarding.NewModule(ctx, dbclient.Pool()),
		HROvertime:            hrOvertimeModule,
		HRPayroll:             hrPayrollModule,
		HRPerformance:         hr_performance.NewModule(ctx, dbclient.Pool()),
		HRReports:             hrReportsModule,
		HRSetup:               hr_setup.NewModule(ctx, dbclient.Pool(), hrCoreModule).WithPayrollConfigProvider(hrPayrollModule),
		HRShifts:              hr_shifts.NewModule(ctx, dbclient.Pool(), hrCoreModule),
		HRTime:                hrTimeModule,
		Insights:              insightsModule,
		Integrations:          integrations.NewModule(ctx, dbclient.Pool()),
		Inventory:             inventoryModule,
		Invoices:              invoicesModule,
		Journal:               journalModule,
		KPIs:                  kpisModule,
		Loyalty:               loyaltyModule,
		Memory:                memoryModule,
		Notifications:         notificationsModule,
		OAuth:                 oauth.NewModule(ctx, dbclient.Pool(), platformConfig.GlobalConfig.AuthAppURL),
		OneOnOnes:             oneonones.NewModule(ctx, dbclient.Pool()),
		Pager:                 pagerModule,
		Payroll:               payroll.NewModule(ctx, dbclient.Pool(), hrCoreModule),
		PosAudit:              posAuditModule,
		PosCashMovements:      posCashMovementsModule,
		PosReasons:            reasons.NewModule(ctx, dbclient.Pool()),
		PosCombos:             combos.NewModule(ctx, dbclient.Pool()),
		PosDaySummary:         posDaySummaryModule,
		PosFloors:             posFloorsModule,
		PosGiftCards:          giftcards.NewModule(ctx, dbclient.Pool()),
		PosKDS:                posKDSModule,
		PosLocations:          posLocationsModule,
		PosLoyalty:            posloyalty.NewModule(ctx, dbclient.Pool()),
		PosManager:            manager.NewModule(ctx, dbclient.Pool()).WithPasswordVerifier(scopes.NewReader(dbclient.Pool()).VerifyAccountPassword),
		PosMemberLocations:    posMemberLocationsModule,
		PosModifiers:          posModifiersModule,
		PosOrders:             posOrdersModule,
		PosReceipts:           receipts.NewModule(ctx, dbclient.Pool()),
		PosSessions:           posSessionsModule,
		PosSettings:           settings.NewModule(ctx, dbclient.Pool()),
		PosStoreCredit:        posStoreCreditModule,
		PosTables:             posTablesModule,
		PosTerminals:          posTerminalsModule,
		PosUsers:              posUsersModule,
		PriceLists:            price_lists.NewModule(ctx, dbclient.Pool()),
		Products:              productsModule,
		PurchaseOrders:        purchaseOrdersModule,
		Recipes:               recipes.NewModule(ctx, dbclient.Pool()),
		Quotes:                quotesModule,
		RecurringInvoices:     recurringinvoices.NewModule(ctx, dbclient.Pool()),
		Reviews:               reviewsModule,
		Roles:                 roles.NewModule(ctx, dbclient.Pool()),
		Security:              security.NewModule(ctx, dbclient.Pool()),
		Segments:              segmentsModule,
		Staff:                 hrStaffModule,
		StockTakes:            stocktakes.NewModule(ctx, dbclient.Pool()),
		StockTransfers:        stockTransfersModule,
		StoreCategories:       storeCategoriesModule,
		StoreCheckout:         store_checkout.NewModule(ctx, dbclient.Pool()).WithSalesProductReader(productsModule.SalesProduct),
		Storefronts:           storefronts.NewModule(ctx, dbclient.Pool()),
		StoreOrders:           storeOrdersModule,
		StorePayments:         store_payments.NewModule(ctx, dbclient.Pool()),
		StoreProducts:         storeProductsModule,
		StoreShipping:         store_shipping.NewModule(ctx, dbclient.Pool()),
		StoreThemes:           store_themes.NewModule(ctx, dbclient.Pool()),
		SupportCanned:         supportCannedModule,
		SupportCustomers:      supportCustomersModule,
		SupportInbox:          supportInboxModule,
		SupportKnowledge:      supportKnowledgeModule,
		SupportSettings:       supportsettings.NewModule(ctx, dbclient.Pool()),
		SupportTickets:        supportTicketsModule,
		Suppliers:             suppliersModule,
		Tax:                   taxModule,
		Team:                  teamModule,
		Templates:             templates.NewModule(ctx, dbclient.Pool()),
		TimeOff:               timeOffModule,
		Timesheets:            timesheets.NewModule(ctx, dbclient.Pool()),
		Training:              training.NewModule(ctx, dbclient.Pool()),
		User:                  userModule,
		Variants:              variants.NewModule(ctx, dbclient.Pool()),
		Voxhire:               voxhire.NewModule(ctx, dbclient.Pool()),
		Warehouses:            warehousesModule,
		Webhooks:              webhooksModule,
		WebsiteLead: websitelead.NewModule(ctx, dbclient.Pool(), websitelead.Notify{
			LeadEmails:       platformConfig.GlobalConfig.LeadNotifyEmails,
			NewsletterEmails: platformConfig.GlobalConfig.NewsletterNotifyEmails,
			AudienceID:       platformConfig.GlobalConfig.ResendAudienceID,
		}),
		Workspaces: workspacesModule,
	}
}

// crmSalesReps lists the teammates a CRM lead can be assigned to: id and
// display name only. Any CRM viewer can read it, so a member with no name on
// file is not shown by email; the client labels them by id instead.
func crmSalesReps(reader *scopes.Reader) func(context.Context, int64) ([]crmsales.Rep, error) {
	return func(ctx context.Context, businessID int64) ([]crmsales.Rep, error) {
		users, err := reader.ActiveBusinessUsers(ctx, businessID)
		if err != nil {
			return nil, err
		}
		reps := make([]crmsales.Rep, 0, len(users))
		for _, user := range users {
			reps = append(reps, crmsales.Rep{ID: user.ID, Name: user.Name})
		}
		return reps, nil
	}
}

// crmCampaignSender is who a business's marketing email comes from: the email
// settings' sender name (else the business name), postal address and
// reply-to.
func crmCampaignSender(settings *config.Module, businesses *business.Module) func(context.Context, int64) (customers.CampaignSender, error) {
	return func(ctx context.Context, businessID int64) (customers.CampaignSender, error) {
		sender, err := settings.CampaignSender(ctx, businessID)
		if err != nil {
			return customers.CampaignSender{}, err
		}
		if sender.Name == "" {
			if sender.Name, err = businesses.GetBusinessName(ctx, businessID); err != nil {
				return customers.CampaignSender{}, err
			}
		}
		return customers.CampaignSender(sender), nil
	}
}

// crmUnsubscribeKey derives the key that signs unsubscribe links from the
// JWT secret, so links need no new secret yet cannot be used as tokens.
func crmUnsubscribeKey(jwtSecret string) []byte {
	key := sha256.Sum256([]byte("crm-unsubscribe:" + jwtSecret))
	return key[:]
}

// posOperatorSigner signs the PIN employee token. With no secret it returns
// nil: verify-pin then issues no token and Register entries name the device.
func posOperatorSigner(jwtSecret string) *posoperator.Signer {
	signer, err := posoperator.NewSigner(jwtSecret)
	if err != nil {
		return nil
	}
	return signer
}

// publicLocationSlug builds a URL-safe slug for POS locations surfaced on /<slug>/menu.
func publicLocationSlug(name string, id int64) string {
	var b strings.Builder
	prevDash := false
	for _, r := range strings.ToLower(strings.TrimSpace(name)) {
		if (r >= 'a' && r <= 'z') || (r >= '0' && r <= '9') {
			b.WriteRune(r)
			prevDash = false
		} else if !prevDash && b.Len() > 0 {
			b.WriteByte('-')
			prevDash = true
		}
	}
	slug := strings.Trim(b.String(), "-")
	if slug == "" {
		return fmt.Sprintf("branch-%d", id)
	}
	return slug
}

// renniliLeadRecorder captures venues that activate the free Rennili pager as
// CRM leads in the Voxire CRM workspace (resolved via VOXIRE_CRM_BUSINESS_ID or
// slug VOXIRE_CRM_BUSINESS_SLUG, defaulting to "voxire").
func renniliLeadRecorder(businesses *business.Module, users *user.Module, crmSales *crmsales.Module) func(context.Context, int64) {
	return func(ctx context.Context, businessID int64) {
		targetBusinessID := resolveVoxireCRMBusinessID(ctx, businesses)
		if targetBusinessID <= 0 || targetBusinessID == businessID {
			return
		}
		targetOwnerID, err := businesses.GetBusinessOwnerID(ctx, targetBusinessID)
		if err != nil || targetOwnerID <= 0 {
			logger.Ctx(ctx).Warn("rennili crm lead skipped: voxire workspace owner missing", logger.Error(err))
			return
		}

		name, slug, email, phone, ownerID, err := businesses.BusinessLeadContact(ctx, businessID)
		if err != nil {
			logger.Ctx(ctx).Warn("rennili crm lead skipped: could not read venue profile", logger.Any("business_id", businessID), logger.Error(err))
			return
		}
		var firstName, lastName string
		if ownerID > 0 {
			if profile, profileErr := users.GetUserProfile(ctx, ownerID); profileErr == nil {
				firstName, lastName = splitLeadName(profile.Name)
				if email == "" {
					email = profile.Email
				}
			}
		}
		website := ""
		if slug != "" {
			website = "https://rennili.rtylr.com/" + slug
		}
		notes := fmt.Sprintf("Signed up for free Rennili pager (business #%d)", businessID)
		if _, err := crmSales.CaptureLeadIfNew(ctx, targetBusinessID, targetOwnerID, crmsales.ExternalLead{
			FirstName:   firstName,
			LastName:    lastName,
			Email:       email,
			Phone:       phone,
			CompanyName: name,
			Website:     website,
			Source:      "rennili",
			Notes:       notes,
		}); err != nil {
			logger.Ctx(ctx).Warn("rennili crm lead capture failed", logger.Any("business_id", businessID), logger.Error(err))
		}
	}
}

func resolveVoxireCRMBusinessID(ctx context.Context, businesses *business.Module) int64 {
	if raw := strings.TrimSpace(os.Getenv("VOXIRE_CRM_BUSINESS_ID")); raw != "" {
		if id, err := strconv.ParseInt(raw, 10, 64); err == nil && id > 0 {
			return id
		}
	}
	slug := strings.TrimSpace(os.Getenv("VOXIRE_CRM_BUSINESS_SLUG"))
	if slug == "" {
		slug = "voxire"
	}
	id, _, _, err := businesses.PublicBusinessBySlug(ctx, slug)
	if err != nil {
		return 0
	}
	return id
}

func isReservedPlatformSubdomain(sub string) bool {
	switch strings.ToLower(strings.TrimSpace(sub)) {
	case "", "www", "portal", "pos", "sso", "auth", "api", "app", "admin",
		"docs", "status", "rennili", "recruit", "cdn", "mail", "static", "assets":
		return true
	default:
		// Allow only RFC-1123 lowercase DNS labels to prevent header injection.
		for i, r := range sub {
			isAlphaNum := (r >= 'a' && r <= 'z') || (r >= '0' && r <= '9')
			if isAlphaNum {
				continue
			}
			if r == '-' && i > 0 && i < len(sub)-1 {
				continue
			}
			return true
		}
		return len(sub) > 63
	}
}

func splitLeadName(full string) (first, last string) {
	parts := strings.Fields(strings.TrimSpace(full))
	switch len(parts) {
	case 0:
		return "", ""
	case 1:
		return parts[0], ""
	default:
		return parts[0], strings.Join(parts[1:], " ")
	}
}

// notificationActorNames names who did what in the hub list from the member
// directory, falling back to the email address the way Flow names people. It
// lives here because notifications and organization already depend the other
// way round.
// notificationPeople offers the workspace's active people by name when someone
// chooses important people.
func notificationPeople(reader *scopes.Reader) notifications.PeopleDirectory {
	return func(ctx context.Context, businessID int64) ([]notifications.Person, error) {
		users, err := reader.ActiveBusinessUsers(ctx, businessID)
		if err != nil {
			return nil, err
		}
		people := make([]notifications.Person, 0, len(users))
		for _, u := range users {
			name := u.Name
			if name == "" {
				name = u.Email
			}
			people = append(people, notifications.Person{ID: u.ID, Name: name})
		}
		return people, nil
	}
}

func notificationActorNames(reader *scopes.Reader) notifications.ActorNames {
	return func(ctx context.Context, businessID int64, userIDs []int64) (map[int64]string, error) {
		users, err := reader.BusinessUsers(ctx, businessID, userIDs)
		if err != nil {
			return nil, err
		}
		names := make(map[int64]string, len(users))
		for _, u := range users {
			if u.Name != "" {
				names[u.ID] = u.Name
			} else if u.Email != "" {
				names[u.ID] = u.Email
			}
		}
		return names, nil
	}
}

// pagerOrders is the POS and the menu's prep times as the pager reads them.
type pagerOrders struct {
	orders *orders.Module
	menu   *hubmenu.Module
}

func (p pagerOrders) Order(ctx context.Context, businessID, orderID int64) (pager.Order, error) {
	order, err := p.orders.OrderSnapshot(ctx, businessID, orderID)
	if errors.Is(err, poscontract.ErrOrderNotFound) {
		return pager.Order{}, pager.ErrOrderNotFound
	}
	if err != nil {
		return pager.Order{}, err
	}
	return pager.Order(order), nil
}

func (p pagerOrders) SetOrderStatus(ctx context.Context, businessID, orderID int64, status string) error {
	err := p.orders.SetOrderStatus(ctx, businessID, orderID, status)
	switch {
	case errors.Is(err, poscontract.ErrOrderNotFound):
		return pager.ErrOrderNotFound
	case errors.Is(err, poscontract.ErrOrderStatusRejected):
		return pager.ErrOrderStatusRejected
	}
	return err
}

func (p pagerOrders) PrepMinutes(ctx context.Context, businessID, locationID int64, menuItemIDs []int64) (map[int64]int, error) {
	return p.menu.PrepMinutes(ctx, businessID, locationID, menuItemIDs)
}
