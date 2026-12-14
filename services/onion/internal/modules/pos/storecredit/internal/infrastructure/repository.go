package infrastructure

import (
	"context"
	"database/sql"
	"errors"

	"github.com/voxire/onion/internal/modules/pos/storecredit/internal/domain"
	"github.com/voxire/onion/internal/modules/pos/storecredit/internal/infrastructure/persistence/sqlc"
	"github.com/voxire/onion/internal/platform/currency"
)

type Repository struct {
	db      *sql.DB
	queries *sqlc.Queries
}

func NewRepository(db *sql.DB) *Repository {
	return &Repository{db: db, queries: sqlc.New(db)}
}

// Record writes one change to a customer's balance. The balance row is locked
// first, so concurrent changes to it run one after the other, and a change
// whose client_ref is already stored returns the stored row instead of
// applying again. A reversal is refused for a row that is itself a reversal or
// already reversed.
func (r *Repository) Record(ctx context.Context, businessID int64, c domain.Change) (domain.Transaction, bool, error) {
	tx, err := r.db.BeginTx(ctx, nil)
	if err != nil {
		return domain.Transaction{}, false, err
	}
	defer tx.Rollback()
	q := r.queries.WithTx(tx)

	if err := q.EnsureCreditBalance(ctx, sqlc.EnsureCreditBalanceParams{
		BusinessID: businessID, CustomerID: c.CustomerID, Currency: c.Currency,
	}); err != nil {
		return domain.Transaction{}, false, err
	}
	raw, err := q.LockCreditBalance(ctx, sqlc.LockCreditBalanceParams{
		BusinessID: businessID, CustomerID: c.CustomerID, Currency: c.Currency,
	})
	if err != nil {
		return domain.Transaction{}, false, err
	}
	balance, err := currency.ParseAmount(raw)
	if err != nil {
		return domain.Transaction{}, false, err
	}

	if c.ClientRef != "" {
		stored, err := q.GetCreditTransactionByClientRef(ctx, sqlc.GetCreditTransactionByClientRefParams{
			BusinessID: businessID, ClientRef: nullString(c.ClientRef),
		})
		switch {
		case err == nil:
			t, convErr := transactionFromRow(stored)
			if convErr != nil {
				return domain.Transaction{}, false, convErr
			}
			if !t.Matches(c) {
				return domain.Transaction{}, false, domain.ErrClientRefReused
			}
			return t, true, nil
		case !errors.Is(err, sql.ErrNoRows):
			return domain.Transaction{}, false, err
		}
	}

	if c.ReversesID != 0 {
		if _, err := q.GetCreditReversalOf(ctx, sqlc.GetCreditReversalOfParams{
			BusinessID: businessID, ReversesID: sql.NullInt64{Int64: c.ReversesID, Valid: true},
		}); err == nil {
			return domain.Transaction{}, false, domain.ErrAlreadyReversed
		} else if !errors.Is(err, sql.ErrNoRows) {
			return domain.Transaction{}, false, err
		}
	}

	after, err := domain.Apply(balance, c.Amount)
	if err != nil {
		return domain.Transaction{}, false, err
	}
	res, err := q.CreateCreditTransaction(ctx, sqlc.CreateCreditTransactionParams{
		BusinessID: businessID, CustomerID: c.CustomerID, OrderID: nullInt(c.OrderID),
		Type: sqlc.PosStoreCreditTransactionsType(c.Type), Currency: c.Currency,
		Amount: c.Amount.String(), BalanceAfter: after.String(), ClientRef: nullString(c.ClientRef),
		RegisterEntryID: nullInt(c.RegisterEntryID), LocationID: nullInt(c.LocationID),
		ReversesID: nullInt(c.ReversesID), CreatedBy: nullInt(c.CreatedBy), Note: nullString(c.Note),
	})
	if err != nil {
		return domain.Transaction{}, false, err
	}
	id, err := res.LastInsertId()
	if err != nil {
		return domain.Transaction{}, false, err
	}
	if err := q.SetCreditBalance(ctx, sqlc.SetCreditBalanceParams{
		Balance: after.String(), BusinessID: businessID, CustomerID: c.CustomerID, Currency: c.Currency,
	}); err != nil {
		return domain.Transaction{}, false, err
	}
	stored, err := q.GetCreditTransaction(ctx, sqlc.GetCreditTransactionParams{BusinessID: businessID, ID: id})
	if err != nil {
		return domain.Transaction{}, false, err
	}
	if err := tx.Commit(); err != nil {
		return domain.Transaction{}, false, err
	}
	t, err := transactionFromRow(stored)
	return t, false, err
}

// Transaction reads one row of the business's store credit.
// TransactionByClientRef reads the ledger row a client reference recorded,
// if any.
func (r *Repository) TransactionByClientRef(ctx context.Context, businessID int64, clientRef string) (domain.Transaction, bool, error) {
	row, err := r.queries.GetCreditTransactionByClientRef(ctx, sqlc.GetCreditTransactionByClientRefParams{
		BusinessID: businessID, ClientRef: nullString(clientRef),
	})
	if errors.Is(err, sql.ErrNoRows) {
		return domain.Transaction{}, false, nil
	}
	if err != nil {
		return domain.Transaction{}, false, err
	}
	t, err := transactionFromRow(row)
	return t, err == nil, err
}

func (r *Repository) Transaction(ctx context.Context, businessID, id int64) (domain.Transaction, error) {
	row, err := r.queries.GetCreditTransaction(ctx, sqlc.GetCreditTransactionParams{BusinessID: businessID, ID: id})
	if errors.Is(err, sql.ErrNoRows) {
		return domain.Transaction{}, domain.ErrNotFound
	}
	if err != nil {
		return domain.Transaction{}, err
	}
	return transactionFromRow(row)
}

// Balances lists what a customer holds, one line per currency.
func (r *Repository) Balances(ctx context.Context, businessID, customerID int64) ([]domain.Balance, error) {
	rows, err := r.queries.ListCreditBalances(ctx, sqlc.ListCreditBalancesParams{BusinessID: businessID, CustomerID: customerID})
	if err != nil {
		return nil, err
	}
	out := make([]domain.Balance, 0, len(rows))
	for _, row := range rows {
		amount, err := currency.ParseAmount(row.Balance)
		if err != nil {
			return nil, err
		}
		out = append(out, domain.Balance{Currency: row.Currency, Amount: amount, UpdatedAt: row.UpdatedAt.Time})
	}
	return out, nil
}

// Transactions lists a customer's changes, newest first.
func (r *Repository) Transactions(ctx context.Context, businessID, customerID int64, limit, offset int32) ([]domain.Transaction, error) {
	rows, err := r.queries.ListCreditTransactions(ctx, sqlc.ListCreditTransactionsParams{
		BusinessID: businessID, CustomerID: customerID, Limit: limit, Offset: offset,
	})
	if err != nil {
		return nil, err
	}
	out := make([]domain.Transaction, 0, len(rows))
	for _, row := range rows {
		t, err := transactionFromRow(row)
		if err != nil {
			return nil, err
		}
		out = append(out, t)
	}
	return out, nil
}

func transactionFromRow(row sqlc.PosStoreCreditTransaction) (domain.Transaction, error) {
	amount, err := currency.ParseAmount(row.Amount)
	if err != nil {
		return domain.Transaction{}, err
	}
	after, err := currency.ParseAmount(row.BalanceAfter)
	if err != nil {
		return domain.Transaction{}, err
	}
	return domain.Transaction{
		ID: row.ID, BusinessID: row.BusinessID, CustomerID: row.CustomerID, OrderID: row.OrderID.Int64,
		Type: string(row.Type), Currency: row.Currency, Amount: amount, BalanceAfter: after,
		ClientRef: row.ClientRef.String, RegisterEntryID: row.RegisterEntryID.Int64,
		LocationID: row.LocationID.Int64, ReversesID: row.ReversesID.Int64, CreatedBy: row.CreatedBy.Int64,
		Note: row.Note.String, CreatedAt: row.CreatedAt.Time,
	}, nil
}

func nullInt(v int64) sql.NullInt64 {
	return sql.NullInt64{Int64: v, Valid: v != 0}
}

func nullString(v string) sql.NullString {
	return sql.NullString{String: v, Valid: v != ""}
}
