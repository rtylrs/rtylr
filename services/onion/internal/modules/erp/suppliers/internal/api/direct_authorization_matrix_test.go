package api

import (
	"context"
	"testing"

	"github.com/voxire/onion/internal/modules/erp/suppliers/internal/application"
	"github.com/voxire/onion/internal/modules/erp/suppliers/internal/infrastructure"
	"github.com/voxire/onion/internal/platform/authorization"
	"github.com/voxire/onion/internal/testutil"
	possupplierv1 "github.com/voxire/voxie/gen/go/pos/supplier/v1"
)

// TestDirectAuthorizationMatrix covers the POS Register's supplier routes:
// they need Use the Register at the till's location, not an ERP permission.
func TestDirectAuthorizationMatrix(t *testing.T) {
	newAPI := func(ctx context.Context) *POSSupplierAPI {
		return &POSSupplierAPI{Service: application.NewService(ctx, infrastructure.NewRepository(testutil.DirectAuthorizationDB(ctx)))}
	}
	testutil.RunDirectAuthorizationCases(t, []testutil.DirectAuthorizationCase{
		{Name: "pos register lists suppliers", App: authorization.AppPOS, Permission: "pos:register:use", Call: func(ctx context.Context) (any, error) {
			return newAPI(ctx).ListRegisterSuppliers(ctx, &possupplierv1.ListRegisterSuppliersRequest{LocationId: 3001})
		}},
		{Name: "pos register adds a supplier", App: authorization.AppPOS, Permission: "pos:register:use", Call: func(ctx context.Context) (any, error) {
			return newAPI(ctx).CreateRegisterSupplier(ctx, &possupplierv1.CreateRegisterSupplierRequest{LocationId: 3001, Name: "Authorization Probe Supplier"})
		}},
	})
}
