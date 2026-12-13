package api

import (
	"context"
	"net/http"
	"time"

	"github.com/voxire/onion/internal/modules/finance/invoices/internal/application"
	"github.com/voxire/onion/internal/platform/logger"
	"github.com/voxire/onion/internal/platform/onekiterrors"
	"github.com/voxire/onion/internal/platform/posoperator"
	posinvoicev1 "github.com/voxire/voxie/gen/go/pos/invoice/v1"
)

// POSInvoiceAPI serves a customer's open invoices to the POS Register under
// Use the Register, so a cashier with only the POS can take a payment against
// one. It returns what is due and when, and nothing else from Finance.
type POSInvoiceAPI struct {
	Service *application.RegisterService
	Gate    *posoperator.Gate
	// Now is the clock used to tell overdue invoices; nil means time.Now.
	Now func() time.Time
}

func (a *POSInvoiceAPI) ListRegisterOpenInvoices(ctx context.Context, req *posinvoicev1.ListRegisterOpenInvoicesRequest) (*posinvoicev1.ListRegisterOpenInvoicesResponse, error) {
	businessID, _, err := a.Gate.AuthorizeRead(ctx, req.GetLocationId())
	if err != nil {
		return nil, err
	}
	invoices, hasMore, err := a.Service.ListOpenInvoices(ctx, businessID, req.GetCustomerId(), int64(req.GetPage()), int64(req.GetPageSize()))
	if err != nil {
		logger.Ctx(ctx).Error("pos register could not list open invoices", logger.Any("business_id", businessID), logger.Error(err))
		return nil, onekiterrors.New(http.StatusInternalServerError, "Failed to list open invoices")
	}
	now := time.Now
	if a.Now != nil {
		now = a.Now
	}
	today := now().UTC()
	out := make([]*posinvoicev1.RegisterInvoice, 0, len(invoices))
	for _, inv := range invoices {
		out = append(out, &posinvoicev1.RegisterInvoice{
			Id:            inv.ID,
			InvoiceNumber: inv.InvoiceNumber,
			AmountDue:     inv.AmountDue.String(),
			Currency:      inv.Currency,
			DueDate:       inv.DueDate.Format(time.DateOnly),
			Overdue:       inv.IsOverdue(today),
		})
	}
	return &posinvoicev1.ListRegisterOpenInvoicesResponse{Invoices: out, HasMore: hasMore}, nil
}
