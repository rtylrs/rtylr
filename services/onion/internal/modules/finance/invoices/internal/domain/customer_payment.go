package domain

import (
	"errors"

	"github.com/voxire/onion/internal/platform/money"
)

var (
	ErrCustomerPaymentInvalid = errors.New("customer payment is not valid")
	ErrCustomerPaymentInvoice = errors.New("invoice cannot take this customer payment")
	// ErrCustomerPaymentReferenceTaken is a till reference already used by a
	// payment that is not this customer's till payment.
	ErrCustomerPaymentReferenceTaken = errors.New("customer payment reference belongs to another payment")
	// ErrReservedPaymentReference is a manual payment using a reference only
	// a till may use.
	ErrReservedPaymentReference = errors.New("payment reference is reserved for till payments")
)

// CustomerPaymentMethods are the methods a till may take against a
// customer's invoices. The journal books cash to Cash and the rest to Bank.
var CustomerPaymentMethods = map[string]bool{"cash": true, "card": true, "whish": true, "omt": true}

// OpenDue is what one invoice still owes, in the order it should be paid.
type OpenDue struct {
	InvoiceID int64
	Due       money.Amount
}

// PaymentShare is the part of a payment one invoice takes.
type PaymentShare struct {
	InvoiceID int64
	Amount    money.Amount
}

// AllocatePayment pays the invoices in the order given, each up to what it
// still owes, until the money runs out. Invoices owing nothing are skipped.
// What is left once every invoice is settled comes back as unapplied.
func AllocatePayment(amount money.Amount, dues []OpenDue) ([]PaymentShare, money.Amount) {
	left := amount
	shares := make([]PaymentShare, 0, len(dues))
	for _, d := range dues {
		if left <= 0 {
			break
		}
		if d.Due <= 0 {
			continue
		}
		take := d.Due
		if take > left {
			take = left
		}
		shares = append(shares, PaymentShare{InvoiceID: d.InvoiceID, Amount: take})
		left -= take
	}
	return shares, left
}

// OpenForCustomerPayment reports whether an invoice in this status may take a
// till payment: sent to the customer and not yet settled or withdrawn.
func OpenForCustomerPayment(status string) bool {
	switch status {
	case "sent", "viewed", "partial", "overdue":
		return true
	}
	return false
}

// CustomerPaymentInput is a validated till payment.
type CustomerPaymentInput struct {
	CustomerID int64
	Amount     money.Amount
	Currency   string
	Method     string
	Reference  string
	PaidOn     string
	InvoiceIDs []int64
}

// CustomerPaymentApplication is where a till payment went. Replayed is true
// when the reference had already been applied and nothing new was recorded.
type CustomerPaymentApplication struct {
	Shares    []PaymentShare
	Payments  []Payment
	Unapplied money.Amount
	Replayed  bool
}
