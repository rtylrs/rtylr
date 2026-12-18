package domain

import (
	"time"

	"github.com/voxire/onion/internal/platform/money"
)

// RegisterOpenInvoice is what the POS Register shows of a customer's invoice
// that still has an amount due.
type RegisterOpenInvoice struct {
	ID            int64
	InvoiceNumber string
	AmountDue     money.Amount
	Currency      string
	DueDate       time.Time
	Status        string
}

// IsOverdue reports whether the invoice is past its due date on today's date,
// compared as calendar days, or Finance already marked it overdue.
func (i RegisterOpenInvoice) IsOverdue(today time.Time) bool {
	return i.Status == "overdue" || i.DueDate.Format(time.DateOnly) < today.Format(time.DateOnly)
}
