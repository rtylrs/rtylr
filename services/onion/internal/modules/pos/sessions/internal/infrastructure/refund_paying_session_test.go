package infrastructure_test

import (
	"testing"

	"github.com/voxire/onion/internal/modules/pos/sessions/internal/infrastructure"
)

// refundFrom records a refund paid out of a given register session.
func (f cashFixture) refundFrom(orderID, sessionID int64, amount string) {
	f.exec(`INSERT INTO pos_refunds (owner_id, business_id, order_id, session_id, amount) VALUES (?, ?, ?, ?, ?)`,
		cashBusinessID, cashBusinessID, orderID, sessionID, amount)
}

// A cash refund comes out of the drawer that paid it. A sale taken at
// register A and part refunded at register B leaves A's drawer with the sale
// and takes the refund out of B's. Before, B's drawer never lost the cash and
// A's was short by it at close.
func TestSessionCash_RefundComesOutOfThePayingRegister(t *testing.T) {
	f := newCashFixture(t)
	repo := infrastructure.NewRepository(f.db, usdBase)

	a := f.session(1, "100.00", "2026-12-11 08:00:00")
	b := f.session(2, "100.00", "2026-12-11 08:05:00")
	sale := f.order(a, "cash", "paid", "25.00", "2026-12-11 09:00:00")
	f.refundFrom(sale, b, "10.00")

	if got := expectedOf(t, repo, a).Expected().String(); got != "125.00" {
		t.Errorf("register A expected = %s, want 125.00: it took the sale and paid out nothing", got)
	}
	if got := expectedOf(t, repo, b).Expected().String(); got != "90.00" {
		t.Errorf("register B expected = %s, want 90.00: it paid out the 10.00 refund", got)
	}
}

// A refund recorded before refunds carried a session stays with its order's
// session, as it always did.
func TestSessionCash_RefundWithoutASessionStaysWithItsOrder(t *testing.T) {
	f := newCashFixture(t)
	repo := infrastructure.NewRepository(f.db, usdBase)

	a := f.session(1, "100.00", "2026-12-11 08:00:00")
	sale := f.order(a, "cash", "paid", "25.00", "2026-12-11 09:00:00")
	f.refund(sale, "10.00")

	if got := expectedOf(t, repo, a).Expected().String(); got != "115.00" {
		t.Errorf("register A expected = %s, want 115.00", got)
	}
}
