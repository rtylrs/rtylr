package infrastructure

import (
	"context"
	"database/sql"
	"time"

	"github.com/voxire/onion/internal/modules/pos/storecredit/internal/domain"
	"github.com/voxire/onion/internal/modules/pos/storecredit/internal/infrastructure/persistence/sqlc"
	"github.com/voxire/onion/internal/platform/currency"
)

// StatementCredit reads a customer's store credit for their statement: what
// they held before from, per currency, and every change from then until end.
func (r *Repository) StatementCredit(ctx context.Context, businessID, customerID int64, from, end time.Time, limit int) ([]domain.StatementOpening, []domain.CreditChange, error) {
	tx, err := r.db.BeginTx(ctx, &sql.TxOptions{ReadOnly: true})
	if err != nil {
		return nil, nil, err
	}
	defer tx.Rollback()
	q := r.queries.WithTx(tx)

	sums, err := q.SumStatementCredit(ctx, sqlc.SumStatementCreditParams{
		BusinessID: businessID, CustomerID: customerID, FromTime: sql.NullTime{Time: from, Valid: true},
	})
	if err != nil {
		return nil, nil, err
	}
	openings := make([]domain.StatementOpening, 0, len(sums))
	for _, row := range sums {
		held, err := currency.ParseAmount(row.Credit)
		if err != nil {
			return nil, nil, err
		}
		openings = append(openings, domain.StatementOpening{Currency: row.Currency, Credit: held})
	}

	rows, err := q.ListStatementCredit(ctx, sqlc.ListStatementCreditParams{
		BusinessID: businessID, CustomerID: customerID,
		FromTime: sql.NullTime{Time: from, Valid: true}, EndTime: sql.NullTime{Time: end, Valid: true},
		Limit: int32(limit + 1), // #nosec G115 -- the caller passes a small constant.
	})
	if err != nil {
		return nil, nil, err
	}
	if len(rows) > limit {
		return nil, nil, domain.ErrStatementTooLong
	}
	changes := make([]domain.CreditChange, 0, len(rows))
	for _, row := range rows {
		amount, err := currency.ParseAmount(row.Amount)
		if err != nil {
			return nil, nil, err
		}
		changes = append(changes, domain.CreditChange{
			Type: string(row.Type), Currency: row.Currency, Amount: amount, ClientRef: row.ClientRef.String,
			OrderID: row.OrderID.Int64, HappenedAt: row.HappenedAt.Time, RecordedAt: row.CreatedAt.Time,
			EntryType: row.EntryType, Method: row.EntryMethod,
		})
	}
	return openings, changes, nil
}

// OrderNumbers reads the numbers of the business's orders by id.
func (r *Repository) OrderNumbers(ctx context.Context, businessID int64, orderIDs []int64) (map[int64]string, error) {
	out := make(map[int64]string, len(orderIDs))
	if len(orderIDs) == 0 {
		return out, nil
	}
	rows, err := r.queries.ListStatementOrderNumbers(ctx, sqlc.ListStatementOrderNumbersParams{BusinessID: businessID, OrderIds: orderIDs})
	if err != nil {
		return nil, err
	}
	for _, row := range rows {
		out[row.ID] = row.OrderNumber
	}
	return out, nil
}
