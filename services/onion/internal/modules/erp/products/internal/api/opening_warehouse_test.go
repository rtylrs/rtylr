package api

import (
	"context"
	"errors"
	"fmt"
	"net/http"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/erp/products/internal/application"
	"github.com/voxire/onion/internal/modules/erp/products/internal/infrastructure"
	authPkg "github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/authorization"
	"github.com/voxire/onion/internal/platform/onekiterrors"
	"github.com/voxire/onion/internal/testutil"
	erpproductv1 "github.com/voxire/voxie/gen/go/erp/product/v1"
)

func productCreatorContext() context.Context {
	return authPkg.WithAuthUser(context.Background(), &authPkg.AuthUser{
		UserID: testutil.BusinessID, BusinessID: testutil.BusinessID,
		EffectiveAccess: &authorization.EffectiveAccess{
			BusinessID: testutil.BusinessID, IsOwner: true, AuthorizationVersion: 1,
			Apps: []authorization.EffectiveAppAccess{{
				AppID: authorization.AppERP, Licensed: true, HasAccess: true,
				Permissions: []string{"erp:products:create"},
			}},
		},
	})
}

// createWithOpeningStock creates a product with 3 opening units through the
// real handler, naming warehouseID when it is not nil.
func createWithOpeningStock(t *testing.T, warehouseID *int64) (int64, error) {
	t.Helper()
	db := testutil.OpenDB(t)
	repo := infrastructure.NewRepository(db)
	res, err := NewProductAPI(application.NewService(repo)).CreateProduct(productCreatorContext(), &erpproductv1.CreateProductRequest{
		Name: "API opening warehouse", Sku: fmt.Sprintf("API-OPEN-WH-%d", time.Now().UnixNano()),
		StockQuantity: 3, IsActive: true, TrackInventory: true, OpeningWarehouseId: warehouseID,
	})
	if err != nil {
		return 0, err
	}
	id := res.GetProductId()
	t.Cleanup(func() { _ = repo.DeleteProduct(context.Background(), testutil.BusinessID, id) })
	return id, nil
}

// The warehouse picked on the create form reaches the opening stock write.
func TestCreateProduct_OpeningStockGoesToTheRequestedWarehouse(t *testing.T) {
	db := testutil.OpenDB(t)
	const main, secondary int64 = 1, 2
	testutil.SetDefaultWarehouse(t, db, testutil.BusinessID, secondary)

	id, err := createWithOpeningStock(t, testutil.Int64Ptr(main))
	if err != nil {
		t.Fatalf("CreateProduct: %v", err)
	}
	if got := testutil.OnHandAt(t, db, testutil.BusinessID, id, main); got != 3 {
		t.Errorf("on hand at the requested warehouse = %v, want 3", got)
	}
}

// A warehouse id the business does not own answers 404, as an unknown one.
func TestCreateProduct_UnknownOpeningWarehouseIsNotFound(t *testing.T) {
	_, err := createWithOpeningStock(t, testutil.Int64Ptr(999999999))
	var oneKitErr *onekiterrors.Error
	if !errors.As(err, &oneKitErr) || int(oneKitErr.GetStatusCode()) != http.StatusNotFound {
		t.Fatalf("error = %v, want a 404", err)
	}
}
