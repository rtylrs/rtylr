package api

import (
	"context"
	"testing"

	"github.com/voxire/onion/internal/platform/authorization"
	"github.com/voxire/onion/internal/testutil"
	financereconciliationv1 "github.com/voxire/voxie/gen/go/finance/reconciliation/v1"
)

func TestDirectAuthorizationMatrix(t *testing.T) {
	testutil.RunDirectAuthorizationCases(t, []testutil.DirectAuthorizationCase{
		{Name: "finance reconciliation view", App: authorization.AppFinance, Permission: "finance:reconciliation:view", Call: func(ctx context.Context) (any, error) {
			response, err := NewReconciliationAPI(newReconciliationTestService(testutil.DirectAuthorizationDB(ctx))).GetOverview(ctx, nil)
			return response, err
		}},
		{Name: "finance reconciliation match", App: authorization.AppFinance, Permission: "finance:reconciliation:manage", Call: func(ctx context.Context) (any, error) {
			response, err := NewReconciliationAPI(newReconciliationTestService(testutil.DirectAuthorizationDB(ctx))).Match(ctx, &financereconciliationv1.MatchRequest{
				BankFeedId: testutil.Int64Ptr(7501), TargetType: "invoice", TargetId: testutil.Int64Ptr(7401),
			})
			return response, err
		}},
	})
}
