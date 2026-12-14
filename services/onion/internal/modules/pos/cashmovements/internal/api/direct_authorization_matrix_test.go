package api

import (
	"context"
	"testing"

	moduleinfra "github.com/voxire/onion/internal/modules/pos/cashmovements/internal/infrastructure"

	"github.com/voxire/onion/internal/modules/pos/cashmovements/internal/application"
	"github.com/voxire/onion/internal/platform/authorization"
	"github.com/voxire/onion/internal/testutil"
	poscashv1 "github.com/voxire/voxie/gen/go/pos/cash/v1"
)

func TestDirectAuthorizationMatrix(t *testing.T) {
	cases := []testutil.DirectAuthorizationCase{
		{Name: "pos cash view", App: authorization.AppPOS, Permission: "pos:cash:view", Call: func(ctx context.Context) (any, error) {
			response, err := NewCashAPI(application.NewService(ctx, moduleinfra.NewRepository(testutil.DirectAuthorizationDB(ctx)), usdBase)).ListCashMovements(ctx, nil)
			return response, err
		}},
		{Name: "pos cash drop", App: authorization.AppPOS, Permission: "pos:cash:drop", Call: func(ctx context.Context) (any, error) {
			response, err := NewCashAPI(application.NewService(ctx, moduleinfra.NewRepository(testutil.DirectAuthorizationDB(ctx)), usdBase)).CashDrop(ctx, &poscashv1.CashDropRequest{BranchId: testutil.Int64Ptr(3001), TerminalId: testutil.Int64Ptr(1), SessionId: testutil.Int64Ptr(7210), Amount: testutil.Float64Ptr(1), Reason: "authorization probe"})
			return response, err
		}},
		{Name: "pos cash pickup", App: authorization.AppPOS, Permission: "pos:cash:pickup", Call: func(ctx context.Context) (any, error) {
			response, err := NewCashAPI(application.NewService(ctx, moduleinfra.NewRepository(testutil.DirectAuthorizationDB(ctx)), usdBase)).CashPickup(ctx, &poscashv1.CashPickupRequest{BranchId: testutil.Int64Ptr(3001), TerminalId: testutil.Int64Ptr(1), SessionId: testutil.Int64Ptr(7210), Amount: testutil.Float64Ptr(1), Reason: "authorization probe"})
			return response, err
		}},
		{Name: "pos cash approve", App: authorization.AppPOS, Permission: "pos:cash:approve", Call: func(ctx context.Context) (any, error) {
			response, err := NewCashAPI(application.NewService(ctx, moduleinfra.NewRepository(testutil.DirectAuthorizationDB(ctx)), usdBase)).CashAdjust(ctx, &poscashv1.CashAdjustRequest{BranchId: testutil.Int64Ptr(3001), TerminalId: testutil.Int64Ptr(1), SessionId: testutil.Int64Ptr(7210), Amount: testutil.Float64Ptr(1), Reason: "authorization probe"})
			return response, err
		}},
		{Name: "pos register use", App: authorization.AppPOS, Permission: "pos:register:use", Call: func(ctx context.Context) (any, error) {
			registerAPI := NewCashAPI(application.NewService(ctx, moduleinfra.NewRepository(testutil.DirectAuthorizationDB(ctx)), usdBase))
			registerAPI.History = &memoryHistory{}
			response, err := registerAPI.CreateRegisterEntry(ctx, &poscashv1.CreateRegisterEntryRequest{ClientEntryId: ptrString("authorization-probe"), Type: ptrString("cash_in"), BranchId: testutil.Int64Ptr(3001), SessionId: testutil.Int64Ptr(7210), Amount: testutil.Float64Ptr(1)})
			return response, err
		}},
	}
	testutil.RunDirectAuthorizationCases(t, cases)
}
