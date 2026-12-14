package application_test

import (
	"context"
	"errors"
	"reflect"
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
	if len(finance.calls) != 2 || !reflect.DeepEqual(finance.calls[0], finance.calls[1]) {
		t.Fatalf("a retry must send Finance the same payment: %+v", finance.calls)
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
