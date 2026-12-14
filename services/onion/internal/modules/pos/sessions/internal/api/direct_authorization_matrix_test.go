package api

import (
	"context"
	"testing"

	"github.com/voxire/onion/internal/modules/pos/sessions/internal/application"
	"github.com/voxire/onion/internal/modules/pos/sessions/internal/infrastructure"
	"github.com/voxire/onion/internal/platform/authorization"
	"github.com/voxire/onion/internal/testutil"
	possessionv1 "github.com/voxire/voxie/gen/go/pos/session/v1"
)

func TestDirectAuthorizationMatrix(t *testing.T) {
	testutil.RunDirectAuthorizationCases(t, []testutil.DirectAuthorizationCase{
		// Session 7210 is the probe user's open session at location 3001 in
		// 70_direct_authorization.sql. Allowed calls run in this order, so the
		// reads see it open, close then closes it, and open starts a new one.
		{Name: "pos sessions list", App: authorization.AppPOS, Permission: "pos:orders:view", Call: func(ctx context.Context) (any, error) {
			return sessionAPI(ctx).ListSessions(ctx, &possessionv1.ListSessionsRequest{})
		}},
		{Name: "pos session current", App: authorization.AppPOS, Permission: "pos:orders:view", Call: func(ctx context.Context) (any, error) {
			return sessionAPI(ctx).GetCurrentSession(ctx, &possessionv1.GetCurrentSessionRequest{})
		}},
		{Name: "pos session get", App: authorization.AppPOS, Permission: "pos:orders:view", Call: func(ctx context.Context) (any, error) {
			return sessionAPI(ctx).GetSession(ctx, &possessionv1.GetSessionRequest{Id: 7210})
		}},
		{Name: "pos session cash", App: authorization.AppPOS, Permission: "pos:orders:create", Call: func(ctx context.Context) (any, error) {
			return sessionAPI(ctx).GetSessionCash(ctx, &possessionv1.GetSessionCashRequest{Id: 7210})
		}},
		{Name: "pos session close", App: authorization.AppPOS, Permission: "pos:orders:create", Call: func(ctx context.Context) (any, error) {
			return sessionAPI(ctx).CloseSession(ctx, &possessionv1.CloseSessionRequest{Id: 7210, ClosingFloat: testutil.Float64Ptr(100)})
		}},
		{Name: "pos session open", App: authorization.AppPOS, Permission: "pos:orders:create", Call: func(ctx context.Context) (any, error) {
			return sessionAPI(ctx).OpenSession(ctx, &possessionv1.OpenSessionRequest{LocationId: testutil.Int64Ptr(3001), OpeningFloat: testutil.Float64Ptr(50)})
		}},
	})
}

func sessionAPI(ctx context.Context) *SessionAPI {
	return NewSessionAPI(application.NewService(ctx, infrastructure.NewRepository(testutil.DirectAuthorizationDB(ctx), usdBase)).WithHistory(&memoryHistory{}))
}
