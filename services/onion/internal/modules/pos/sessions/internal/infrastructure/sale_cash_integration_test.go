package infrastructure_test

import (
	"testing"

	"github.com/voxire/onion/internal/modules/pos/sessions/internal/infrastructure"
)

// saleCash records one currency of a sale's cash the way a payment writes it.
func (f cashFixture) saleCash(businessID, orderID, sessionID int64, direction, code, amount string) {
	f.exec(`INSERT INTO pos_order_cash_lines (business_id, order_id, session_id, direction, currency, amount, exchange_rate, base_amount, order_currency, order_exchange_rate)
		VALUES (?, ?, ?, ?, ?, ?, '1', '0', 'USD', '1')`, businessID, orderID, sessionID, direction, code, amount)
}

// Sales taken in more than one currency move each currency's expected cash by
// what really changed hands: the lira and dinars handed over are expected in
// the drawer, change in any currency comes off it, and the session's own
// currency counts its own lines instead of the order's cash part. Unpaid
// orders and another business's lines never count.
func TestSessionCash_SalesInAnyCurrencyMoveEachCurrency(t *testing.T) {
	f := newCashFixture(t)
	t.Cleanup(func() {
		_, _ = f.db.Exec(`DELETE FROM pos_order_cash_lines WHERE business_id IN (?, ?)`, cashBusinessID, cashBusinessID+1)
		_, _ = f.db.Exec(`DELETE FROM pos_orders WHERE business_id = ?`, cashBusinessID+1)
	})
	repo := infrastructure.NewRepository(f.db, usdBase)
	s := f.sessionAt("USD", "100.00")

	f.order(s, "cash", "paid", "30.00", "2026-12-11 09:00:00")

	// $10 paid with 1,000,000 lira, $1.17 back.
	lira := f.order(s, "cash", "paid", "10.00", "2026-12-11 09:10:00")
	f.saleCash(cashBusinessID, lira, s, "tendered", "LBP", "1000000.000")
	f.saleCash(cashBusinessID, lira, s, "change", "USD", "1.170")

	// $9.50 paid with 3.075 dinars, 44,750 lira back.
	dinars := f.order(s, "cash", "paid", "9.50", "2026-12-11 09:20:00")
	f.saleCash(cashBusinessID, dinars, s, "tendered", "KWD", "3.075")
	f.saleCash(cashBusinessID, dinars, s, "change", "LBP", "44750.000")

	// $20 paid with $15 and 447,500 lira.
	mixed := f.order(s, "cash", "paid", "20.00", "2026-12-11 09:30:00")
	f.saleCash(cashBusinessID, mixed, s, "tendered", "USD", "15.000")
	f.saleCash(cashBusinessID, mixed, s, "tendered", "LBP", "447500.000")

	// Lines of an order that is not paid, and of another business on the
	// same order and session ids, are left out.
	unpaid := f.order(s, "cash", "unpaid", "5.00", "2026-12-11 09:40:00")
	f.saleCash(cashBusinessID, unpaid, s, "tendered", "LBP", "447500.000")
	f.saleCash(cashBusinessID+1, mixed, s, "tendered", "LBP", "9999999.000")
	// Nor does another business's own paid sale, even when a bad row puts it
	// on this session's id: the business scope, not the session alone, keeps
	// it out.
	foreign := f.exec(`INSERT INTO pos_orders (owner_id, business_id, session_id, order_number, payment_method,
		payment_status, status, total, amount_paid, paid_at)
		VALUES (?, ?, ?, CONCAT('T-', UUID_SHORT()), 'cash', 'paid', 'paid', 1.00, 1.00, '2026-12-11 09:45:00')`,
		cashBusinessID+1, cashBusinessID+1, s)
	f.saleCash(cashBusinessID+1, foreign, s, "tendered", "LBP", "8888888.000")

	// A swap already in the drawer joins the sale's lira.
	f.swap(cashBusinessID, s, "swap-sale-lbp", "USD", "10.000", "LBP", "895000.000")

	cash := expectedOf(t, repo, s)
	if got := cash.CashSales.String(); got != "43.83" {
		t.Fatalf("cash sales = %s, want 43.83 (30 in dollars, less 1.17 change, plus 15)", got)
	}
	if got := cash.Expected().String(); got != "133.83" {
		t.Fatalf("expected USD = %s, want 133.83", got)
	}
	want := map[string]string{"KWD": "3.075", "LBP": "2297750.000"}
	if len(cash.OtherCurrencies) != len(want) {
		t.Fatalf("other currencies %+v", cash.OtherCurrencies)
	}
	for _, other := range cash.OtherCurrencies {
		if got := other.Expected().String(); got != want[other.Currency] {
			t.Fatalf("expected %s = %s, want %s", other.Currency, got, want[other.Currency])
		}
	}
}

// In a lira session, lira lines are the session's own currency and dollars
// are another.
func TestSessionCash_SaleLinesInALiraSession(t *testing.T) {
	f := newCashFixture(t)
	t.Cleanup(func() { _, _ = f.db.Exec(`DELETE FROM pos_order_cash_lines WHERE business_id = ?`, cashBusinessID) })
	repo := infrastructure.NewRepository(f.db, usdBase)
	s := f.sessionAt("LBP", "0.00")

	order := f.order(s, "cash", "paid", "850000.00", "2026-12-11 10:00:00")
	f.saleCash(cashBusinessID, order, s, "tendered", "USD", "10.000")
	f.saleCash(cashBusinessID, order, s, "change", "LBP", "45000.000")

	cash := expectedOf(t, repo, s)
	if got := cash.Expected().String(); got != "-45000.00" {
		t.Fatalf("expected LBP = %s, want -45000.00: the change came out of the drawer", got)
	}
	if len(cash.OtherCurrencies) != 1 || cash.OtherCurrencies[0].Currency != "USD" || cash.OtherCurrencies[0].Expected().String() != "10.000" {
		t.Fatalf("other currencies %+v", cash.OtherCurrencies)
	}
}
