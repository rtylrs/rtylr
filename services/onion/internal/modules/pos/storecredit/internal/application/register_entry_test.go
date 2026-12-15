package application_test

import (
	"context"
	"errors"
	"sync"
	"testing"
	"time"

	poscontract "github.com/voxire/onion/internal/contracts/pos"
	"github.com/voxire/onion/internal/modules/pos/storecredit/internal/application"
)

// fakeFinance applies a payment once per reference, like Finance does, and
// leaves unapplied over once the invoices are paid.
type fakeFinance struct {
	mu        sync.Mutex
	unapplied string
	fail      error
	calls     []poscontract.CustomerPayment
	first     map[string]poscontract.CustomerPaymentResult
}

func (f *fakeFinance) ApplyCustomerPayment(_ context.Context, _ int64, p poscontract.CustomerPayment) (poscontract.CustomerPaymentResult, error) {
	f.mu.Lock()
	defer f.mu.Unlock()
	f.calls = append(f.calls, p)
	if f.fail != nil {
		return poscontract.CustomerPaymentResult{}, f.fail
	}
	if f.first == nil {
		f.first = map[string]poscontract.CustomerPaymentResult{}
	}
	if result, ok := f.first[p.Reference]; ok {
		return result, nil
	}
	result := poscontract.CustomerPaymentResult{Unapplied: f.unapplied}
	f.first[p.Reference] = result
	return result, nil
}

var tabDay = time.Date(2026, 12, 14, 21, 30, 0, 0, time.UTC)

func customerEntry(businessID, customerID, id int64, entryType, method, value string) poscontract.RegisterEntry {
	return poscontract.RegisterEntry{
		BusinessID: businessID, ID: id, LocationID: 3, SessionID: 4, EmployeeID: 5, RecordedBy: 6,
		CustomerID: customerID, Type: entryType, Currency: "USD", Amount: value,
		PaymentMethod: method, ClientEntryID: "till-entry", OccurredAt: tabDay,
	}
}

func TestRegisterEntryHook_DepositBecomesStoreCreditOnce(t *testing.T) {
	svc, _ := setup(t)
	finance := &fakeFinance{}
	hook := application.NewRegisterEntryHook(svc, finance)
	ctx := context.Background()
	entry := customerEntry(businessA, customerA, 9001, poscontract.RegisterEntryCustomerDeposit, "whish", "40.00")

	for range 2 {
		if err := hook.RegisterEntryRecorded(ctx, entry); err != nil {
			t.Fatalf("deposit: %v", err)
		}
	}
	if got := balance(t, svc, businessA, customerA, "USD"); got != amount(t, "40") {
		t.Fatalf("balance after a deposit and its retry = %s, want 40", got)
	}
	if len(finance.calls) != 0 {
		t.Fatalf("a deposit must not reach Finance: %+v", finance.calls)
	}
}

func TestRegisterEntryHook_PaymentPaysInvoicesAndKeepsTheRestAsCredit(t *testing.T) {
	svc, _ := setup(t)
	finance := &fakeFinance{unapplied: "5.25"}
	hook := application.NewRegisterEntryHook(svc, finance)
	ctx := context.Background()
	entry := customerEntry(businessA, customerA, 9002, poscontract.RegisterEntryCustomerPayment, "omt", "30.25")

	for range 2 {
		if err := hook.RegisterEntryRecorded(ctx, entry); err != nil {
			t.Fatalf("payment: %v", err)
		}
	}
	// The leftover is on the ledger after the first run, so the retry stops
	// there and never reaches Finance again.
	if len(finance.calls) != 1 {
		t.Fatalf("Finance got %d calls, want only the first: %+v", len(finance.calls), finance.calls)
	}
	sent := finance.calls[0]
	if sent.CustomerID != customerA || sent.Amount != "30.25" || sent.Currency != "USD" || sent.Method != "omt" ||
		sent.Reference != "pos-register-9002" || sent.PaidOn != "2026-12-14" || sent.RecordedBy != 6 || len(sent.InvoiceIDs) != 0 {
		t.Fatalf("Finance got %+v", sent)
	}
	if got := balance(t, svc, businessA, customerA, "USD"); got != amount(t, "5.25") {
		t.Fatalf("credit left over = %s, want 5.25", got)
	}
}

func TestRegisterEntryHook_FullyAppliedPaymentLeavesNoCredit(t *testing.T) {
	svc, _ := setup(t)
	hook := application.NewRegisterEntryHook(svc, &fakeFinance{unapplied: "0.00"})
	entry := customerEntry(businessA, customerA, 9003, poscontract.RegisterEntryCustomerPayment, "cash", "12.00")
	if err := hook.RegisterEntryRecorded(context.Background(), entry); err != nil {
		t.Fatalf("payment: %v", err)
	}
	if got := balance(t, svc, businessA, customerA, "USD"); got != 0 {
		t.Fatalf("credit = %s, want none", got)
	}
}

func TestRegisterEntryHook_FinanceFailureKeepsNothing(t *testing.T) {
	svc, _ := setup(t)
	hook := application.NewRegisterEntryHook(svc, &fakeFinance{fail: errors.New("finance is down"), unapplied: "12.00"})
	entry := customerEntry(businessA, customerA, 9004, poscontract.RegisterEntryCustomerPayment, "card", "12.00")
	if err := hook.RegisterEntryRecorded(context.Background(), entry); err == nil {
		t.Fatal("want the Finance failure reported so the till retries")
	}
	if got := balance(t, svc, businessA, customerA, "USD"); got != 0 {
		t.Fatalf("credit = %s after a failed payment, want none", got)
	}
}

func TestRegisterEntryHook_StaysInsideTheBusiness(t *testing.T) {
	svc, _ := setup(t)
	hook := application.NewRegisterEntryHook(svc, &fakeFinance{})
	// Business B names business A's customer.
	entry := customerEntry(businessB, customerA, 9005, poscontract.RegisterEntryCustomerDeposit, "cash", "10.00")
	if err := hook.RegisterEntryRecorded(context.Background(), entry); err == nil {
		t.Fatal("want another business's customer refused")
	}
	if got := balance(t, svc, businessA, customerA, "USD"); got != 0 {
		t.Fatalf("business A's customer gained %s from business B's till", got)
	}
	if got := balance(t, svc, businessB, customerA, "USD"); got != 0 {
		t.Fatalf("business B holds %s for a customer it does not have", got)
	}
}

func TestRegisterEntryHook_IgnoresOtherEntries(t *testing.T) {
	svc, _ := setup(t)
	finance := &fakeFinance{unapplied: "1.00"}
	hook := application.NewRegisterEntryHook(svc, finance)
	for _, entryType := range []string{"drop", "cash_in", "cash_out", "swap_in"} {
		entry := customerEntry(businessA, 0, 9006, entryType, "cash", "1.00")
		if err := hook.RegisterEntryRecorded(context.Background(), entry); err != nil {
			t.Fatalf("%s: %v", entryType, err)
		}
	}
	if len(finance.calls) != 0 {
		t.Fatalf("Finance got %d calls for entries that are not a customer's", len(finance.calls))
	}
}

// A payment that found nothing to pay became credit. If an invoice appears
// before the till retries, the retry must not also pay it: the money is
// already on the ledger.
func TestRegisterEntryHook_RetryAfterCreditIsKeptNeverPaysTwice(t *testing.T) {
	svc, _ := setup(t)
	finance := &fakeFinance{unapplied: "12.00"}
	hook := application.NewRegisterEntryHook(svc, finance)
	ctx := context.Background()
	entry := customerEntry(businessA, customerA, 9007, poscontract.RegisterEntryCustomerPayment, "cash", "12.00")
	if err := hook.RegisterEntryRecorded(ctx, entry); err != nil {
		t.Fatalf("payment: %v", err)
	}

	// Finance kept no rows for a payment that paid nothing, so a new invoice
	// would take part of the same reference on a second call.
	finance.mu.Lock()
	finance.first = nil
	finance.unapplied = "2.00"
	finance.mu.Unlock()
	if err := hook.RegisterEntryRecorded(ctx, entry); err != nil {
		t.Fatalf("retry: %v", err)
	}
	if len(finance.calls) != 1 {
		t.Fatalf("Finance got %d calls, want only the first", len(finance.calls))
	}
	if got := balance(t, svc, businessA, customerA, "USD"); got != amount(t, "12") {
		t.Fatalf("credit = %s, want 12", got)
	}
}

// A currency with three decimals writes a payment as 1.250. Invoices are kept
// in cents, so Finance gets 1.25, and the leftover comes back as credit in
// the same currency.
func TestRegisterEntryHook_ThreeDecimalCurrencyReachesFinanceInCents(t *testing.T) {
	svc, _ := setup(t)
	finance := &fakeFinance{unapplied: "0.25"}
	hook := application.NewRegisterEntryHook(svc, finance)
	entry := customerEntry(businessA, customerA, 9008, poscontract.RegisterEntryCustomerPayment, "card", "1.250")
	entry.Currency = "KWD"
	if err := hook.RegisterEntryRecorded(context.Background(), entry); err != nil {
		t.Fatalf("KWD payment: %v", err)
	}
	if len(finance.calls) != 1 || finance.calls[0].Amount != "1.25" || finance.calls[0].Currency != "KWD" {
		t.Fatalf("Finance got %+v, want 1.25 KWD", finance.calls)
	}
	if got := balance(t, svc, businessA, customerA, "KWD"); got != amount(t, "0.25") {
		t.Fatalf("KWD credit = %s, want 0.25", got)
	}

	// A payment that does not fit cents never reaches Finance.
	odd := customerEntry(businessA, customerA, 9009, poscontract.RegisterEntryCustomerPayment, "cash", "1.255")
	odd.Currency = "KWD"
	if err := hook.RegisterEntryRecorded(context.Background(), odd); err == nil {
		t.Fatal("1.255 KWD: want an error")
	}
	if len(finance.calls) != 1 {
		t.Fatalf("Finance got %d calls, want only the first", len(finance.calls))
	}
}
