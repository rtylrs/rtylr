package pos

import (
	"context"
	"errors"
)

var (
	// ErrStoreCreditInvalid is a deposit the store credit ledger cannot take: a
	// bad amount, currency, customer or reference.
	ErrStoreCreditInvalid = errors.New("store credit deposit is not valid")
	// ErrStoreCreditCustomer is a customer that does not belong to the business.
	ErrStoreCreditCustomer = errors.New("store credit customer not found")
	// ErrStoreCreditReferenceReused is a reference already used for a
	// different deposit.
	ErrStoreCreditReferenceReused = errors.New("store credit reference was used for a different deposit")
)

// StoreCreditDeposit is money a customer leaves with the business to spend
// later, such as a deposit taken at the till or the part of a tab payment no
// open invoice could take.
//
// Reference identifies the deposit for its whole life: the same reference
// always returns the first deposit, so a till may retry freely. Amount is a
// positive decimal string in Currency, with no more decimals than the
// currency takes.
type StoreCreditDeposit struct {
	CustomerID      int64
	Currency        string
	Amount          string
	Reference       string
	RegisterEntryID int64
	LocationID      int64
	RecordedBy      int64
	Note            string
}

// StoreCreditReceipt is what a deposit left behind: the ledger row and the
// customer's balance in that currency once it was added.
type StoreCreditReceipt struct {
	TransactionID int64
	Currency      string
	Amount        string
	Balance       string
}

// StoreCreditDepositor adds deposits to a customer's store credit.
type StoreCreditDepositor interface {
	DepositStoreCredit(ctx context.Context, businessID int64, deposit StoreCreditDeposit) (StoreCreditReceipt, error)
}
