package infrastructure

import (
	"context"
	"database/sql"
	"errors"
	"strings"

	"github.com/voxire/onion/internal/modules/finance/invoices/internal/domain"
	"github.com/voxire/onion/internal/modules/finance/invoices/internal/infrastructure/persistence/sqlc"
	"github.com/voxire/onion/internal/platform/money"
)

// customerPaymentNote marks the invoice payments a till recorded.
const customerPaymentNote = "Paid at the POS till"

// ApplyCustomerPayment applies one till payment to the customer's invoices in
// one transaction: the picked invoices in order, or their open invoices in the
// payment's currency, oldest due first. A reference already applied returns
// what it recorded the first time and records nothing.
func (r *Repository) ApplyCustomerPayment(ctx context.Context, businessID int64, in domain.CustomerPaymentInput) (domain.CustomerPaymentApplication, error) {
	tx, err := r.pool.BeginTx(ctx, nil)
	if err != nil {
		return domain.CustomerPaymentApplication{}, err
	}
	defer tx.Rollback()
	qtx := r.queries.WithTx(tx)

	customer := sql.NullInt64{Int64: in.CustomerID, Valid: true}
	hasInvoices := true
	if _, err := qtx.LockCustomerPayments(ctx, sqlc.LockCustomerPaymentsParams{BusinessID: businessID, CustomerID: customer}); err != nil {
		if !errors.Is(err, sql.ErrNoRows) {
			return domain.CustomerPaymentApplication{}, err
		}
		hasInvoices = false
	}

	recorded, err := qtx.GetCustomerPaymentByReference(ctx, sqlc.GetCustomerPaymentByReferenceParams{
		BusinessID: businessID, Reference: in.Reference,
	})
	switch {
	case err == nil:
		return replayCustomerPayment(ctx, qtx, businessID, in, recorded)
	case !errors.Is(err, sql.ErrNoRows):
		return domain.CustomerPaymentApplication{}, err
	}
	// A reference no till payment holds yet must be free: a payment recorded
	// by hand under it can never stand in for money the till took.
	existing, err := qtx.ListPaymentsByReference(ctx, sqlc.ListPaymentsByReferenceParams{
		BusinessID: businessID, Reference: sqlNullString(in.Reference),
	})
	if err != nil {
		return domain.CustomerPaymentApplication{}, err
	}
	if len(existing) > 0 {
		return domain.CustomerPaymentApplication{}, domain.ErrCustomerPaymentReferenceTaken
	}
	if err := qtx.CreateCustomerPayment(ctx, sqlc.CreateCustomerPaymentParams{
		BusinessID: businessID, CustomerID: in.CustomerID, Reference: in.Reference,
		Amount: in.Amount.String(), Currency: in.Currency, Method: in.Method,
	}); err != nil {
		return domain.CustomerPaymentApplication{}, err
	}
	if !hasInvoices {
		// No invoices at all: nothing to pay, unless the customer picked some.
		if len(in.InvoiceIDs) > 0 {
			return domain.CustomerPaymentApplication{}, domain.ErrCustomerPaymentInvoice
		}
		if err := tx.Commit(); err != nil {
			return domain.CustomerPaymentApplication{}, err
		}
		return domain.CustomerPaymentApplication{Unapplied: in.Amount}, nil
	}

	dues, err := customerPaymentDues(ctx, qtx, businessID, in)
	if err != nil {
		return domain.CustomerPaymentApplication{}, err
	}
	shares, unapplied := domain.AllocatePayment(in.Amount, dues)
	app := domain.CustomerPaymentApplication{Shares: shares, Unapplied: unapplied}
	for _, share := range shares {
		p, err := recordPaymentTx(ctx, qtx, businessID, domain.PaymentInput{
			InvoiceID: share.InvoiceID, Amount: centsToFloat(share.Amount), Currency: in.Currency,
			PaymentDate: in.PaidOn, Method: in.Method, Reference: in.Reference, Notes: customerPaymentNote,
		})
		if err != nil {
			return domain.CustomerPaymentApplication{}, err
		}
		app.Payments = append(app.Payments, *p)
	}
	if err := tx.Commit(); err != nil {
		return domain.CustomerPaymentApplication{}, err
	}
	return app, nil
}

// customerPaymentDues lists what each invoice the payment may settle still
// owes, in the order it settles them. A picked invoice must be the customer's,
// open, owing something and in the payment's currency.
func customerPaymentDues(ctx context.Context, qtx *sqlc.Queries, businessID int64, in domain.CustomerPaymentInput) ([]domain.OpenDue, error) {
	if len(in.InvoiceIDs) == 0 {
		rows, err := qtx.ListCustomerOpenInvoicesForPayment(ctx, sqlc.ListCustomerOpenInvoicesForPaymentParams{
			BusinessID: businessID,
			CustomerID: sql.NullInt64{Int64: in.CustomerID, Valid: true},
			Currency:   sqlNullString(in.Currency),
		})
		if err != nil {
			return nil, err
		}
		dues := make([]domain.OpenDue, 0, len(rows))
		for _, row := range rows {
			dues = append(dues, domain.OpenDue{InvoiceID: row.ID, Due: nullDecimalToCents(row.AmountDue)})
		}
		return dues, nil
	}

	seen := make(map[int64]bool, len(in.InvoiceIDs))
	dues := make([]domain.OpenDue, 0, len(in.InvoiceIDs))
	for _, id := range in.InvoiceIDs {
		if seen[id] {
			continue
		}
		seen[id] = true
		row, err := qtx.GetInvoiceByIDForUpdate(ctx, sqlc.GetInvoiceByIDForUpdateParams{ID: id, BusinessID: businessID})
		if errors.Is(err, sql.ErrNoRows) {
			return nil, domain.ErrCustomerPaymentInvoice
		}
		if err != nil {
			return nil, err
		}
		due := nullDecimalToCents(row.AmountDue)
		if !row.CustomerID.Valid || row.CustomerID.Int64 != in.CustomerID ||
			nullStr(row.Currency, "USD") != in.Currency ||
			!domain.OpenForCustomerPayment(string(row.Status.FinanceInvoicesStatus)) || due <= 0 {
			return nil, domain.ErrCustomerPaymentInvoice
		}
		dues = append(dues, domain.OpenDue{InvoiceID: id, Due: due})
	}
	return dues, nil
}

// replayCustomerPayment answers a retry of a till payment with what the first
// attempt recorded, and records nothing. The retry must repeat the payment:
// the same customer, currency, method and amount. Anything else under the
// reference is refused, as is an invoice payment under it that is not this
// customer's till payment.
func replayCustomerPayment(ctx context.Context, qtx *sqlc.Queries, businessID int64, in domain.CustomerPaymentInput, recorded sqlc.GetCustomerPaymentByReferenceRow) (domain.CustomerPaymentApplication, error) {
	amount, err := money.FromString(recorded.Amount)
	if err != nil {
		return domain.CustomerPaymentApplication{}, err
	}
	if recorded.CustomerID != in.CustomerID || !strings.EqualFold(recorded.Currency, in.Currency) ||
		recorded.Method != in.Method || amount != in.Amount {
		return domain.CustomerPaymentApplication{}, domain.ErrCustomerPaymentReferenceTaken
	}
	existing, err := qtx.ListPaymentsByReference(ctx, sqlc.ListPaymentsByReferenceParams{
		BusinessID: businessID, Reference: sqlNullString(in.Reference),
	})
	if err != nil {
		return domain.CustomerPaymentApplication{}, err
	}
	rows := make([]sqlc.FinancePayment, 0, len(existing))
	for _, row := range existing {
		if !row.Notes.Valid || row.Notes.String != customerPaymentNote ||
			!row.InvoiceCustomerID.Valid || row.InvoiceCustomerID.Int64 != in.CustomerID {
			return domain.CustomerPaymentApplication{}, domain.ErrCustomerPaymentReferenceTaken
		}
		rows = append(rows, sqlc.FinancePayment{
			ID: row.ID, OwnerID: row.OwnerID, BusinessID: row.BusinessID, InvoiceID: row.InvoiceID,
			Amount: row.Amount, Currency: row.Currency, PaymentDate: row.PaymentDate, Method: row.Method,
			Reference: row.Reference, Notes: row.Notes, CreatedAt: row.CreatedAt,
		})
	}
	return replayedApplication(amount, rows), nil
}

// replayedApplication rebuilds a payment's application from what it recorded.
func replayedApplication(amount money.Amount, rows []sqlc.FinancePayment) domain.CustomerPaymentApplication {
	app := domain.CustomerPaymentApplication{Replayed: true}
	var applied money.Amount
	for _, row := range rows {
		p := paymentFromSqlc(row)
		cents := paymentAmountToCents(p.Amount)
		applied += cents
		app.Payments = append(app.Payments, p)
		app.Shares = append(app.Shares, domain.PaymentShare{InvoiceID: p.InvoiceID, Amount: cents})
	}
	app.Unapplied = amount - applied
	if app.Unapplied < 0 {
		app.Unapplied = 0
	}
	return app
}

func centsToFloat(a money.Amount) float64 {
	return float64(a) / 100
}
