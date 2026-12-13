package domain

import (
	"time"

	"github.com/voxire/onion/internal/platform/money"
)

// RegisterOpenBill is what the POS Register shows of an unpaid supplier bill.
type RegisterOpenBill struct {
	ID              int64
	PurchaseOrderID *int64
	AmountOwed      money.Amount
	Currency        string
	DueDate         time.Time
	Status          string
	Description     string
}

// IsOverdue reports whether the bill is past its due date on today's date,
// compared as calendar days, or Finance already marked it overdue.
func (b RegisterOpenBill) IsOverdue(today time.Time) bool {
	return b.Status == "overdue" || b.DueDate.Format(time.DateOnly) < today.Format(time.DateOnly)
}
