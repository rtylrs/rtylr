package api

import (
	"context"
	"net/http"

	"github.com/voxire/onion/internal/modules/finance/expenses/internal/application"
	"github.com/voxire/onion/internal/platform/logger"
	"github.com/voxire/onion/internal/platform/onekiterrors"
	"github.com/voxire/onion/internal/platform/posoperator"
	posexpensecategoryv1 "github.com/voxire/voxie/gen/go/pos/expense_category/v1"
)

// POSExpenseCategoryAPI serves Finance's expense categories, read-only, to the
// POS Register under Use the Register, without giving the cashier Finance.
type POSExpenseCategoryAPI struct {
	Service *application.Service
	Gate    *posoperator.Gate
}

func (a *POSExpenseCategoryAPI) ListRegisterExpenseCategories(ctx context.Context, req *posexpensecategoryv1.ListRegisterExpenseCategoriesRequest) (*posexpensecategoryv1.ListRegisterExpenseCategoriesResponse, error) {
	businessID, _, err := a.Gate.AuthorizeRead(ctx, req.GetLocationId())
	if err != nil {
		return nil, err
	}
	picks, hasMore, err := a.Service.ListCategoriesForRegister(ctx, businessID, int64(req.GetPage()), int64(req.GetPageSize()))
	if err != nil {
		logger.Ctx(ctx).Error("pos register could not list expense categories", logger.Any("business_id", businessID), logger.Error(err))
		return nil, onekiterrors.New(http.StatusInternalServerError, "Failed to list expense categories")
	}
	out := make([]*posexpensecategoryv1.RegisterExpenseCategory, 0, len(picks))
	for _, p := range picks {
		out = append(out, &posexpensecategoryv1.RegisterExpenseCategory{Id: p.ID, Name: p.Name, Color: p.Color})
	}
	return &posexpensecategoryv1.ListRegisterExpenseCategoriesResponse{Categories: out, HasMore: hasMore}, nil
}
