package api

import (
	"context"
	"testing"

	"github.com/voxire/onion/internal/modules/finance/bills/internal/application"
	"github.com/voxire/onion/internal/modules/finance/bills/internal/infrastructure"
	"github.com/voxire/onion/internal/platform/authorization"
	"github.com/voxire/onion/internal/testutil"
	posbillv1 "github.com/voxire/voxie/gen/go/pos/bill/v1"
)

func TestDirectAuthorizationMatrix(t *testing.T) {
	cases := []testutil.DirectAuthorizationCase{
		{Name: "pos register lists open bills", App: authorization.AppPOS, Permission: "pos:register:use", Call: func(ctx context.Context) (any, error) {
			api := &POSBillAPI{Service: application.NewRegisterService(infrastructure.NewRepository(testutil.DirectAuthorizationDB(ctx)))}
			return api.ListRegisterOpenBills(ctx, &posbillv1.ListRegisterOpenBillsRequest{LocationId: 3001, SupplierId: 5101})
		}},
	}
	testutil.RunDirectAuthorizationCases(t, cases)
}
