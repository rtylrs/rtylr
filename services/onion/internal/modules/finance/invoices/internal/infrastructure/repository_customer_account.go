package infrastructure

import (
	"context"
	"database/sql"

	poscontract "github.com/voxire/onion/internal/contracts/pos"
	"github.com/voxire/onion/internal/modules/finance/invoices/internal/infrastructure/persistence/sqlc"
	"github.com/voxire/onion/internal/platform/currency"
)

// sourcePOSOrder is the source type of an invoice made from a POS order.
const sourcePOSOrder = "pos_order"

// CustomerAccount reads a customer's charges and payments for their
// statement, in one snapshot so the totals and the lines agree.
func (r *Repository) CustomerAccount(ctx context.Context, businessID, customerID int64, period poscontract.CustomerAccountPeriod) (poscontract.CustomerAccount, error) {
	tx, err := r.pool.BeginTx(ctx, &sql.TxOptions{ReadOnly: true})
	if err != nil {
		return poscontract.CustomerAccount{}, err
	}
	defer tx.Rollback()
	q := r.queries.WithTx(tx)
	customer := sql.NullInt64{Int64: customerID, Valid: true}
	limit := int32(period.Limit + 1) // #nosec G115 -- the caller passes a small constant.

	var account poscontract.CustomerAccount
	charged, err := q.SumCustomerAccountCharges(ctx, sqlc.SumCustomerAccountChargesParams{
		BeforeDate: period.From, BusinessID: businessID, CustomerID: customer,
	})
	if err != nil {
		return poscontract.CustomerAccount{}, err
	}
	paid, err := q.SumCustomerAccountPayments(ctx, sqlc.SumCustomerAccountPaymentsParams{
		BusinessID: businessID, CustomerID: customer, BeforeDate: period.From,
	})
	if err != nil {
		return poscontract.CustomerAccount{}, err
	}
	// Each sum names a currency as one of its invoices typed it, so "usd" and
	// "USD" have to be matched by code.
	paidBefore := make(map[string]string, len(paid))
	for _, row := range paid {
		paidBefore[currency.Normalize(row.Currency)] = row.Paid
	}
	// A payment is always on one of these invoices, so its currency is here.
	for _, row := range charged {
		total := poscontract.CustomerAccountTotal{
			Currency: row.Currency, ChargedBefore: row.Charged, PaidBefore: "0", DueNow: row.Due,
		}
		if before, ok := paidBefore[currency.Normalize(row.Currency)]; ok {
			total.PaidBefore = before
		}
		account.Totals = append(account.Totals, total)
	}

	charges, err := q.ListCustomerAccountCharges(ctx, sqlc.ListCustomerAccountChargesParams{
		BusinessID: businessID, CustomerID: customer, FromDate: period.From, ToDate: period.To, Limit: limit,
	})
	if err != nil {
		return poscontract.CustomerAccount{}, err
	}
	payments, err := q.ListCustomerAccountPayments(ctx, sqlc.ListCustomerAccountPaymentsParams{
		BusinessID: businessID, CustomerID: customer, FromDate: period.From, ToDate: period.To, Limit: limit,
	})
	if err != nil {
		return poscontract.CustomerAccount{}, err
	}
	if len(charges) > period.Limit || len(payments) > period.Limit {
		return poscontract.CustomerAccount{}, poscontract.ErrCustomerAccountTooLong
	}
	for _, row := range charges {
		charge := poscontract.CustomerAccountCharge{
			InvoiceNumber: row.InvoiceNumber, Date: row.IssueDate, RecordedAt: row.CreatedAt.Time,
			Currency: row.Currency, Amount: row.Total,
		}
		if row.SourceType.String == sourcePOSOrder {
			charge.OrderID = row.SourceID.Int64
		}
		account.Charges = append(account.Charges, charge)
	}
	for _, row := range payments {
		account.Payments = append(account.Payments, poscontract.CustomerAccountPayment{
			InvoiceNumber: row.InvoiceNumber, Reference: row.Reference.String, Method: string(row.Method),
			Date: row.PaymentDate, RecordedAt: row.CreatedAt.Time, Currency: row.Currency, Amount: row.Amount,
		})
	}
	return account, nil
}
