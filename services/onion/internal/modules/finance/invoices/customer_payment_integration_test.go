package invoices_test

import (
	"context"
	"database/sql"
	"errors"
	"sync"
	"testing"

	poscontract "github.com/voxire/onion/internal/contracts/pos"
	"github.com/voxire/onion/internal/modules/finance/invoices"
	"github.com/voxire/onion/internal/testutil"
)

const (
	payBusinessID      int64 = 86221
	payOtherBusinessID int64 = 86222
	payCustomerID      int64 = 552221
	payNeighbourID     int64 = 552222
	payOtherCustomerID int64 = 552223
	payQuietCustomerID int64 = 552224
)

func cleanPayments(t *testing.T, db *sql.DB) {
	t.Helper()
	for _, businessID := range []int64{payBusinessID, payOtherBusinessID} {
		for _, q := range []string{
			`DELETE FROM finance_payments WHERE business_id = ?`,
			`DELETE FROM finance_customer_payments WHERE business_id = ?`,
			`DELETE it FROM finance_invoice_items it JOIN finance_invoices i ON i.id = it.invoice_id WHERE i.business_id = ?`,
			`DELETE FROM finance_invoices WHERE business_id = ?`,
		} {
			if _, err := db.Exec(q, businessID); err != nil {
				t.Fatalf("clean: %v", err)
			}
		}
	}
}

// tab puts one order on a customer's account and returns its invoice id.
func tab(t *testing.T, db *sql.DB, module *invoices.Module, businessID, customerID, orderID int64, on, currency, total string) int64 {
	t.Helper()
	charge := poscontract.ChargedOrder{
		CustomerID: customerID, LocationID: 3, OrderNumber: "TAB", Currency: currency, ChargedOn: on,
		Subtotal: total, DiscountAmount: "0.00", TaxAmount: "0.00", Total: total,
		Lines: []poscontract.ChargedOrderLine{{Description: "Latte", Quantity: "1.000", UnitPrice: total, Total: total}},
	}
	if err := module.ChargePOSOrder(context.Background(), businessID, orderID, charge); err != nil {
		t.Fatalf("charge order %d: %v", orderID, err)
	}
	var id int64
	if err := db.QueryRow(`SELECT id FROM finance_invoices WHERE business_id = ? AND source_type = 'pos_order' AND source_id = ?`,
		businessID, orderID).Scan(&id); err != nil {
		t.Fatalf("invoice for order %d: %v", orderID, err)
	}
	return id
}

type invoiceState struct{ status, paid, due string }

func readState(t *testing.T, db *sql.DB, id int64) invoiceState {
	t.Helper()
	var s invoiceState
	if err := db.QueryRow(`SELECT status, amount_paid, amount_due FROM finance_invoices WHERE id = ?`, id).Scan(&s.status, &s.paid, &s.due); err != nil {
		t.Fatalf("read invoice %d: %v", id, err)
	}
	return s
}

func paymentRows(t *testing.T, db *sql.DB, businessID int64, reference string) int {
	t.Helper()
	var n int
	if err := db.QueryRow(`SELECT COUNT(*) FROM finance_payments WHERE business_id = ? AND reference = ?`, businessID, reference).Scan(&n); err != nil {
		t.Fatalf("count payments: %v", err)
	}
	return n
}

func setupPayments(t *testing.T) (*sql.DB, *invoices.Module) {
	t.Helper()
	db := testutil.OpenDB(t)
	cleanPayments(t, db)
	t.Cleanup(func() { cleanPayments(t, db) })
	module := invoices.NewModule(context.Background(), db)
	module.SetCustomerSnapshotProvider(businessCustomers{
		payCustomerID: payBusinessID, payNeighbourID: payBusinessID, payQuietCustomerID: payBusinessID,
		payOtherCustomerID: payOtherBusinessID,
	})
	return db, module
}

func usd(amount, method, reference string, picks ...int64) poscontract.CustomerPayment {
	return poscontract.CustomerPayment{
		CustomerID: payCustomerID, Amount: amount, Currency: "USD", Method: method,
		Reference: reference, PaidOn: "2026-12-20", InvoiceIDs: picks, RecordedBy: 7,
	}
}

// A till payment settles the customer's oldest invoice first, then the next,
// in its own currency only; a retry records nothing new; what is left over
// comes back unapplied.
func TestApplyCustomerPayment_PaysOldestFirst(t *testing.T) {
	db, module := setupPayments(t)
	ctx := context.Background()
	newer := tab(t, db, module, payBusinessID, payCustomerID, 7700202, "2026-12-05", "USD", "6.00")
	older := tab(t, db, module, payBusinessID, payCustomerID, 7700201, "2026-12-01", "USD", "10.00")
	lira := tab(t, db, module, payBusinessID, payCustomerID, 7700203, "2026-11-20", "LBP", "500000.00")
	neighbour := tab(t, db, module, payBusinessID, payNeighbourID, 7700204, "2026-11-01", "USD", "4.00")

	for attempt := range 2 {
		got, err := module.ApplyCustomerPayment(ctx, payBusinessID, usd("12.50", "cash", "till-a-1"))
		if err != nil {
			t.Fatalf("attempt %d: %v", attempt, err)
		}
		if len(got.Lines) != 2 || got.Lines[0] != (poscontract.CustomerPaymentLine{InvoiceID: older, Amount: "10.00"}) ||
			got.Lines[1] != (poscontract.CustomerPaymentLine{InvoiceID: newer, Amount: "2.50"}) ||
			got.Applied != "12.50" || got.Unapplied != "0.00" {
			t.Fatalf("attempt %d = %+v, want 10.00 to the older, 2.50 to the newer, nothing left", attempt, got)
		}
	}
	if n := paymentRows(t, db, payBusinessID, "till-a-1"); n != 2 {
		t.Fatalf("payments recorded under the reference = %d, want 2 (the retry records nothing)", n)
	}
	if s := readState(t, db, older); s.status != "paid" || s.due != "0.00" {
		t.Errorf("older = %+v, want paid with nothing due", s)
	}
	if s := readState(t, db, newer); s.status != "partial" || s.paid != "2.50" || s.due != "3.50" {
		t.Errorf("newer = %+v, want partial 2.50 paid 3.50 due", s)
	}
	if s := readState(t, db, lira); s.status != "sent" || s.due != "500000.00" {
		t.Errorf("lira invoice = %+v, want untouched by a dollar payment", s)
	}
	if s := readState(t, db, neighbour); s.status != "sent" || s.due != "4.00" {
		t.Errorf("another customer's invoice = %+v, want untouched", s)
	}

	got, err := module.ApplyCustomerPayment(ctx, payBusinessID, usd("5.00", "whish", "till-a-2"))
	if err != nil {
		t.Fatalf("second payment: %v", err)
	}
	if len(got.Lines) != 1 || got.Lines[0].InvoiceID != newer || got.Lines[0].Amount != "3.50" || got.Unapplied != "1.50" {
		t.Fatalf("second payment = %+v, want 3.50 to the newer and 1.50 left over", got)
	}
	var method string
	if err := db.QueryRow(`SELECT method FROM finance_payments WHERE business_id = ? AND reference = 'till-a-2'`, payBusinessID).Scan(&method); err != nil {
		t.Fatalf("read method: %v", err)
	}
	if method != "whish" {
		t.Errorf("method = %q, want whish", method)
	}
}

// Two attempts at the same payment at once record it once.
func TestApplyCustomerPayment_ConcurrentRetryRecordsOnce(t *testing.T) {
	db, module := setupPayments(t)
	tab(t, db, module, payBusinessID, payCustomerID, 7700211, "2026-12-01", "USD", "10.00")
	tab(t, db, module, payBusinessID, payCustomerID, 7700212, "2026-12-02", "USD", "10.00")

	var wg sync.WaitGroup
	errs := make([]error, 2)
	for i := range 2 {
		wg.Add(1)
		go func() {
			defer wg.Done()
			_, errs[i] = module.ApplyCustomerPayment(context.Background(), payBusinessID, usd("10.00", "card", "till-twin"))
		}()
	}
	wg.Wait()
	for i, err := range errs {
		if err != nil {
			t.Fatalf("attempt %d: %v", i, err)
		}
	}
	var paid string
	if err := db.QueryRow(`SELECT COALESCE(SUM(amount), 0) FROM finance_payments WHERE business_id = ? AND reference = 'till-twin'`,
		payBusinessID).Scan(&paid); err != nil {
		t.Fatalf("sum: %v", err)
	}
	if paid != "10.00" {
		t.Fatalf("recorded under the reference = %s, want 10.00 once", paid)
	}
}

// A picked invoice must be this customer's, open and in the payment's
// currency; a refused pick records nothing.
func TestApplyCustomerPayment_RefusesABadPick(t *testing.T) {
	db, module := setupPayments(t)
	ctx := context.Background()
	mine := tab(t, db, module, payBusinessID, payCustomerID, 7700221, "2026-12-01", "USD", "10.00")
	lira := tab(t, db, module, payBusinessID, payCustomerID, 7700222, "2026-12-01", "LBP", "500000.00")
	neighbour := tab(t, db, module, payBusinessID, payNeighbourID, 7700223, "2026-12-01", "USD", "4.00")
	foreign := tab(t, db, module, payOtherBusinessID, payOtherCustomerID, 7700224, "2026-12-01", "USD", "4.00")

	for name, pick := range map[string]int64{"other currency": lira, "other customer": neighbour, "other business": foreign, "no such invoice": 99999999} {
		_, err := module.ApplyCustomerPayment(ctx, payBusinessID, usd("4.00", "cash", "till-pick-"+name, mine, pick))
		if !errors.Is(err, poscontract.ErrCustomerPaymentInvoice) {
			t.Errorf("%s: err = %v, want ErrCustomerPaymentInvoice", name, err)
		}
		if n := paymentRows(t, db, payBusinessID, "till-pick-"+name); n != 0 {
			t.Errorf("%s: %d payments recorded, want none", name, n)
		}
	}
	if s := readState(t, db, mine); s.due != "10.00" {
		t.Errorf("own invoice = %+v, want untouched after the refused payments", s)
	}

	got, err := module.ApplyCustomerPayment(ctx, payBusinessID, usd("4.00", "omt", "till-pick-ok", mine, mine))
	if err != nil || len(got.Lines) != 1 || got.Lines[0].Amount != "4.00" {
		t.Fatalf("picking own invoice (twice) = %+v, %v; want 4.00 to it once", got, err)
	}
	if _, err := module.ApplyCustomerPayment(ctx, payBusinessID, usd("4.00", "cash", "till-pick-paid", mine)); err != nil {
		t.Fatalf("partly paid pick: %v", err)
	}
	if _, err := module.ApplyCustomerPayment(ctx, payBusinessID, usd("1.00", "cash", "till-pick-settled", mine)); err != nil {
		t.Fatalf("pick with 2.00 still due: %v", err)
	}
	if _, err := module.ApplyCustomerPayment(ctx, payBusinessID, usd("5.00", "cash", "till-pick-over", mine)); err != nil {
		t.Fatalf("pick with 1.00 due: %v", err)
	}
	_, err = module.ApplyCustomerPayment(ctx, payBusinessID, usd("1.00", "cash", "till-pick-closed", mine))
	if !errors.Is(err, poscontract.ErrCustomerPaymentInvoice) {
		t.Errorf("paid invoice picked: err = %v, want ErrCustomerPaymentInvoice", err)
	}
}

// Each business's payments stay its own, even under the same till reference.
func TestApplyCustomerPayment_StaysInsideTheBusiness(t *testing.T) {
	db, module := setupPayments(t)
	ctx := context.Background()
	mine := tab(t, db, module, payBusinessID, payCustomerID, 7700231, "2026-12-01", "USD", "10.00")
	theirs := tab(t, db, module, payOtherBusinessID, payOtherCustomerID, 7700232, "2026-12-01", "USD", "10.00")

	if _, err := module.ApplyCustomerPayment(ctx, payBusinessID, usd("3.00", "cash", "shared-ref")); err != nil {
		t.Fatalf("A pays: %v", err)
	}
	other := usd("4.00", "cash", "shared-ref")
	other.CustomerID = payOtherCustomerID
	got, err := module.ApplyCustomerPayment(ctx, payOtherBusinessID, other)
	if err != nil || len(got.Lines) != 1 || got.Lines[0].InvoiceID != theirs || got.Lines[0].Amount != "4.00" {
		t.Fatalf("B pays under the same reference = %+v, %v; want 4.00 to B's own invoice", got, err)
	}
	if s := readState(t, db, mine); s.paid != "3.00" {
		t.Errorf("A's invoice = %+v, want only A's 3.00", s)
	}

	// A cannot pay B's customer from inside A: there is nothing of theirs here.
	stray := usd("4.00", "cash", "stray")
	stray.CustomerID = payOtherCustomerID
	got, err = module.ApplyCustomerPayment(ctx, payBusinessID, stray)
	if err != nil || len(got.Lines) != 0 || got.Unapplied != "4.00" {
		t.Fatalf("A paying B's customer = %+v, %v; want nothing applied", got, err)
	}
	if s := readState(t, db, theirs); s.paid != "4.00" {
		t.Errorf("B's invoice = %+v, want only B's own 4.00", s)
	}
}

// A customer with nothing owing keeps the whole payment unapplied, and a
// payment Finance cannot take is refused before anything is locked.
func TestApplyCustomerPayment_NothingOwedAndBadInput(t *testing.T) {
	_, module := setupPayments(t)
	ctx := context.Background()

	quiet := usd("7.25", "cash", "till-quiet")
	quiet.CustomerID = payQuietCustomerID
	got, err := module.ApplyCustomerPayment(ctx, payBusinessID, quiet)
	if err != nil || len(got.Lines) != 0 || got.Applied != "0.00" || got.Unapplied != "7.25" {
		t.Fatalf("nothing owed = %+v, %v; want all 7.25 unapplied", got, err)
	}

	for name, p := range map[string]poscontract.CustomerPayment{
		"zero":          usd("0", "cash", "r"),
		"negative":      usd("-1.00", "cash", "r"),
		"not a number":  usd("ten", "cash", "r"),
		"bank transfer": usd("1.00", "bank_transfer", "r"),
		"no reference":  usd("1.00", "cash", "  "),
		"bad pick":      usd("1.00", "cash", "r", 0),
		"bad currency":  {CustomerID: payCustomerID, Amount: "1.00", Currency: "usd", Method: "cash", Reference: "r", PaidOn: "2026-12-20"},
		"bad date":      {CustomerID: payCustomerID, Amount: "1.00", Currency: "USD", Method: "cash", Reference: "r", PaidOn: "20/12/2026"},
		"no customer":   {Amount: "1.00", Currency: "USD", Method: "cash", Reference: "r", PaidOn: "2026-12-20"},
	} {
		if _, err := module.ApplyCustomerPayment(ctx, payBusinessID, p); !errors.Is(err, poscontract.ErrCustomerPaymentInvalid) {
			t.Errorf("%s: err = %v, want ErrCustomerPaymentInvalid", name, err)
		}
	}
}

// A reference already used by a payment that is not this customer's till
// payment is refused, never treated as the till payment it would replay.
func TestApplyCustomerPayment_ReferenceHeldByAnotherPaymentIsRefused(t *testing.T) {
	db, module := setupPayments(t)
	ctx := context.Background()
	invoice := tab(t, db, module, payBusinessID, payCustomerID, 7700301, "2026-12-01", "USD", "10.00")
	neighbours := tab(t, db, module, payBusinessID, payNeighbourID, 7700302, "2026-12-01", "USD", "4.00")

	// A payment recorded by hand under a till reference, as it could have
	// been before Finance reserved them.
	if _, err := db.Exec(`INSERT INTO finance_payments (owner_id, business_id, invoice_id, amount, currency, payment_date, method, reference, notes)
		VALUES (?, ?, ?, 1.00, 'USD', '2026-12-10', 'cash', 'pos-register-77001', 'Paid at the counter')`,
		payBusinessID, payBusinessID, invoice); err != nil {
		t.Fatalf("seed hand payment: %v", err)
	}
	if _, err := module.ApplyCustomerPayment(ctx, payBusinessID, usd("10.00", "cash", "pos-register-77001")); !errors.Is(err, poscontract.ErrCustomerPaymentReferenceTaken) {
		t.Fatalf("hand payment under the reference: got %v, want ErrCustomerPaymentReferenceTaken", err)
	}

	// The neighbour's own till payment, replayed under Rania's name.
	if _, err := module.ApplyCustomerPayment(ctx, payBusinessID, poscontract.CustomerPayment{
		CustomerID: payNeighbourID, Amount: "4.00", Currency: "USD", Method: "cash",
		Reference: "pos-register-77002", PaidOn: "2026-12-20", RecordedBy: 7,
	}); err != nil {
		t.Fatalf("neighbour's payment: %v", err)
	}
	if _, err := module.ApplyCustomerPayment(ctx, payBusinessID, usd("4.00", "cash", "pos-register-77002")); !errors.Is(err, poscontract.ErrCustomerPaymentReferenceTaken) {
		t.Fatalf("another customer's till payment: got %v, want ErrCustomerPaymentReferenceTaken", err)
	}
	// The seeded row bypassed the totals, so the invoice still shows all of
	// it due: the refused till payment put nothing on it.
	if s := readState(t, db, invoice); s.paid != "0.00" || s.due != "10.00" {
		t.Errorf("invoice = %+v, want the refused till payment to add nothing", s)
	}
	if n := paymentRows(t, db, payBusinessID, "pos-register-77001"); n != 1 {
		t.Errorf("rows under the held reference = %d, want only the hand payment", n)
	}
	if s := readState(t, db, neighbours); s.status != "paid" {
		t.Errorf("neighbour's invoice = %+v, want paid by their own payment", s)
	}
}

// A replay must repeat the payment: the same method, currency and amount.
// Anything else under the reference is refused, a larger amount included,
// which the invoice rows alone could not tell apart from a true retry.
func TestApplyCustomerPayment_ReplayMustRepeatThePayment(t *testing.T) {
	db, module := setupPayments(t)
	ctx := context.Background()
	invoice := tab(t, db, module, payBusinessID, payCustomerID, 7700401, "2026-12-01", "USD", "10.00")
	if _, err := module.ApplyCustomerPayment(ctx, payBusinessID, usd("6.00", "card", "pos-register-77101")); err != nil {
		t.Fatalf("first: %v", err)
	}
	if _, err := module.ApplyCustomerPayment(ctx, payBusinessID, usd("6.00", "omt", "pos-register-77101")); !errors.Is(err, poscontract.ErrCustomerPaymentReferenceTaken) {
		t.Fatalf("another method: got %v", err)
	}
	if _, err := module.ApplyCustomerPayment(ctx, payBusinessID, usd("5.00", "card", "pos-register-77101")); !errors.Is(err, poscontract.ErrCustomerPaymentReferenceTaken) {
		t.Fatalf("a smaller amount: got %v", err)
	}
	if _, err := module.ApplyCustomerPayment(ctx, payBusinessID, usd("9.00", "card", "pos-register-77101")); !errors.Is(err, poscontract.ErrCustomerPaymentReferenceTaken) {
		t.Fatalf("a larger amount: got %v", err)
	}
	// A customer with no invoices records the payment too, so its retry is
	// held to the same amount.
	quiet := usd("3.00", "cash", "pos-register-77102")
	quiet.CustomerID = payQuietCustomerID
	if got, err := module.ApplyCustomerPayment(ctx, payBusinessID, quiet); err != nil || got.Unapplied != "3.00" {
		t.Fatalf("no invoices = %+v, %v; want 3.00 unapplied", got, err)
	}
	quiet.Amount = "4.00"
	if _, err := module.ApplyCustomerPayment(ctx, payBusinessID, quiet); !errors.Is(err, poscontract.ErrCustomerPaymentReferenceTaken) {
		t.Fatalf("no invoices, a larger retry: got %v", err)
	}
	// Nor may another customer take it over: with no invoice rows behind it,
	// only the record says whose payment it was.
	if _, err := module.ApplyCustomerPayment(ctx, payBusinessID, usd("3.00", "cash", "pos-register-77102")); !errors.Is(err, poscontract.ErrCustomerPaymentReferenceTaken) {
		t.Fatalf("another customer's retry: got %v", err)
	}
	lira := usd("6.00", "card", "pos-register-77101")
	lira.Currency = "LBP"
	if _, err := module.ApplyCustomerPayment(ctx, payBusinessID, lira); !errors.Is(err, poscontract.ErrCustomerPaymentReferenceTaken) {
		t.Fatalf("another currency: got %v", err)
	}
	again, err := module.ApplyCustomerPayment(ctx, payBusinessID, usd("6.00", "card", "pos-register-77101"))
	if err != nil || again.Applied != "6.00" || again.Unapplied != "0.00" {
		t.Fatalf("a true replay = %+v, %v; want 6.00 applied", again, err)
	}
	if s := readState(t, db, invoice); s.paid != "6.00" || s.due != "4.00" {
		t.Errorf("invoice = %+v, want only the first payment on it", s)
	}
}
