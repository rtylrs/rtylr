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
		// Session 7210 is the probe user's open session in 70_direct_authorization.sql.
		{Name: "pos session cash", App: authorization.AppPOS, Permission: "pos:orders:create", Call: func(ctx context.Context) (any, error) {
			return NewSessionAPI(application.NewService(ctx, infrastructure.NewRepository(testutil.DirectAuthorizationDB(ctx)))).
				GetSessionCash(ctx, &possessionv1.GetSessionCashRequest{Id: 7210})
		}},
	})
}
