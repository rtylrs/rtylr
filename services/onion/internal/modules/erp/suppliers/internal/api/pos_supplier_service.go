package api

import (
	"context"
	"net/http"
	"strings"
	"unicode/utf8"

	"github.com/voxire/onion/internal/modules/erp/suppliers/internal/application"
	"github.com/voxire/onion/internal/modules/erp/suppliers/internal/domain"
	"github.com/voxire/onion/internal/platform/logger"
	"github.com/voxire/onion/internal/platform/onekiterrors"
	"github.com/voxire/onion/internal/platform/posoperator"
	possupplierv1 "github.com/voxire/voxie/gen/go/pos/supplier/v1"
)

// POSSupplierAPI serves suppliers to the POS Register under Use the Register,
// so a cashier with only the POS can pick or add one. It returns a supplier's
// id, name and phone and nothing from its account.
type POSSupplierAPI struct {
	Service *application.Service
	Gate    *posoperator.Gate
}

func (a *POSSupplierAPI) ListRegisterSuppliers(ctx context.Context, req *possupplierv1.ListRegisterSuppliersRequest) (*possupplierv1.ListRegisterSuppliersResponse, error) {
	businessID, _, err := a.Gate.AuthorizeRead(ctx, req.GetLocationId())
	if err != nil {
		return nil, err
	}
	picks, hasMore, err := a.Service.SearchForRegister(ctx, businessID, req.GetQuery(), int64(req.GetPage()), int64(req.GetPageSize()))
	if err != nil {
		logger.Ctx(ctx).Error("pos register could not list suppliers", logger.Any("business_id", businessID), logger.Error(err))
		return nil, onekiterrors.New(http.StatusInternalServerError, "Failed to list suppliers")
	}
	out := make([]*possupplierv1.RegisterSupplier, 0, len(picks))
	for _, p := range picks {
		out = append(out, registerSupplierToProto(p))
	}
	return &possupplierv1.ListRegisterSuppliersResponse{Suppliers: out, HasMore: hasMore}, nil
}

func (a *POSSupplierAPI) CreateRegisterSupplier(ctx context.Context, req *possupplierv1.CreateRegisterSupplierRequest) (*possupplierv1.CreateRegisterSupplierResponse, error) {
	// The body carries the PIN employee token, as on a Register entry; the
	// header is accepted too, so a client can send it the same way as on reads.
	token := strings.TrimSpace(req.GetOperatorToken())
	if token == "" {
		token = posoperator.TokenFrom(ctx)
	}
	businessID, _, err := a.Gate.AuthorizeRequest(ctx, req.GetLocationId(), token)
	if err != nil {
		return nil, err
	}
	name, phone := strings.TrimSpace(req.GetName()), strings.TrimSpace(req.GetPhone())
	if name == "" {
		return nil, onekiterrors.New(http.StatusBadRequest, "Supplier name is required")
	}
	// The columns hold 255 and 50 characters, counted as characters so an
	// Arabic name is not refused for its byte length.
	if utf8.RuneCountInString(name) > 255 || utf8.RuneCountInString(phone) > 50 {
		return nil, onekiterrors.New(http.StatusBadRequest, "Supplier name or phone is too long")
	}
	pick, created, err := a.Service.FindOrCreateForRegister(ctx, businessID, name, phone)
	if err != nil {
		logger.Ctx(ctx).Error("pos register could not add a supplier", logger.Any("business_id", businessID), logger.Error(err))
		return nil, onekiterrors.New(http.StatusInternalServerError, "Failed to add supplier")
	}
	return &possupplierv1.CreateRegisterSupplierResponse{Supplier: registerSupplierToProto(pick), Created: created}, nil
}

func registerSupplierToProto(p domain.SupplierPick) *possupplierv1.RegisterSupplier {
	return &possupplierv1.RegisterSupplier{Id: p.ID, Name: p.Name, Phone: p.Phone}
}
