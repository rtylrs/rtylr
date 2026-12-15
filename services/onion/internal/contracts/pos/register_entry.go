package pos

import (
	"context"
	"time"
)

// Register entry types a hook may see. The Register records others too; a
// hook ignores any type it has no business with.
const (
	RegisterEntryCustomerPayment = "customer_payment"
	RegisterEntryCustomerDeposit = "customer_deposit"
)

// RegisterEntry is a Register entry as recorded: the money, where it came
// from and who it was for. Amount is a decimal string in Currency with the
// currency's own decimals. RecordedBy is the user account that recorded it.
// CustomerID is zero on entries for no customer.
type RegisterEntry struct {
	BusinessID    int64
	ID            int64
	LocationID    int64
	SessionID     int64
	EmployeeID    int64
	RecordedBy    int64
	CustomerID    int64
	Type          string
	Currency      string
	Amount        string
	PaymentMethod string
	ClientEntryID string
	OccurredAt    time.Time
}

// RegisterEntryHook acts on a Register entry once it is recorded, such as
// paying a customer's invoices from a customer payment.
//
// A hook runs after the entry is stored and again every time the till sends
// the same entry, so it must be idempotent: the entry's ID names it for its
// whole life. An error leaves the entry recorded and makes the till's request
// fail, so the till retries and the hook runs again.
type RegisterEntryHook interface {
	RegisterEntryRecorded(ctx context.Context, entry RegisterEntry) error
}
