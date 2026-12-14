package pos

import (
	"context"
	"errors"
)

// CustomerPaymentReferencePrefix starts every till payment's reference.
// Finance refuses it on payments recorded any other way, so no other writer
// can take a reference a till will use.
const CustomerPaymentReferencePrefix = "pos-register-"

// Customer payment methods a till may take against a customer's invoices.
const (
	CustomerPaymentCash  = "cash"
	CustomerPaymentCard  = "card"
	CustomerPaymentWhish = "whish"
	CustomerPaymentOMT   = "omt"
)

var (
	// ErrCustomerPaymentInvalid is a payment Finance cannot take: a bad amount,
	// method, date or reference.
	ErrCustomerPaymentInvalid = errors.New("customer payment is not valid")
	// ErrCustomerPaymentInvoice is a picked invoice that is not this
	// customer's, is not open, or is in another currency.
	ErrCustomerPaymentInvoice = errors.New("invoice cannot take this customer payment")
	// ErrCustomerPaymentReferenceTaken is a reference already used by a
	// payment that is not this customer's till payment.
	ErrCustomerPaymentReferenceTaken = errors.New("customer payment reference belongs to another payment")
)

// CustomerPayment is money a customer handed over to settle what they owe.
//
// Reference identifies the payment for its whole life: the same reference
// always returns the first application, so a till may retry freely.
// InvoiceIDs are the invoices the customer asked to pay, in order; when empty,
// the payment goes to their open invoices in its currency, oldest due first.
// Amount is an exact decimal string such as "12.50".
type CustomerPayment struct {
	CustomerID int64
	Amount     string
	Currency   string
	Method     string
	Reference  string
	PaidOn     string
	InvoiceIDs []int64
	RecordedBy int64
}

// CustomerPaymentLine is the part of a payment one invoice received.
type CustomerPaymentLine struct {
	InvoiceID int64
	Amount    string
}

// CustomerPaymentResult says where the money went. Unapplied is what was left
// once every eligible invoice was settled; the caller decides what it becomes.
type CustomerPaymentResult struct {
	Lines     []CustomerPaymentLine
	Applied   string
	Unapplied string
}

// CustomerPaymentApplier applies a customer's payment to their Finance
// invoices. The port is the POS's, as the till is what takes the payment;
// Finance implements it, so neither module imports the other.
type CustomerPaymentApplier interface {
	ApplyCustomerPayment(ctx context.Context, businessID int64, payment CustomerPayment) (CustomerPaymentResult, error)
}
