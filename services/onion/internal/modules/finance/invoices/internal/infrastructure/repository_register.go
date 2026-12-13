package infrastructure

import (
	"context"
	"database/sql"
	"fmt"

	"github.com/voxire/onion/internal/modules/finance/invoices/internal/domain"
	"github.com/voxire/onion/internal/modules/finance/invoices/internal/infrastructure/persistence/sqlc"
	"github.com/voxire/onion/internal/platform/logger"
	"github.com/voxire/onion/internal/platform/money"
)

// ListRegisterOpenInvoices returns a page of the customer's invoices in the
// business that were sent and still have an amount due, oldest due first.
func (r *Repository) ListRegisterOpenInvoices(ctx context.Context, businessID, customerID int64, limit, offset int) ([]domain.RegisterOpenInvoice, bool, error) {
	rows, err := r.queries.ListRegisterOpenInvoices(ctx, sqlc.ListRegisterOpenInvoicesParams{
		BusinessID: businessID,
		CustomerID: sql.NullInt64{Int64: customerID, Valid: true},
		Limit:      int32(limit + 1), // #nosec G115 -- the application caps the page size.
		Offset:     int32(offset),    // #nosec G115 -- the application caps the page so the offset fits int32.
	})
	if err != nil {
		logger.Ctx(ctx).Error("Failed to list register open invoices", logger.Error(err))
		return nil, false, err
	}
	invoices := make([]domain.RegisterOpenInvoice, 0, len(rows))
	for _, row := range rows {
		due, err := money.FromString(row.AmountDue.String)
		if err != nil {
			return nil, false, fmt.Errorf("invoice %d amount due: %w", row.ID, err)
		}
		invoices = append(invoices, domain.RegisterOpenInvoice{
			ID:            row.ID,
			InvoiceNumber: row.InvoiceNumber,
			AmountDue:     due,
			Currency:      row.Currency,
			DueDate:       row.DueDate,
			Status:        string(row.Status.FinanceInvoicesStatus),
		})
	}
	hasMore := len(invoices) > limit
	if hasMore {
		invoices = invoices[:limit]
	}
	return invoices, hasMore, nil
}
