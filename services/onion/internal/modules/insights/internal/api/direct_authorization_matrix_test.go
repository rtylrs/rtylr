package api

import (
	"context"
	"testing"

	"github.com/voxire/onion/internal/modules/insights/internal/application"
	"github.com/voxire/onion/internal/platform/authorization"
	"github.com/voxire/onion/internal/testutil"
	insightscustomer "github.com/voxire/voxie/gen/go/insights/customer/v1"
	insightsdashboard "github.com/voxire/voxie/gen/go/insights/dashboard/v1"
	insightsfinancial "github.com/voxire/voxie/gen/go/insights/financial/v1"
	insightsregister "github.com/voxire/voxie/gen/go/insights/register/v1"
	insightsreport "github.com/voxire/voxie/gen/go/insights/report/v1"
	insightssetting "github.com/voxire/voxie/gen/go/insights/setting/v1"
)

func TestDirectAuthorizationMatrix(t *testing.T) {
	testutil.RunDirectAuthorizationCases(t, []testutil.DirectAuthorizationCase{
		{Name: "insights dashboard view", App: authorization.AppInsights, Permission: "insights:dashboard:view", Call: func(ctx context.Context) (any, error) {
			response, err := NewDashboardAPI(application.NewService(testRepository(testutil.DirectAuthorizationDB(ctx)), testDashboardReaders(testutil.DirectAuthorizationDB(ctx))), nil).GetDashboardSummary(ctx, nil)
			return response, err
		}},
		{Name: "insights dashboard sales", App: authorization.AppInsights, Permission: "insights:dashboard:view", Call: func(ctx context.Context) (any, error) {
			response, err := NewDashboardAPI(application.NewService(testRepository(testutil.DirectAuthorizationDB(ctx)), testDashboardReaders(testutil.DirectAuthorizationDB(ctx))), nil).GetSalesSummary(ctx, &insightsdashboard.GetSalesSummaryRequest{})
			return response, err
		}},
		{Name: "insights dashboard hours", App: authorization.AppInsights, Permission: "insights:dashboard:view", Call: func(ctx context.Context) (any, error) {
			response, err := NewDashboardAPI(application.NewService(testRepository(testutil.DirectAuthorizationDB(ctx)), testDashboardReaders(testutil.DirectAuthorizationDB(ctx))), nil).GetHoursSummary(ctx, &insightsdashboard.GetHoursSummaryRequest{})
			return response, err
		}},
		{Name: "insights dashboard projects", App: authorization.AppInsights, Permission: "insights:dashboard:view", Call: func(ctx context.Context) (any, error) {
			response, err := NewDashboardAPI(application.NewService(testRepository(testutil.DirectAuthorizationDB(ctx)), testDashboardReaders(testutil.DirectAuthorizationDB(ctx))), nil).ListProjects(ctx, &insightsdashboard.ListProjectsRequest{})
			return response, err
		}},
		// Project 7301 is the public Work project in 70_direct_authorization.sql.
		{Name: "insights dashboard project", App: authorization.AppInsights, Permission: "insights:dashboard:view", Call: func(ctx context.Context) (any, error) {
			response, err := NewDashboardAPI(application.NewService(testRepository(testutil.DirectAuthorizationDB(ctx)), testDashboardReaders(testutil.DirectAuthorizationDB(ctx))), nil).GetProjectDashboard(ctx, &insightsdashboard.GetProjectDashboardRequest{ProjectId: 7301})
			return response, err
		}},
		{Name: "insights financial view", App: authorization.AppInsights, Permission: "insights:financial:view", Call: func(ctx context.Context) (any, error) {
			response, err := NewFinancialAPI(application.NewService(testRepository(testutil.DirectAuthorizationDB(ctx)), testDashboardReaders(testutil.DirectAuthorizationDB(ctx)))).GetCashFlowAnalytics(ctx, nil)
			return response, err
		}},
		{Name: "insights customers view", App: authorization.AppInsights, Permission: "insights:customers:view", Call: func(ctx context.Context) (any, error) {
			response, err := NewCustomerAPI(application.NewService(testRepository(testutil.DirectAuthorizationDB(ctx)), testDashboardReaders(testutil.DirectAuthorizationDB(ctx)))).GetCustomerAnalytics(ctx, nil)
			return response, err
		}},
		{Name: "insights reports create", App: authorization.AppInsights, Permission: "insights:reports:create", Call: func(ctx context.Context) (any, error) {
			response, err := NewReportAPI(application.NewService(testRepository(testutil.DirectAuthorizationDB(ctx)), testDashboardReaders(testutil.DirectAuthorizationDB(ctx)))).CreateReportTemplate(ctx, &insightsreport.CreateReportTemplateRequest{Name: "Direct Authorization Report", Description: "Direct authorization report", Type: "revenue", Format: "json"})
			return response, err
		}},
		{Name: "insights reports share", App: authorization.AppInsights, Permission: "insights:reports:share", Call: func(ctx context.Context) (any, error) {
			response, err := NewReportAPI(application.NewService(testRepository(testutil.DirectAuthorizationDB(ctx)), testDashboardReaders(testutil.DirectAuthorizationDB(ctx)))).UpdateScheduledReport(ctx, &insightsreport.UpdateScheduledReportRequest{Id: 7206, TemplateSlug: "revenue-monthly", Frequency: "weekly", Channel: "email", RecipientEmail: "owner@test.local", IsActive: true})
			return response, err
		}},
		{Name: "insights reports export", App: authorization.AppInsights, Permission: "insights:reports:export", Call: func(ctx context.Context) (any, error) {
			response, err := NewReportAPI(application.NewService(testRepository(testutil.DirectAuthorizationDB(ctx)), testDashboardReaders(testutil.DirectAuthorizationDB(ctx)))).ExportRevenueReport(ctx, nil)
			return response, err
		}},
		{Name: "insights dashboard settings boundary", App: authorization.AppInsights, Permission: "insights:dashboard:view", Call: func(ctx context.Context) (any, error) {
			response, err := NewSettingAPI(application.NewService(testRepository(testutil.DirectAuthorizationDB(ctx)), testDashboardReaders(testutil.DirectAuthorizationDB(ctx)))).GetInsightsSettings(ctx, nil)
			return response, err
		}},
		{Name: "insights settings edit", App: authorization.AppInsights, Permission: "insights:settings:edit", Call: func(ctx context.Context) (any, error) {
			response, err := NewSettingAPI(application.NewService(testRepository(testutil.DirectAuthorizationDB(ctx)), testDashboardReaders(testutil.DirectAuthorizationDB(ctx)))).UpdateInsightsSettings(ctx, &insightssetting.UpdateInsightsSettingsRequest{Settings: &insightssetting.InsightsSettings{Currency: "EUR", DefaultPeriod: "month", ComparePrevious: true}})
			return response, err
		}},
		{Name: "insights financial endpoint boundary", App: authorization.AppInsights, Permission: "insights:financial:view", Call: func(ctx context.Context) (any, error) {
			response, err := NewFinancialAPI(application.NewService(testRepository(testutil.DirectAuthorizationDB(ctx)), testDashboardReaders(testutil.DirectAuthorizationDB(ctx)))).GetExpenseAnalytics(ctx, &insightsfinancial.GetExpenseAnalyticsRequest{})
			return response, err
		}},
		{Name: "insights register locations", App: authorization.AppInsights, Permission: "insights:financial:view", Call: func(ctx context.Context) (any, error) {
			response, err := NewRegisterAPI(application.NewService(testRepository(testutil.DirectAuthorizationDB(ctx)), testDashboardReaders(testutil.DirectAuthorizationDB(ctx)))).ListRegisterLocations(ctx, &insightsregister.ListRegisterLocationsRequest{})
			return response, err
		}},
		{Name: "insights register cash out", App: authorization.AppInsights, Permission: "insights:financial:view", Call: func(ctx context.Context) (any, error) {
			response, err := NewRegisterAPI(application.NewService(testRepository(testutil.DirectAuthorizationDB(ctx)), testDashboardReaders(testutil.DirectAuthorizationDB(ctx)))).GetCashOutReport(ctx, &insightsregister.GetCashOutReportRequest{})
			return response, err
		}},
		{Name: "insights register drawer differences", App: authorization.AppInsights, Permission: "insights:financial:view", Call: func(ctx context.Context) (any, error) {
			response, err := NewRegisterAPI(application.NewService(testRepository(testutil.DirectAuthorizationDB(ctx)), testDashboardReaders(testutil.DirectAuthorizationDB(ctx)))).GetDrawerDifferencesReport(ctx, &insightsregister.GetDrawerDifferencesReportRequest{})
			return response, err
		}},
		{Name: "insights register waste cost", App: authorization.AppInsights, Permission: "insights:financial:view", Call: func(ctx context.Context) (any, error) {
			response, err := NewRegisterAPI(application.NewService(testRepository(testutil.DirectAuthorizationDB(ctx)), testDashboardReaders(testutil.DirectAuthorizationDB(ctx)))).GetWasteCostReport(ctx, &insightsregister.GetWasteCostReportRequest{})
			return response, err
		}},
		{Name: "insights customers endpoint boundary", App: authorization.AppInsights, Permission: "insights:customers:view", Call: func(ctx context.Context) (any, error) {
			response, err := NewCustomerAPI(application.NewService(testRepository(testutil.DirectAuthorizationDB(ctx)), testDashboardReaders(testutil.DirectAuthorizationDB(ctx)))).GetChurnAnalysis(ctx, &insightscustomer.GetChurnAnalysisRequest{})
			return response, err
		}},
		{Name: "insights report list boundary", App: authorization.AppInsights, Permission: "insights:reports:create", Call: func(ctx context.Context) (any, error) {
			response, err := NewReportAPI(application.NewService(testRepository(testutil.DirectAuthorizationDB(ctx)), testDashboardReaders(testutil.DirectAuthorizationDB(ctx)))).ListReportTemplates(ctx, &insightsreport.ListReportTemplatesRequest{})
			return response, err
		}},
		{Name: "insights dashboard endpoint boundary", App: authorization.AppInsights, Permission: "insights:dashboard:view", Call: func(ctx context.Context) (any, error) {
			response, err := NewDashboardAPI(application.NewService(testRepository(testutil.DirectAuthorizationDB(ctx)), testDashboardReaders(testutil.DirectAuthorizationDB(ctx))), nil).GetDashboardSummary(ctx, &insightsdashboard.GetDashboardSummaryRequest{})
			return response, err
		}},
	})
}
