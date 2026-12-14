package infrastructure

import (
	"context"
	"database/sql"
	"errors"
	"strings"

	"github.com/go-sql-driver/mysql"

	"github.com/voxire/onion/internal/modules/finance/invoices/internal/domain"
	"github.com/voxire/onion/internal/modules/finance/invoices/internal/infrastructure/persistence/sqlc"
)

// InvoiceIDBySource returns the invoice another module's record created, or
// domain.ErrInvoiceNotFound when there is none.
func (r *Repository) InvoiceIDBySource(ctx context.Context, businessID int64, sourceType string, sourceID int64) (int64, error) {
	id, err := r.queries.GetInvoiceIDBySource(ctx, sqlc.GetInvoiceIDBySourceParams{
		BusinessID: businessID,
		SourceType: sql.NullString{String: sourceType, Valid: true},
		SourceID:   sql.NullInt64{Int64: sourceID, Valid: true},
	})
	if errors.Is(err, sql.ErrNoRows) {
		return 0, domain.ErrInvoiceNotFound
	}
	return id, err
}

// isSourceDuplicate tells a second invoice for the same source record apart
// from any other duplicate key, such as an invoice number.
func isSourceDuplicate(err error) bool {
	var mysqlErr *mysql.MySQLError
	return errors.As(err, &mysqlErr) && mysqlErr.Number == 1062 &&
		strings.Contains(mysqlErr.Message, "uq_finance_invoices_business_source")
}
