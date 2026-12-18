package api

import (
	"context"
	"testing"

	moduleinfra "github.com/voxire/onion/internal/modules/finance/finance_reports/internal/infrastructure"

	"github.com/voxire/onion/internal/modules/finance/finance_reports/internal/application"
	"github.com/voxire/onion/internal/modules/organization/business"
	"github.com/voxire/onion/internal/platform/authorization"
	"github.com/voxire/onion/internal/testutil"
)

func TestDirectAuthorizationMatrix(t *testing.T) {
	cases := []testutil.DirectAuthorizationCase{
		{Name: "finance reports view", App: authorization.AppFinance, Permission: "finance:reports:view", Call: func(ctx context.Context) (any, error) {
			response, err := NewStatementAPI(application.NewService(ctx, reportsRepository(ctx))).GetBalanceSheet(ctx, nil)
			return response, err
		}},
		{Name: "finance reports export", App: authorization.AppFinance, Permission: "finance:reports:export", Call: func(ctx context.Context) (any, error) {
			response, err := NewStatementAPI(application.NewService(ctx, reportsRepository(ctx))).ExportCashFlow(ctx, nil)
			return response, err
		}},
	}
	testutil.RunDirectAuthorizationCases(t, cases)
}

// reportsRepository wires the reporting currency the way main_modules.go does;
// statements cannot be generated without it.
func reportsRepository(ctx context.Context) *moduleinfra.Repository {
	db := testutil.DirectAuthorizationDB(ctx)
	return moduleinfra.NewRepository(db).WithReportingCurrency(business.NewModule(ctx, db).ReportingCurrency)
}
