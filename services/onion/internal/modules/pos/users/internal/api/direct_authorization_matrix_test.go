package api

import (
	"context"
	"testing"

	"github.com/voxire/onion/internal/modules/pos/users/internal/application"
	"github.com/voxire/onion/internal/modules/pos/users/internal/infrastructure"
	"github.com/voxire/onion/internal/platform/authorization"
	"github.com/voxire/onion/internal/testutil"
	posuserv1 "github.com/voxire/voxie/gen/go/pos/user/v1"
)

func TestDirectAuthorizationMatrix(t *testing.T) {
	testutil.RunDirectAuthorizationCases(t, []testutil.DirectAuthorizationCase{
		{Name: "pos employees manage", App: authorization.AppPOS, Permission: "pos:employees:manage", Call: func(ctx context.Context) (any, error) {
			db := testutil.DirectAuthorizationDB(ctx)
			response, err := NewUserAPI(application.NewService(infrastructure.NewRepository(db), infrastructure.NewPINAttemptStore(db))).ListPOSUsers(ctx, nil)
			return response, err
		}},
		{Name: "pos register lists staff", App: authorization.AppPOS, Permission: "pos:register:use", Call: func(ctx context.Context) (any, error) {
			db := testutil.DirectAuthorizationDB(ctx)
			return NewUserAPI(application.NewService(infrastructure.NewRepository(db), infrastructure.NewPINAttemptStore(db))).ListRegisterStaff(ctx, &posuserv1.ListRegisterStaffRequest{LocationId: 3001})
		}},
	})
}
