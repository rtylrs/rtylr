package pos

import (
	"context"
	"errors"
	"time"
)

// ErrCustomerAccountTooLong is a period with more charges or payments than
// one statement holds. A statement is never cut short, so a shorter period
// has to be asked for.
var ErrCustomerAccountTooLong = errors.New("customer account period has too many lines")

// CustomerAccountPeriod is the days an account is read for, both included.
// Limit is the most charges, and the most payments, it may hold.
type CustomerAccountPeriod struct {
	From  time.Time
	To    time.Time
	Limit int
}

// CustomerAccountTotal is one currency's part of a customer's account:
// what they were charged and paid before the period and in all, and what
// Finance still collects from them today. Amounts are exact decimal strings.
type CustomerAccountTotal struct {
	Currency      string
	ChargedBefore string
	PaidBefore    string
	Charged       string
	Paid          string
	DueNow        string
}

// CustomerAccountCharge is an invoice that added to what a customer owes.
// OrderID is the POS order put on their account, or zero for any other
// invoice. Cancelled is one voided or cancelled after it received money: its
// amount is that money, not the invoice's total.
type CustomerAccountCharge struct {
	InvoiceNumber string
	OrderID       int64
	Cancelled     bool
	Date          time.Time
	RecordedAt    time.Time
	Currency      string
	Amount        string
}

// CustomerAccountPayment is money one of a customer's invoices received. A
// till payment that settled several invoices is several of these, all under
// its reference.
type CustomerAccountPayment struct {
	InvoiceNumber string
	Reference     string
	Method        string
	Date          time.Time
	RecordedAt    time.Time
	Currency      string
	Amount        string
}

// CustomerAccount is Finance's part of a customer's statement.
type CustomerAccount struct {
	Totals   []CustomerAccountTotal
	Charges  []CustomerAccountCharge
	Payments []CustomerAccountPayment
}

// CustomerAccountReader reads what a customer was charged and paid from their
// Finance invoices. The port is the POS's, as the till shows the statement;
// Finance implements it, so neither module imports the other.
type CustomerAccountReader interface {
	CustomerAccount(ctx context.Context, businessID, customerID int64, period CustomerAccountPeriod) (CustomerAccount, error)
}
