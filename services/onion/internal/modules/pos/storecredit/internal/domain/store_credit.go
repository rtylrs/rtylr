// Package domain holds what store credit is: money a customer left with the
// business, kept per currency, changed only by adding transaction rows.
package domain

import (
	"errors"
	"time"

	"github.com/voxire/onion/internal/platform/currency"
)

// Transaction types. A deposit adds to the balance, a redemption spends it on
// an order, and a reversal undoes one earlier row by its exact opposite.
const (
	TypeDeposit  = "deposit"
	TypeRedeem   = "redeem"
	TypeReversal = "reversal"
)

var (
	ErrInvalid            = errors.New("store credit request is not valid")
	ErrCustomerNotFound   = errors.New("customer not found")
	ErrInsufficientCredit = errors.New("not enough store credit")
	ErrNotFound           = errors.New("store credit transaction not found")
	ErrAlreadyReversed    = errors.New("store credit transaction is already reversed")
	ErrNotReversible      = errors.New("a reversal cannot be reversed")
	// ErrClientRefReused is a client_ref already used for a different change.
	ErrClientRefReused = errors.New("client reference was used for a different store credit change")
)

// Transaction is one change to a customer's balance in one currency. Amount is
// the signed change; BalanceAfter is the balance once it was applied.
type Transaction struct {
	ID              int64
	BusinessID      int64
	CustomerID      int64
	OrderID         int64
	Type            string
	Currency        string
	Amount          currency.Amount
	BalanceAfter    currency.Amount
	ClientRef       string
	RegisterEntryID int64
	LocationID      int64
	ReversesID      int64
	CreatedBy       int64
	Note            string
	CreatedAt       time.Time
}

// Balance is what a customer holds in one currency.
type Balance struct {
	Currency  string
	Amount    currency.Amount
	UpdatedAt time.Time
}

// Change is a transaction about to be written. Amount is already signed.
type Change struct {
	CustomerID      int64
	Type            string
	Currency        string
	Amount          currency.Amount
	OrderID         int64
	ClientRef       string
	RegisterEntryID int64
	LocationID      int64
	ReversesID      int64
	CreatedBy       int64
	Note            string
}

// Apply returns the balance after a change, refusing one that would take it
// below zero: store credit is never owed back to the business.
func Apply(balance, change currency.Amount) (currency.Amount, error) {
	after := balance + change
	if after < 0 {
		return 0, ErrInsufficientCredit
	}
	return after, nil
}

// Matches reports whether a stored transaction is the same change a retry
// asks for, so the retry can be answered with it.
func (t Transaction) Matches(c Change) bool {
	return t.CustomerID == c.CustomerID && t.Type == c.Type && t.Currency == c.Currency &&
		t.Amount == c.Amount && t.OrderID == c.OrderID && t.ReversesID == c.ReversesID
}

// AmountFor reads a positive amount in a currency and checks it has no more
// decimals than the currency takes.
func AmountFor(code, value string) (string, currency.Amount, error) {
	cur, ok := currency.Lookup(currency.Normalize(code))
	if !ok {
		return "", 0, ErrInvalid
	}
	amount, err := currency.ParseAmount(value)
	if err != nil || amount <= 0 || !amount.Fits(cur.MinorUnits) {
		return "", 0, ErrInvalid
	}
	return cur.Code, amount, nil
}
