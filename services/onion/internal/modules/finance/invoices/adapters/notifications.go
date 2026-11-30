package invoiceadapters

import (
	"context"
	"fmt"

	"github.com/voxire/onion/internal/modules/finance/invoices"
	"github.com/voxire/onion/internal/modules/notifications"
	"github.com/voxire/onion/internal/platform/authorization"
)

const (
	financeApp         = "finance"
	invoiceSubjectType = "finance_invoice"
	// Who looks after invoices: everyone who can create them and record
	// payments. The person who created an invoice hears about it too, while
	// they can still see invoices.
	permissionManageInvoices = "finance:invoices:create"
	permissionViewInvoices   = "finance:invoices:view"
)

// The stored titles are the English fallback; the Portal and emails write the
// sentence in the reader's language from the event type.
var invoiceTitles = map[string]string{
	invoices.InvoiceOverdue:         "Invoice overdue",
	invoices.InvoicePaymentReceived: "Payment recorded",
}

type invoiceNotifier struct{ module *notifications.Module }

// NewInvoiceNotifier sends invoice notices through the shared notifications.
func NewInvoiceNotifier(module *notifications.Module) invoices.InvoiceNotifier {
	return invoiceNotifier{module: module}
}

func (a invoiceNotifier) Notify(ctx context.Context, n invoices.InvoiceNotice) error {
	title, ok := invoiceTitles[n.Event]
	if !ok || n.InvoiceID <= 0 {
		return nil
	}
	recipients, err := a.recipients(ctx, n.BusinessID, n.CreatedBy)
	if err != nil || len(recipients) == 0 {
		return err
	}
	dedupe := ""
	switch n.Event {
	case invoices.InvoiceOverdue:
		dedupe = fmt.Sprintf("finance.invoice.overdue:%d:%d", n.InvoiceID, n.Stage)
	case invoices.InvoicePaymentReceived:
		if n.PaymentID > 0 {
			dedupe = fmt.Sprintf("finance.invoice.payment_received:%d", n.PaymentID)
		}
	}
	_, err = a.module.Notify(ctx, notifications.Event{
		BusinessID:   n.BusinessID,
		App:          financeApp,
		EventType:    "finance.invoice." + n.Event,
		ActorID:      n.ActorID,
		SubjectType:  invoiceSubjectType,
		SubjectID:    n.InvoiceID,
		SubjectTitle: n.Number,
		ContextLabel: n.Client,
		Title:        title,
		Body:         n.Amount,
		Link:         fmt.Sprintf("/finance/invoices/%d", n.InvoiceID),
		DedupeKey:    dedupe,
		NeedsAction:  n.NeedsAction,
		Recipients:   recipients,
	})
	return err
}

// recipients is the creator, while they can still see invoices, then
// everyone who manages them.
func (a invoiceNotifier) recipients(ctx context.Context, businessID, createdBy int64) ([]int64, error) {
	managers, err := a.module.PeopleWithPermission(ctx, businessID, authorization.AppFinance, permissionManageInvoices)
	if err != nil {
		return nil, err
	}
	if createdBy <= 0 {
		return managers, nil
	}
	creator, err := a.module.KeepWithPermission(ctx, businessID, authorization.AppFinance, permissionViewInvoices, []int64{createdBy})
	if err != nil {
		return nil, err
	}
	return append(creator, managers...), nil
}

func (a invoiceNotifier) Resolve(ctx context.Context, businessID, invoiceID int64) error {
	return a.module.ResolveSubject(ctx, notifications.Resolution{
		BusinessID:  businessID,
		App:         financeApp,
		SubjectType: invoiceSubjectType,
		SubjectID:   invoiceID,
		EventType:   "finance.invoice." + invoices.InvoiceOverdue,
	})
}
