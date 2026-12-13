package api

import (
	"context"
	"net/http"
	"time"

	"github.com/voxire/onion/internal/modules/finance/bills/internal/application"
	"github.com/voxire/onion/internal/platform/logger"
	"github.com/voxire/onion/internal/platform/onekiterrors"
	"github.com/voxire/onion/internal/platform/posoperator"
	posbillv1 "github.com/voxire/voxie/gen/go/pos/bill/v1"
)

// POSBillAPI serves a supplier's open bills to the POS Register under Use the
// Register, so a cashier with only the POS can pay one from the drawer. It
// returns what is owed and when, and nothing else from Finance.
type POSBillAPI struct {
	Service *application.RegisterService
	Gate    *posoperator.Gate
	// Now is the clock used to tell overdue bills; nil means time.Now.
	Now func() time.Time
}

func (a *POSBillAPI) ListRegisterOpenBills(ctx context.Context, req *posbillv1.ListRegisterOpenBillsRequest) (*posbillv1.ListRegisterOpenBillsResponse, error) {
	businessID, _, err := a.Gate.AuthorizeRead(ctx, req.GetLocationId())
	if err != nil {
		return nil, err
	}
	bills, hasMore, err := a.Service.ListOpenBills(ctx, businessID, req.GetSupplierId(), int64(req.GetPage()), int64(req.GetPageSize()))
	if err != nil {
		logger.Ctx(ctx).Error("pos register could not list open bills", logger.Any("business_id", businessID), logger.Error(err))
		return nil, onekiterrors.New(http.StatusInternalServerError, "Failed to list open bills")
	}
	now := time.Now
	if a.Now != nil {
		now = a.Now
	}
	today := now().UTC()
	out := make([]*posbillv1.RegisterBill, 0, len(bills))
	for _, b := range bills {
		out = append(out, &posbillv1.RegisterBill{
			Id:              b.ID,
			Description:     b.Description,
			PurchaseOrderId: b.PurchaseOrderID,
			AmountOwed:      b.AmountOwed.String(),
			Currency:        b.Currency,
			DueDate:         b.DueDate.Format(time.DateOnly),
			Overdue:         b.IsOverdue(today),
		})
	}
	return &posbillv1.ListRegisterOpenBillsResponse{Bills: out, HasMore: hasMore}, nil
}
