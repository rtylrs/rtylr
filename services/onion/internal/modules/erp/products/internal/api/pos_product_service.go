package api

import (
	"context"
	"net/http"

	"github.com/voxire/onion/internal/modules/erp/products/internal/application"
	"github.com/voxire/onion/internal/platform/logger"
	"github.com/voxire/onion/internal/platform/onekiterrors"
	"github.com/voxire/onion/internal/platform/posoperator"
	posproductv1 "github.com/voxire/voxie/gen/go/pos/product/v1"
)

// POSProductAPI serves products to the POS Register under Use the Register,
// so a cashier with only the POS can pick one for a purchase, waste or staff
// meal. It returns no prices or stock.
type POSProductAPI struct {
	Service *application.Service
	Gate    *posoperator.Gate
}

func (a *POSProductAPI) ListRegisterProducts(ctx context.Context, req *posproductv1.ListRegisterProductsRequest) (*posproductv1.ListRegisterProductsResponse, error) {
	businessID, _, err := a.Gate.AuthorizeRead(ctx, req.GetLocationId())
	if err != nil {
		return nil, err
	}
	picks, hasMore, err := a.Service.ListForRegister(ctx, businessID, req.GetQuery(), int64(req.GetPage()), int64(req.GetPageSize()))
	if err != nil {
		logger.Ctx(ctx).Error("pos register could not list products", logger.Any("business_id", businessID), logger.Error(err))
		return nil, onekiterrors.New(http.StatusInternalServerError, "Failed to list products")
	}
	out := make([]*posproductv1.RegisterProduct, 0, len(picks))
	for _, p := range picks {
		out = append(out, &posproductv1.RegisterProduct{Id: p.ID, Name: p.Name, Sku: p.SKU, Unit: p.Unit, IsSupply: p.IsSupply})
	}
	return &posproductv1.ListRegisterProductsResponse{Products: out, HasMore: hasMore}, nil
}
