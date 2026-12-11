package infrastructure_test

import (
	"context"
	"database/sql"
	"testing"

	"github.com/voxire/onion/internal/modules/pos/sessions/internal/domain"
	"github.com/voxire/onion/internal/modules/pos/sessions/internal/infrastructure"
	"github.com/voxire/onion/internal/testutil"
)

// cashBusinessID is a business no other fixture uses, so the sums below see
// only the rows these tests write.
const cashBusinessID = int64(86001)

type cashFixture struct {
	t  *testing.T
	db *sql.DB
}

func newCashFixture(t *testing.T) cashFixture {
	t.Helper()
	db := testutil.OpenDB(t)
	f := cashFixture{t: t, db: db}
	f.clean()
	t.Cleanup(f.clean)
	return f
}

func (f cashFixture) clean() {
	for _, q := range []string{
		`DELETE r FROM pos_refunds r WHERE r.business_id = ?`,
		`DELETE FROM pos_cash_movements WHERE business_id = ?`,
		`DELETE FROM pos_orders WHERE business_id = ?`,
		`DELETE FROM pos_sessions WHERE business_id = ?`,
	} {
		if _, err := f.db.Exec(q, cashBusinessID); err != nil {
			f.t.Fatalf("clean: %v", err)
		}
	}
}

func (f cashFixture) exec(query string, args ...any) int64 {
	f.t.Helper()
	res, err := f.db.Exec(query, args...)
	if err != nil {
		f.t.Fatalf("exec %q: %v", query, err)
	}
	id, _ := res.LastInsertId()
	return id
}

func (f cashFixture) session(staffID int64, opening, openedAt string) int64 {
	return f.exec(`INSERT INTO pos_sessions (owner_id, business_id, staff_id, status, opening_cash, opened_at)
		VALUES (?, ?, ?, 'open', ?, ?)`, cashBusinessID, cashBusinessID, staffID, opening, openedAt)
}

func (f cashFixture) order(sessionID int64, method, status, total, paidAt string) int64 {
	return f.exec(`INSERT INTO pos_orders (owner_id, business_id, session_id, order_number, payment_method,
		payment_status, status, total, amount_paid, paid_at)
		VALUES (?, ?, ?, CONCAT('T-', UUID_SHORT()), ?, ?, 'paid', ?, ?, ?)`,
		cashBusinessID, cashBusinessID, sessionID, method, status, total, total, paidAt)
}

func (f cashFixture) refund(orderID int64, amount string) {
	f.exec(`INSERT INTO pos_refunds (owner_id, business_id, order_id, amount) VALUES (?, ?, ?, ?)`,
		cashBusinessID, cashBusinessID, orderID, amount)
}

func (f cashFixture) movement(sessionID int64, kind, amount string) {
	f.exec(`INSERT INTO pos_cash_movements (business_id, branch_id, session_id, employee_id, type, amount)
		VALUES (?, 1, ?, 1, ?, ?)`, cashBusinessID, sessionID, kind, amount)
}

func expectedOf(t *testing.T, repo *infrastructure.Repository, sessionID int64) domain.SessionCash {
	t.Helper()
	cash, err := repo.SessionCash(context.Background(), cashBusinessID, sessionID)
	if err != nil {
		t.Fatalf("SessionCash(%d): %v", sessionID, err)
	}
	return cash
}

// Two registers open at once each count only their own drawer. Before this,
// Day Summary added the whole business's cash sales to every register.
func TestSessionCash_TwoRegistersOpenAtOnceKeepTheirOwnCash(t *testing.T) {
	f := newCashFixture(t)
	repo := infrastructure.NewRepository(f.db)

	a := f.session(1, "100.00", "2026-12-11 08:00:00")
	b := f.session(2, "50.00", "2026-12-11 08:05:00")
	f.order(a, "cash", "paid", "30.00", "2026-12-11 09:00:00")
	f.order(b, "cash", "paid", "12.50", "2026-12-11 09:10:00")
	f.order(b, "cash", "paid", "7.50", "2026-12-11 09:20:00")

	if got := expectedOf(t, repo, a).Expected().String(); got != "130.00" {
		t.Errorf("register A expected = %s, want 130.00", got)
	}
	if got := expectedOf(t, repo, b).Expected().String(); got != "70.00" {
		t.Errorf("register B expected = %s, want 70.00", got)
	}
}

// A session opened before midnight keeps every sale it took, on both sides of
// the date change.
func TestSessionCash_SessionStartedTheDayBeforeCountsBothSidesOfMidnight(t *testing.T) {
	f := newCashFixture(t)
	repo := infrastructure.NewRepository(f.db)

	s := f.session(1, "100.00", "2026-12-10 22:00:00")
	f.order(s, "cash", "paid", "20.00", "2026-12-10 23:30:00")
	f.order(s, "cash", "paid", "15.00", "2026-12-11 00:30:00")
	f.movement(s, "drop", "25.00")

	if got := expectedOf(t, repo, s).Expected().String(); got != "110.00" {
		t.Errorf("expected = %s, want 110.00 (100 + 20 + 15 - 25)", got)
	}
}

// A card refund goes back to the card; only cash refunds leave the drawer. A
// cash order refunded in full is taken off once, not twice.
func TestSessionCash_OnlyCashRefundsLeaveTheDrawer(t *testing.T) {
	f := newCashFixture(t)
	repo := infrastructure.NewRepository(f.db)

	s := f.session(1, "100.00", "2026-12-11 08:00:00")
	card := f.order(s, "card", "paid", "40.00", "2026-12-11 09:00:00")
	f.refund(card, "40.00")
	partial := f.order(s, "cash", "paid", "30.00", "2026-12-11 09:10:00")
	f.refund(partial, "10.00")
	full := f.order(s, "cash", "refunded", "20.00", "2026-12-11 09:20:00")
	f.refund(full, "20.00")

	cash := expectedOf(t, repo, s)
	if got := cash.CashRefunds.String(); got != "30.00" {
		t.Errorf("cash refunds = %s, want 30.00 (card refund excluded)", got)
	}
	// 100 + (30 + 20) - (10 + 20)
	if got := cash.Expected().String(); got != "120.00" {
		t.Errorf("expected = %s, want 120.00", got)
	}
}

// Every movement type lands on the right side of the drawer.
func TestSessionCash_MovementsMoveTheDrawerTheRightWay(t *testing.T) {
	f := newCashFixture(t)
	repo := infrastructure.NewRepository(f.db)

	s := f.session(1, "100.00", "2026-12-11 08:00:00")
	f.movement(s, "drop", "10.00")
	f.movement(s, "pickup", "5.00")
	f.movement(s, "cash_out", "2.00")
	f.movement(s, "cash_in", "4.00")
	f.movement(s, "adjustment", "1.00")

	cash := expectedOf(t, repo, s)
	if cash.Drops.String() != "10.00" || cash.PaidOuts.String() != "7.00" || cash.PaidIns.String() != "5.00" {
		t.Fatalf("drops/paid outs/paid ins = %s/%s/%s, want 10.00/7.00/5.00",
			cash.Drops.String(), cash.PaidOuts.String(), cash.PaidIns.String())
	}
	if got := cash.Expected().String(); got != "88.00" {
		t.Errorf("expected = %s, want 88.00", got)
	}
}

// Closing stores the same expected figure the read returns, and the variance
// against it. Before this, close stored neither.
func TestSessionCash_CloseStoresTheSameExpectedCash(t *testing.T) {
	f := newCashFixture(t)
	repo := infrastructure.NewRepository(f.db)

	s := f.session(1, "100.00", "2026-12-11 08:00:00")
	f.order(s, "cash", "paid", "25.00", "2026-12-11 09:00:00")
	cash := expectedOf(t, repo, s)

	err := repo.Close(context.Background(), domain.CloseSessionInput{
		ID: s, OwnerID: cashBusinessID, BusinessID: cashBusinessID, StaffID: 1,
		ClosingFloat: 120, ExpectedCash: cash.Expected(),
	})
	if err != nil {
		t.Fatalf("Close: %v", err)
	}
	var expected, difference string
	if err := f.db.QueryRow(`SELECT expected_cash, cash_difference FROM pos_sessions WHERE id = ?`, s).
		Scan(&expected, &difference); err != nil {
		t.Fatalf("read closed session: %v", err)
	}
	if expected != "125.00" || difference != "-5.00" {
		t.Errorf("stored expected/difference = %s/%s, want 125.00/-5.00", expected, difference)
	}
}

// Another business's session is not found, never summed.
func TestSessionCash_OtherBusinessSessionIsNotFound(t *testing.T) {
	f := newCashFixture(t)
	repo := infrastructure.NewRepository(f.db)

	s := f.session(1, "100.00", "2026-12-11 08:00:00")
	if _, err := repo.SessionCash(context.Background(), cashBusinessID+1, s); err != domain.ErrSessionNotFound {
		t.Fatalf("SessionCash for another business: err = %v, want ErrSessionNotFound", err)
	}
}
