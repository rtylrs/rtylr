package infrastructure_test

import (
	"context"
	"database/sql"
	"errors"
	"testing"

	"github.com/voxire/onion/internal/modules/pos/orders/internal/domain"
	"github.com/voxire/onion/internal/testutil"
)

// splitCashBusinessID is used by no other fixture, so the session totals
// below see only these orders.
const splitCashBusinessID int64 = 86101

func cleanSplitCash(t *testing.T, db *sql.DB) {
	t.Helper()
	for _, q := range []string{
		`DELETE FROM pos_orders WHERE business_id = ?`,
		`DELETE FROM pos_sessions WHERE business_id = ?`,
	} {
		if _, err := db.Exec(q, splitCashBusinessID); err != nil {
			t.Fatalf("clean: %v", err)
		}
	}
}

func plantUnpaidOrder(t *testing.T, db *sql.DB, sessionID int64, total string) int64 {
	t.Helper()
	res, err := db.Exec(`INSERT INTO pos_orders (owner_id, business_id, session_id, order_number, status, payment_status, subtotal, total)
		VALUES (?, ?, ?, CONCAT('ST-', UUID_SHORT()), 'pending', 'unpaid', ?, ?)`,
		splitCashBusinessID, splitCashBusinessID, sessionID, total, total)
	if err != nil {
		t.Fatalf("plant order: %v", err)
	}
	id, _ := res.LastInsertId()
	return id
}

func storedCashAmount(t *testing.T, db *sql.DB, orderID int64) string {
	t.Helper()
	var cash sql.NullString
	if err := db.QueryRow(`SELECT cash_amount FROM pos_orders WHERE business_id = ? AND id = ?`,
		splitCashBusinessID, orderID).Scan(&cash); err != nil {
		t.Fatalf("read cash_amount: %v", err)
	}
	return cash.String
}

// A split tender stores its cash part, a single-method payment stores what
// it always meant, and the session's cash sales add up only the cash.
func TestProcessPayment_StoresTheCashPartOfASplitTender(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := configuredOrderRepository(db)
	ctx := context.Background()
	cleanSplitCash(t, db)
	t.Cleanup(func() { cleanSplitCash(t, db) })

	res, err := db.Exec(`INSERT INTO pos_sessions (owner_id, business_id, staff_id, status, opening_cash)
		VALUES (?, ?, 1, 'open', 50.00)`, splitCashBusinessID, splitCashBusinessID)
	if err != nil {
		t.Fatalf("plant session: %v", err)
	}
	sessionID, _ := res.LastInsertId()

	forty := 40.0
	split := plantUnpaidOrder(t, db, sessionID, "100.00")
	cash := plantUnpaidOrder(t, db, sessionID, "30.00")
	card := plantUnpaidOrder(t, db, sessionID, "20.00")
	payments := []struct {
		orderID int64
		input   domain.PaymentInput
		want    string
	}{
		{split, domain.PaymentInput{OrderID: split, PaymentMethod: domain.PaymentMethodCard, AmountPaid: 100, CashAmount: &forty}, "40.00"},
		{cash, domain.PaymentInput{OrderID: cash, PaymentMethod: domain.PaymentMethodCash, AmountPaid: 50}, "30.00"},
		{card, domain.PaymentInput{OrderID: card, PaymentMethod: domain.PaymentMethodCard, AmountPaid: 20}, "0.00"},
	}
	for _, p := range payments {
		if err := repo.ProcessPayment(ctx, splitCashBusinessID, p.orderID, p.input); err != nil {
			t.Fatalf("pay order %d: %v", p.orderID, err)
		}
		if got := storedCashAmount(t, db, p.orderID); got != p.want {
			t.Errorf("order %d cash_amount = %s, want %s", p.orderID, got, p.want)
		}
	}

	_, cashSales, _, _, _, err := repo.GetSessionTotals(ctx, splitCashBusinessID, sessionID)
	if err != nil {
		t.Fatalf("GetSessionTotals: %v", err)
	}
	if cashSales != 70 {
		t.Errorf("session cash sales = %g, want 70 (40 split cash + 30 cash, change and card excluded)", cashSales)
	}
}

// A payment cannot claim more cash than the order costs: the change goes back
// to the customer. The order stays unpaid.
func TestProcessPayment_RejectsMoreCashThanTheTotal(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := configuredOrderRepository(db)
	cleanSplitCash(t, db)
	t.Cleanup(func() { cleanSplitCash(t, db) })

	orderID := plantUnpaidOrder(t, db, 0, "25.00")
	tooMuch := 30.0
	err := repo.ProcessPayment(context.Background(), splitCashBusinessID, orderID, domain.PaymentInput{
		OrderID: orderID, PaymentMethod: domain.PaymentMethodCash, AmountPaid: 30, CashAmount: &tooMuch,
	})
	if !errors.Is(err, domain.ErrCashExceedsTotal) {
		t.Fatalf("err = %v, want ErrCashExceedsTotal", err)
	}
	var status string
	if err := db.QueryRow(`SELECT payment_status FROM pos_orders WHERE business_id = ? AND id = ?`,
		splitCashBusinessID, orderID).Scan(&status); err != nil {
		t.Fatalf("read status: %v", err)
	}
	if status != "unpaid" {
		t.Errorf("payment_status = %s, want unpaid", status)
	}
}
