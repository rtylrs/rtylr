package application

import (
	"context"
	"fmt"
	"time"

	poscontract "github.com/voxire/onion/internal/contracts/pos"
	"github.com/voxire/onion/internal/platform/currency"
)

// RegisterEntryHook turns money a customer handed over at the till into what
// it pays for: a deposit becomes store credit, and a payment settles the
// customer's open Finance invoices oldest due first, with whatever is left
// over kept as store credit.
//
// Both Finance and the store credit ledger key their records by the entry,
// so running the hook again for the same entry changes nothing.
type RegisterEntryHook struct {
	service  *Service
	payments poscontract.CustomerPaymentApplier
}

func NewRegisterEntryHook(service *Service, payments poscontract.CustomerPaymentApplier) *RegisterEntryHook {
	return &RegisterEntryHook{service: service, payments: payments}
}

var _ poscontract.RegisterEntryHook = (*RegisterEntryHook)(nil)

// entryReference names a Register entry in Finance and the store credit
// ledger for its whole life.
func entryReference(entryID int64) string {
	return fmt.Sprintf("%s%d", poscontract.CustomerPaymentReferencePrefix, entryID)
}

func (h *RegisterEntryHook) RegisterEntryRecorded(ctx context.Context, entry poscontract.RegisterEntry) error {
	switch entry.Type {
	case poscontract.RegisterEntryCustomerDeposit:
		return h.deposit(ctx, entry, entry.Amount, "")
	case poscontract.RegisterEntryCustomerPayment:
		return h.pay(ctx, entry)
	default:
		return nil
	}
}

func (h *RegisterEntryHook) pay(ctx context.Context, entry poscontract.RegisterEntry) error {
	if h.payments == nil {
		return fmt.Errorf("customer payments are not wired")
	}
	// Credit already kept for this entry means its payment was settled in
	// full: Finance placed what it could and the rest is on the ledger. A
	// retry stops here, so the money is never applied a second time.
	if _, kept, err := h.service.repo.TransactionByClientRef(ctx, entry.BusinessID, entryReference(entry.ID)); err != nil {
		return fmt.Errorf("read store credit for entry %d: %w", entry.ID, err)
	} else if kept {
		return nil
	}
	// Invoices are kept in cents. The Register only takes a customer payment
	// that fits cents, but a currency with three decimals writes it as
	// 1.250, so Finance is sent the same amount at two decimals.
	paid, err := currency.ParseAmount(entry.Amount)
	if err != nil || !paid.Fits(2) {
		return fmt.Errorf("customer payment %q does not fit cents", entry.Amount)
	}
	result, err := h.payments.ApplyCustomerPayment(ctx, entry.BusinessID, poscontract.CustomerPayment{
		CustomerID: entry.CustomerID,
		Amount:     paid.Format(2),
		Currency:   entry.Currency,
		Method:     entry.PaymentMethod,
		Reference:  entryReference(entry.ID),
		PaidOn:     entry.OccurredAt.UTC().Format(time.DateOnly),
		RecordedBy: entry.RecordedBy,
	})
	if err != nil {
		return fmt.Errorf("apply customer payment: %w", err)
	}
	left, err := currency.ParseAmount(result.Unapplied)
	if err != nil {
		return fmt.Errorf("read unapplied amount %q: %w", result.Unapplied, err)
	}
	if left <= 0 {
		return nil
	}
	return h.deposit(ctx, entry, result.Unapplied, "Left over from a tab payment")
}

func (h *RegisterEntryHook) deposit(ctx context.Context, entry poscontract.RegisterEntry, amount, note string) error {
	_, _, err := h.service.Deposit(ctx, entry.BusinessID, DepositInput{
		CustomerID:      entry.CustomerID,
		Currency:        entry.Currency,
		Amount:          amount,
		ClientRef:       entryReference(entry.ID),
		RegisterEntryID: entry.ID,
		LocationID:      entry.LocationID,
		CreatedBy:       entry.RecordedBy,
		Note:            note,
	})
	if err != nil {
		return fmt.Errorf("deposit store credit: %w", err)
	}
	return nil
}
