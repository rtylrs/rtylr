package infrastructure

import (
	"context"
	"database/sql"
	"fmt"

	"github.com/voxire/onion/internal/modules/finance/bills/internal/domain"
	"github.com/voxire/onion/internal/modules/finance/bills/internal/infrastructure/persistence/sqlc"
	"github.com/voxire/onion/internal/platform/logger"
	"github.com/voxire/onion/internal/platform/money"
)

// ListRegisterOpenBills returns a page of the supplier's unpaid bills in the
// business, oldest due first. Bills are paid in full today, so what is owed
// is the bill's amount.
func (r *Repository) ListRegisterOpenBills(ctx context.Context, businessID, supplierID int64, limit, offset int) ([]domain.RegisterOpenBill, bool, error) {
	rows, err := r.queries.ListRegisterOpenBills(ctx, sqlc.ListRegisterOpenBillsParams{
		BusinessID: businessID,
		SupplierID: sql.NullInt64{Int64: supplierID, Valid: true},
		Limit:      int32(limit + 1), // #nosec G115 -- the application caps the page size.
		Offset:     int32(offset),    // #nosec G115 -- the application caps the page so the offset fits int32.
	})
	if err != nil {
		logger.Ctx(ctx).Error("Failed to list register open bills", logger.Error(err))
		return nil, false, err
	}
	bills := make([]domain.RegisterOpenBill, 0, len(rows))
	for _, row := range rows {
		owed, err := money.FromString(row.Amount)
		if err != nil {
			return nil, false, fmt.Errorf("bill %d amount: %w", row.ID, err)
		}
		bills = append(bills, domain.RegisterOpenBill{
			ID:              row.ID,
			PurchaseOrderID: nullableInt64(row.PurchaseOrderID),
			AmountOwed:      owed,
			Currency:        row.Currency,
			DueDate:         row.DueDate,
			Status:          string(row.Status.FinanceBillsStatus),
			Description:     row.Description,
		})
	}
	hasMore := len(bills) > limit
	if hasMore {
		bills = bills[:limit]
	}
	return bills, hasMore, nil
}
