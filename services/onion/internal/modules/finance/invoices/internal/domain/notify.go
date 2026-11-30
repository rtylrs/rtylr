package domain

import (
	"context"
	"time"
)

// Invoice notification events.
const (
	InvoiceOverdue         = "overdue"
	InvoicePaymentReceived = "payment_received"
)

// Overdue notice stages: the day after the due date, a week after and a
// month after. Each is sent once per invoice.
const (
	OverdueStageNone  = 0
	OverdueStageDay   = 1
	OverdueStageWeek  = 2
	OverdueStageMonth = 3
)

// overdueWindow is how many days after each threshold a notice may still go
// out, so a missed run catches up but a long-overdue invoice does not set off
// every notice at once.
const overdueWindow = 2

// OverdueStage is the notice due for an invoice this many days past its due
// date, or OverdueStageNone between notices.
func OverdueStage(daysLate int) int {
	switch {
	case daysLate >= 30 && daysLate <= 30+overdueWindow:
		return OverdueStageMonth
	case daysLate >= 7 && daysLate <= 7+overdueWindow:
		return OverdueStageWeek
	case daysLate >= 1 && daysLate <= 1+overdueWindow:
		return OverdueStageDay
	}
	return OverdueStageNone
}

// OverdueLookback is the oldest due date the daily job looks at.
const OverdueLookback = 30 + overdueWindow

// InvoiceNotice is one thing to tell people about an invoice.
type InvoiceNotice struct {
	BusinessID int64
	ActorID    int64
	InvoiceID  int64
	// CreatedBy hears about the invoice alongside the people who manage
	// invoices; 0 for older and generated invoices.
	CreatedBy int64
	Event     string
	Number    string
	Client    string
	// Amount is the money the notice is about, "1250.00 USD": what is still
	// due, or the payment.
	Amount string
	// Stage tells overdue notices apart; PaymentID tells payments apart.
	Stage       int
	PaymentID   int64
	NeedsAction bool
}

// InvoiceNotifier delivers invoice notices and clears an overdue notice once
// the invoice is paid, voided or removed.
type InvoiceNotifier interface {
	Notify(ctx context.Context, notice InvoiceNotice) error
	Resolve(ctx context.Context, businessID, invoiceID int64) error
}

// OverdueCandidate is an open invoice the daily job may send a notice for.
type OverdueCandidate struct {
	ID         int64
	BusinessID int64
	Number     string
	Client     string
	Currency   string
	AmountDue  string
	DueDate    time.Time
	CreatedBy  int64
	Stage      int
}
