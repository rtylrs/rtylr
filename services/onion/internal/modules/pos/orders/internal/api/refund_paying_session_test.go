package api

import (
	"context"
	"database/sql"
	"testing"

	"github.com/voxire/onion/internal/modules/pos/orders/internal/domain"
	"github.com/voxire/onion/internal/testutil"
)

// refundSessionBusinessID is used by no other fixture, so the session totals
// below see only these rows.
const refundSessionBusinessID int64 = 86301

const (
	sellingStaffID   int64 = 86311
	refundingStaffID int64 = 86312
	backOfficeUserID int64 = 86313
)

type refundSessionFixture struct {
	t  *testing.T
	db *sql.DB
}

func newRefundSessionFixture(t *testing.T) refundSessionFixture {
	t.Helper()
	f := refundSessionFixture{t: t, db: testutil.OpenDB(t)}
	f.clean()
	t.Cleanup(f.clean)
	return f
}

func (f refundSessionFixture) clean() {
	for _, q := range []string{
		`DELETE FROM pos_refunds WHERE business_id = ?`,
		`DELETE FROM pos_orders WHERE business_id = ?`,
		`DELETE FROM pos_sessions WHERE business_id = ?`,
	} {
		if _, err := f.db.Exec(q, refundSessionBusinessID); err != nil {
			f.t.Fatalf("clean: %v", err)
		}
	}
}

func (f refundSessionFixture) insert(query string, args ...any) int64 {
	f.t.Helper()
	res, err := f.db.Exec(query, args...)
	if err != nil {
		f.t.Fatalf("insert: %v", err)
	}
	id, _ := res.LastInsertId()
	return id
}

func (f refundSessionFixture) openSession(staffID int64) int64 {
	return f.insert(`INSERT INTO pos_sessions (owner_id, business_id, staff_id, status, opening_cash)
		VALUES (?, ?, ?, 'open', 100.00)`, refundSessionBusinessID, refundSessionBusinessID, staffID)
}

func (f refundSessionFixture) paidCashOrder(sessionID int64, total string) int64 {
	return f.insert(`INSERT INTO pos_orders (owner_id, business_id, session_id, order_number, status,
		payment_status, payment_method, subtotal, total, amount_paid, cash_amount, paid_at)
		VALUES (?, ?, ?, CONCAT('RS-', UUID_SHORT()), 'paid', 'paid', 'cash', ?, ?, ?, ?, NOW())`,
		refundSessionBusinessID, refundSessionBusinessID, sessionID, total, total, total, total)
}

func (f refundSessionFixture) refundTotals(sessionID int64) string {
	f.t.Helper()
	var total sql.NullString
	if err := f.db.QueryRow(`SELECT total_refunds FROM pos_sessions WHERE business_id = ? AND id = ?`,
		refundSessionBusinessID, sessionID).Scan(&total); err != nil {
		f.t.Fatalf("read total_refunds: %v", err)
	}
	if !total.Valid {
		return "0.00"
	}
	return total.String
}

func (f refundSessionFixture) refundSession(refundID int64) int64 {
	f.t.Helper()
	var sessionID sql.NullInt64
	if err := f.db.QueryRow(`SELECT session_id FROM pos_refunds WHERE business_id = ? AND id = ?`,
		refundSessionBusinessID, refundID).Scan(&sessionID); err != nil {
		f.t.Fatalf("read refund session: %v", err)
	}
	return sessionID.Int64
}

// A refund is paid out of the drawer of the register that hands the money
// back. Yesterday's sale refunded at another register today comes out of that
// register's drawer, not the one that took the sale.
func TestProcessRefund_CountsAgainstTheRefundersOpenSession(t *testing.T) {
	f := newRefundSessionFixture(t)
	ctx := context.Background()
	svc := newOrderTestService(ctx, f.db)

	selling := f.openSession(sellingStaffID)
	refunding := f.openSession(refundingStaffID)
	orderID := f.paidCashOrder(selling, "25.00")

	refundID, err := svc.ProcessRefund(ctx, refundSessionBusinessID, refundingStaffID, domain.RefundInput{
		OrderID: orderID, Amount: 10, Reason: "returned",
	})
	if err != nil {
		t.Fatalf("ProcessRefund: %v", err)
	}

	if got := f.refundTotals(refunding); got != "10.00" {
		t.Errorf("refunding session total_refunds = %s, want 10.00", got)
	}
	if got := f.refundTotals(selling); got != "0.00" {
		t.Errorf("selling session total_refunds = %s, want 0.00: it paid nothing out", got)
	}
	if got := f.refundSession(refundID); got != refunding {
		t.Errorf("refund recorded against session %d, want the refunding session %d", got, refunding)
	}
}

// A refund made with no register open, from the back office, has no drawer of
// its own and stays with the session that took the sale, as before.
func TestProcessRefund_WithNoOpenSessionStaysWithTheSellingSession(t *testing.T) {
	f := newRefundSessionFixture(t)
	ctx := context.Background()
	svc := newOrderTestService(ctx, f.db)

	selling := f.openSession(sellingStaffID)
	orderID := f.paidCashOrder(selling, "25.00")

	refundID, err := svc.ProcessRefund(ctx, refundSessionBusinessID, backOfficeUserID, domain.RefundInput{
		OrderID: orderID, Amount: 5, Reason: "goodwill",
	})
	if err != nil {
		t.Fatalf("ProcessRefund: %v", err)
	}

	if got := f.refundSession(refundID); got != selling {
		t.Errorf("refund recorded against session %d, want the selling session %d", got, selling)
	}
	if got := f.refundTotals(selling); got != "5.00" {
		t.Errorf("selling session total_refunds = %s, want 5.00", got)
	}
}
