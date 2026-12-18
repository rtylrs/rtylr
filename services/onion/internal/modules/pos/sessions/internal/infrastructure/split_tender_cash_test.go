package infrastructure_test

import (
	"testing"

	"github.com/voxire/onion/internal/modules/pos/sessions/internal/infrastructure"
)

// splitOrder records a paid order whose cash part is known: a split tender
// stores its cash share in cash_amount, whichever method covered the most.
func (f cashFixture) splitOrder(sessionID int64, method, total, cash string) {
	f.exec(`INSERT INTO pos_orders (owner_id, business_id, session_id, order_number, payment_method,
		payment_status, status, total, amount_paid, cash_amount, paid_at)
		VALUES (?, ?, ?, CONCAT('T-', UUID_SHORT()), ?, 'paid', 'paid', ?, ?, ?, '2026-12-11 09:00:00')`,
		cashBusinessID, cashBusinessID, sessionID, method, total, total, cash)
}

// The drawer counts only the cash part of a split tender. A $60 card and $40
// cash sale is recorded under card, the larger share; before cash_amount the
// drawer counted none of its cash, and a cash-led split counted all $100.
// Orders paid before the column existed have no cash part and still count by
// their one method.
func TestSessionCash_SplitTenderCountsOnlyItsCash(t *testing.T) {
	f := newCashFixture(t)
	repo := infrastructure.NewRepository(f.db, usdBase)

	s := f.session(1, "100.00", "2026-12-11 08:00:00")
	f.splitOrder(s, "card", "100.00", "40.00")
	f.splitOrder(s, "cash", "100.00", "70.00")
	f.order(s, "cash", "paid", "30.00", "2026-12-11 10:00:00")
	f.order(s, "card", "paid", "20.00", "2026-12-11 10:30:00")

	cash := expectedOf(t, repo, s)
	if got := cash.CashSales.String(); got != "140.00" {
		t.Errorf("cash sales = %s, want 140.00 (40 + 70 split cash, 30 cash, no card)", got)
	}
	if got := cash.Expected().String(); got != "240.00" {
		t.Errorf("expected cash = %s, want 240.00 (100 float + 140)", got)
	}
}
