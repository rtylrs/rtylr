package api

import (
	"context"
	"errors"
	"fmt"
	"net/http"
	"sync"
	"testing"
	"time"

	poscontract "github.com/voxire/onion/internal/contracts/pos"
	"github.com/voxire/onion/internal/modules/pos/cashmovements/internal/application"
	"github.com/voxire/onion/internal/modules/pos/cashmovements/internal/infrastructure"
	"github.com/voxire/onion/internal/testutil"
	poscashv1 "github.com/voxire/voxie/gen/go/pos/cash/v1"
)

// hookSpy keeps every entry the Register handed it. fail makes it refuse.
type hookSpy struct {
	mu      sync.Mutex
	entries []poscontract.RegisterEntry
	fail    error
}

func (h *hookSpy) RegisterEntryRecorded(_ context.Context, entry poscontract.RegisterEntry) error {
	h.mu.Lock()
	defer h.mu.Unlock()
	h.entries = append(h.entries, entry)
	return h.fail
}

func (h *hookSpy) seen() []poscontract.RegisterEntry {
	h.mu.Lock()
	defer h.mu.Unlock()
	return append([]poscontract.RegisterEntry(nil), h.entries...)
}

// customersOf answers that customerID belongs to businessID and to no other.
func customersOf(businessID, customerID int64) application.CustomerExistsReader {
	return func(_ context.Context, b, c int64) (bool, error) {
		return b == businessID && c == customerID, nil
	}
}

const registerCustomerID = int64(7701)

func customerRequest(tenant registerTenant, clientEntryID, entryType, method string, amount float64) *poscashv1.CreateRegisterEntryRequest {
	req := entryRequest(tenant, clientEntryID, entryType, amount)
	customer := registerCustomerID
	req.CustomerId = &customer
	req.PaymentMethod = &method
	return req
}

func customerAPI(t *testing.T, owner registerTenant, hook *hookSpy) (*CashAPI, *memoryHistory) {
	t.Helper()
	db := testutil.OpenDB(t)
	service := application.NewService(context.Background(), infrastructure.NewRepository(db), usdBase)
	service.SetCustomerExistsReader(customersOf(owner.businessID, registerCustomerID))
	service.AddEntryHooks(hook)
	cashAPI := NewCashAPI(service)
	history := &memoryHistory{}
	cashAPI.History = history
	return cashAPI, history
}

func TestCreateRegisterEntry_CustomerPaymentByCardLeavesTheDrawerAlone(t *testing.T) {
	db := testutil.OpenDB(t)
	a := seedRegisterTenant(t, db, testutil.OwnerID, "USD")
	hook := &hookSpy{}
	cashAPI, _ := customerAPI(t, a, hook)
	ctxA := registerCtx(a, "pos:register:use")
	clientEntryID := fmt.Sprintf("tab-card-%d", time.Now().UnixNano())

	first, err := cashAPI.CreateRegisterEntry(ctxA, customerRequest(a, clientEntryID, "customer_payment", "card", 25.5))
	if err != nil {
		t.Fatalf("create: %v", err)
	}
	entry := first.GetEntry()
	if entry.GetCustomerId() != registerCustomerID || entry.GetPaymentMethod() != "card" {
		t.Fatalf("entry customer %d method %q", entry.GetCustomerId(), entry.GetPaymentMethod())
	}
	if entry.GetFromPlace() != "outside" || entry.GetToPlace() != "outside" || entry.ToPlaceId != nil {
		t.Fatalf("a card payment moved %s -> %s %v; want outside -> outside", entry.GetFromPlace(), entry.GetToPlace(), entry.ToPlaceId)
	}
	var stored int64
	if err := db.QueryRow(`SELECT customer_id FROM pos_cash_movements WHERE business_id = ? AND id = ?`, a.businessID, entry.GetId()).Scan(&stored); err != nil || stored != registerCustomerID {
		t.Fatalf("stored customer_id %d, %v", stored, err)
	}

	seen := hook.seen()
	if len(seen) != 1 {
		t.Fatalf("hook ran %d times, want 1", len(seen))
	}
	got := seen[0]
	if got.BusinessID != a.businessID || got.ID != entry.GetId() || got.CustomerID != registerCustomerID ||
		got.Type != poscontract.RegisterEntryCustomerPayment || got.Amount != "25.50" || got.Currency != "USD" ||
		got.PaymentMethod != "card" || got.LocationID != a.branchID || got.RecordedBy != a.userID || got.ClientEntryID != clientEntryID {
		t.Fatalf("hook got %+v", got)
	}

	// A retry is the same entry, and the hook sees it again so a failed
	// earlier run gets another go.
	retry, err := cashAPI.CreateRegisterEntry(ctxA, customerRequest(a, clientEntryID, "customer_payment", "card", 25.5))
	if err != nil || !retry.GetDuplicate() || retry.GetEntry().GetId() != entry.GetId() {
		t.Fatalf("retry: %v duplicate %v", err, retry.GetDuplicate())
	}
	if seen := hook.seen(); len(seen) != 2 || seen[1].ID != entry.GetId() {
		t.Fatalf("hook after retry: %+v", seen)
	}
	if n := countEntries(t, db, a.businessID, clientEntryID); n != 1 {
		t.Fatalf("%d rows for one entry", n)
	}
}

func TestCreateRegisterEntry_CustomerCashGoesIntoTheDrawer(t *testing.T) {
	db := testutil.OpenDB(t)
	a := seedRegisterTenant(t, db, testutil.OwnerID, "USD")
	cashAPI, _ := customerAPI(t, a, &hookSpy{})
	resp, err := cashAPI.CreateRegisterEntry(registerCtx(a, "pos:register:use"),
		customerRequest(a, fmt.Sprintf("deposit-%d", time.Now().UnixNano()), "customer_deposit", "cash", 40))
	if err != nil {
		t.Fatalf("create: %v", err)
	}
	entry := resp.GetEntry()
	if entry.GetFromPlace() != "outside" || entry.GetToPlace() != "drawer" || entry.GetToPlaceId() != a.sessionID {
		t.Fatalf("a cash deposit moved %s -> %s %d; want outside -> drawer %d", entry.GetFromPlace(), entry.GetToPlace(), entry.GetToPlaceId(), a.sessionID)
	}
}

func TestCreateRegisterEntry_RefusesAnotherBusinessesCustomer(t *testing.T) {
	db := testutil.OpenDB(t)
	a := seedRegisterTenant(t, db, testutil.OwnerID, "USD")
	b := seedRegisterTenant(t, db, 991214, "USD")
	hook := &hookSpy{}
	// The customer is business A's; business B names the same id.
	cashAPI, _ := customerAPI(t, a, hook)
	clientEntryID := fmt.Sprintf("foreign-customer-%d", time.Now().UnixNano())
	if _, err := cashAPI.CreateRegisterEntry(registerCtx(b, "pos:register:use"),
		customerRequest(b, clientEntryID, "customer_payment", "cash", 10)); cashStatus(err) != http.StatusNotFound {
		t.Fatalf("another business's customer: got %v", err)
	}
	if n := countEntries(t, db, b.businessID, clientEntryID); n != 0 {
		t.Fatalf("business B stored %d rows for a refused entry", n)
	}
	if seen := hook.seen(); len(seen) != 0 {
		t.Fatalf("hook ran for a refused entry: %+v", seen)
	}
}

func TestCreateRegisterEntry_CustomerRules(t *testing.T) {
	db := testutil.OpenDB(t)
	a := seedRegisterTenant(t, db, testutil.OwnerID, "USD")
	cashAPI, _ := customerAPI(t, a, &hookSpy{})
	ctxA := registerCtx(a, "pos:register:use")
	stamp := time.Now().UnixNano()

	noCustomer := entryRequest(a, fmt.Sprintf("no-customer-%d", stamp), "customer_deposit", 5)
	if _, err := cashAPI.CreateRegisterEntry(ctxA, noCustomer); cashStatus(err) != http.StatusBadRequest {
		t.Fatalf("a deposit with no customer: got %v", err)
	}
	cardCashIn := customerRequest(a, fmt.Sprintf("card-in-%d", stamp), "cash_in", "card", 5)
	cardCashIn.CustomerId = nil
	if _, err := cashAPI.CreateRegisterEntry(ctxA, cardCashIn); cashStatus(err) != http.StatusBadRequest {
		t.Fatalf("a paid in by card: got %v", err)
	}
	if _, err := cashAPI.CreateRegisterEntry(ctxA, customerRequest(a, fmt.Sprintf("customer-drop-%d", stamp), "drop", "cash", 5)); cashStatus(err) != http.StatusBadRequest {
		t.Fatalf("a drop naming a customer: got %v", err)
	}
	if _, err := cashAPI.CreateRegisterEntry(ctxA, customerRequest(a, fmt.Sprintf("mils-%d", stamp), "customer_payment", "cash", 1.005)); cashStatus(err) != http.StatusBadRequest {
		t.Fatalf("a payment of 1.005: got %v", err)
	}
}

func TestCreateRegisterEntry_UnappliedCustomerEntryStaysRecordedUntilARetryApplies(t *testing.T) {
	db := testutil.OpenDB(t)
	a := seedRegisterTenant(t, db, testutil.OwnerID, "USD")
	hook := &hookSpy{fail: errors.New("finance is down")}
	cashAPI, history := customerAPI(t, a, hook)
	ctxA := registerCtx(a, "pos:register:use")
	clientEntryID := fmt.Sprintf("unapplied-%d", time.Now().UnixNano())

	if _, err := cashAPI.CreateRegisterEntry(ctxA, customerRequest(a, clientEntryID, "customer_payment", "whish", 12)); cashStatus(err) != http.StatusServiceUnavailable {
		t.Fatalf("hook failure: got %v", err)
	}
	if n := countEntries(t, db, a.businessID, clientEntryID); n != 1 {
		t.Fatalf("the entry must stay recorded: %d rows", n)
	}
	if len(history.lines) != 1 {
		t.Fatalf("the recorded entry needs its History line: %d lines", len(history.lines))
	}

	hook.mu.Lock()
	hook.fail = nil
	hook.mu.Unlock()
	retry, err := cashAPI.CreateRegisterEntry(ctxA, customerRequest(a, clientEntryID, "customer_payment", "whish", 12))
	if err != nil || !retry.GetDuplicate() {
		t.Fatalf("retry: %v duplicate %v", err, retry.GetDuplicate())
	}
	if seen := hook.seen(); len(seen) != 2 || seen[0].ID != seen[1].ID {
		t.Fatalf("the retry must hand the same entry to the hook: %+v", seen)
	}
	if len(history.lines) != 1 {
		t.Fatalf("the retry must not write a second History line: %d lines", len(history.lines))
	}
}
